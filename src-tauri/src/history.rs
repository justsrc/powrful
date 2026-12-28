use std::{collections::HashMap, mem, ops::Div};

use powrful_core::{
    provider::{NormalizedData, NormalizedResource},
    util::get_mac_name,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, async_runtime};
use tauri_specta::{Event, TypedEvent};
use tokio::sync::mpsc;

use crate::{
    database::save_charging_history,
    device::{DevicePowerTickEvent, DeviceState},
    local::PowerTickEvent,
};

/// Keep up to 24 hours at a 2-second interval before decimating interior points.
const MAX_STAGED_SAMPLES: usize = 43_200;

struct ChargingHistoryStage {
    data: NormalizedResource,
    raw: String,
}

#[derive(Serialize, Deserialize, Type)]
pub struct ChargingHistory {
    pub is_remote: bool,
    pub name: String,
    pub udid: String,
    pub from_level: i32,
    pub end_level: i32,
    pub duration: i64,
    pub timestamp: i64,
    pub adapter_name: String,
    pub detail: ChargingHistoryDetail,
}

#[derive(Serialize, Deserialize, Type)]
pub struct ChargingHistoryDetail {
    avg: NormalizedData,
    peak: NormalizedData,
    curve: Vec<NormalizedResource>,
    raw: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Type, Event)]
pub struct HistoryRecordedEvent;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum DeviceType {
    Local,
    Remote(String),
}

fn summrize_history(
    app: &AppHandle,
    staged: Vec<ChargingHistoryStage>,
    typ: &DeviceType,
) -> Option<ChargingHistory> {
    let name = match typ {
        DeviceType::Local => get_mac_name(),
        DeviceType::Remote(udid) => app
            .state::<DeviceState>()
            .read()
            .ok()
            .and_then(|state| state.get(udid).map(|entry| entry.0.clone())),
    }
    .unwrap_or_default();

    summarize_stages(staged, typ, name)
}

#[allow(
    clippy::cast_precision_loss,
    reason = "stage count is small; f32 averaging is exact at these magnitudes"
)]
fn summarize_stages(
    staged: Vec<ChargingHistoryStage>,
    typ: &DeviceType,
    name: String,
) -> Option<ChargingHistory> {
    let (first, last) = (staged.first()?, staged.last()?);

    let from_level = first.data.battery_level;
    let end_level = last.data.battery_level;
    let timestamp = first.data.last_update;
    let duration = (last.data.last_update - timestamp).max(0);

    let adapter_name = last
        .data
        .adapter_name
        .clone()
        .unwrap_or_else(|| "Unknown".to_string());

    let avg = staged
        .iter()
        .fold(NormalizedData::default(), |acc, cur| acc + *cur.data)
        .div(staged.len() as f32);
    let peak = staged.iter().fold(NormalizedData::default(), |acc, cur| {
        acc.max_with(&cur.data)
    });
    let (curve, raw) = staged.into_iter().map(|s| (s.data, s.raw)).unzip();

    Some(ChargingHistory {
        is_remote: matches!(typ, DeviceType::Remote(_)),
        name,
        udid: match typ {
            DeviceType::Local => "local".to_string(),
            DeviceType::Remote(udid) => udid.clone(),
        },
        from_level,
        end_level,
        duration,
        timestamp,
        adapter_name,
        detail: ChargingHistoryDetail {
            avg,
            peak,
            curve,
            raw,
        },
    })
}

fn compact_stages(staged: &mut Vec<ChargingHistoryStage>) {
    if staged.len() < 3 {
        return;
    }

    let last_index = staged.len() - 1;
    let mut compacted = Vec::with_capacity(staged.len() / 2 + 2);
    compacted.push(ChargingHistoryStage {
        data: staged[0].data.clone(),
        raw: staged[0].raw.clone(),
    });
    for (index, sample) in staged.drain(1..last_index).enumerate() {
        if index % 2 == 0 {
            compacted.push(sample);
        }
    }
    if let Some(last) = staged.pop() {
        compacted.push(last);
    }
    *staged = compacted;
}

fn push_stage(staged: &mut Vec<ChargingHistoryStage>, data: NormalizedResource) {
    if staged.len() >= MAX_STAGED_SAMPLES {
        compact_stages(staged);
        log::warn!("charging history exceeded 24 hours; compacted interior samples");
    }
    let raw = serde_json::to_string(&data).unwrap_or_else(|err| {
        log::error!("Failed to serialize charging sample: {err}");
        String::new()
    });
    staged.push(ChargingHistoryStage { data, raw });
}

#[derive(Default)]
struct DeviceStage {
    last_raw_update: Option<i64>,
    samples: Vec<ChargingHistoryStage>,
}

#[derive(Default)]
struct HistoryRecorderState {
    staged: HashMap<DeviceType, DeviceStage>,
}

impl HistoryRecorderState {
    fn push(
        &mut self,
        typ: &DeviceType,
        mut data: NormalizedResource,
    ) -> Option<Vec<ChargingHistoryStage>> {
        let full_charged = data.battery_level >= 100;
        let state = self.staged.entry(typ.clone()).or_default();
        let raw_update = data.last_update;

        let same_raw_sample = state.last_raw_update == Some(raw_update);
        let mut rolled_back = false;

        if let Some(last) = state
            .samples
            .last()
            .filter(|last| data.last_update < last.data.last_update)
        {
            log::warn!(
                "Received out-of-order charging sample: {} < {}",
                data.last_update,
                last.data.last_update
            );
            rolled_back = true;
            // Keep timestamps monotonic after a clock rollback so samples
            // remain ordered without dropping the rest of the session.
            data.last_update = last.data.last_update + 1;
        }

        let was_charging = state
            .samples
            .last()
            .is_some_and(|last| last.data.is_charging);
        let unplugged = was_charging && !data.is_charging;
        let already_staging = !state.samples.is_empty();

        // Preserve the 100% endpoint even if `is_charging` flips false on the same tick.
        let stage_full_endpoint = already_staging
            && full_charged
            && state
                .samples
                .last()
                .is_some_and(|last| last.data.battery_level < 100);

        let is_new_timestamp = if rolled_back {
            !same_raw_sample
        } else {
            state
                .samples
                .last()
                .is_none_or(|last| data.last_update != last.data.last_update)
        };

        let should_stage = if stage_full_endpoint {
            if let Some(last) = state.samples.last()
                && data.last_update <= last.data.last_update
            {
                data.last_update = last.data.last_update + 1;
            }
            true
        } else {
            data.is_charging && (already_staging || !full_charged) && is_new_timestamp
        };

        if should_stage {
            state.last_raw_update = Some(raw_update);
            log::info!("staged: {:#?}", state.samples.len() + 1);
            push_stage(&mut state.samples, data);
        }

        let reached_full = full_charged
            && state
                .samples
                .last()
                .is_some_and(|sample| sample.data.battery_level >= 100);

        if unplugged || reached_full {
            state.last_raw_update = None;
            let taked = mem::take(&mut state.samples);
            if taked.len() > 2 {
                return Some(taked);
            }
        }

        None
    }
}

fn spawn_history_recorder(
    app: AppHandle,
    mut rx: mpsc::UnboundedReceiver<(DeviceType, NormalizedResource)>,
) {
    async_runtime::spawn(async move {
        let db = app.state::<SqlitePool>();
        let mut recorder = HistoryRecorderState::default();

        while let Some((typ, data)) = rx.recv().await {
            let Some(taked) = recorder.push(&typ, data) else {
                continue;
            };

            let Some(history) = summrize_history(app.app_handle(), taked, &typ) else {
                continue;
            };

            match save_charging_history(&db, &history).await {
                Ok(res) => {
                    log::info!(
                        "history of {} saved: {}",
                        history.udid,
                        res.last_insert_rowid()
                    );
                }
                Err(e) => {
                    log::error!("history save failed: {e:#?}");
                }
            }

            HistoryRecordedEvent.emit(&app).unwrap_or_else(|err| {
                log::error!("Failed to emit HistoryRecordedEvent: {err:?}");
            });
        }
    });
}

pub fn setup_history_recorder(app: AppHandle) {
    let (tx, rx) = mpsc::unbounded_channel();
    let tx_cloned = tx.clone();
    PowerTickEvent::listen(&app, move |TypedEvent { payload, .. }| {
        if let Err(err) = tx_cloned.send((DeviceType::Local, payload.data)) {
            log::error!("Failed to send PowerTickEvent: {err}");
        }
    });

    let tx_cloned = tx;
    DevicePowerTickEvent::listen(&app, move |TypedEvent { payload, .. }| {
        if let Err(err) = tx_cloned.send((DeviceType::Remote(payload.udid), payload.data)) {
            log::error!("Failed to send DevicePowerTickEvent: {err}");
        }
    });
    spawn_history_recorder(app, rx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use powrful_core::de::IORegistry;

    fn sample(level: i32, timestamp: i64) -> NormalizedResource {
        NormalizedResource::from(&IORegistry {
            current_capacity: level,
            max_capacity: 100,
            update_time: timestamp,
            is_charging: true,
            instant_amperage: 100,
            ..Default::default()
        })
    }

    fn stage(level: i32, timestamp: i64) -> ChargingHistoryStage {
        ChargingHistoryStage {
            raw: "{}".to_string(),
            data: sample(level, timestamp),
        }
    }

    #[test]
    fn compaction_preserves_session_boundaries() {
        let mut staged = (0..8)
            .map(|index| stage(20 + index, 100 + i64::from(index)))
            .collect::<Vec<_>>();

        compact_stages(&mut staged);

        assert_eq!(staged.first().unwrap().data.last_update, 100);
        assert_eq!(staged.last().unwrap().data.last_update, 107);
        assert!(
            staged
                .windows(2)
                .all(|window| window[0].data.last_update < window[1].data.last_update)
        );
    }

    #[test]
    fn summary_includes_full_charge_and_handles_clock_rollback() {
        let staged = vec![stage(40, 200), stage(100, 190)];
        let history = summarize_stages(staged, &DeviceType::Local, String::new()).unwrap();

        assert_eq!(history.from_level, 40);
        assert_eq!(history.end_level, 100);
        assert_eq!(history.duration, 0);
    }

    fn charging_sample(level: i32, timestamp: i64, is_charging: bool) -> NormalizedResource {
        NormalizedResource::from(&IORegistry {
            current_capacity: level,
            max_capacity: 100,
            update_time: timestamp,
            is_charging,
            instant_amperage: if is_charging { 100 } else { -100 },
            ..Default::default()
        })
    }

    #[test]
    fn recorder_preserves_samples_across_clock_rollback_and_deduplicates_raw_timestamps() {
        let mut recorder = HistoryRecorderState::default();

        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(40, 200, true))
                .is_none()
        );
        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(50, 150, true))
                .is_none()
        );
        // Duplicate raw timestamp during rollback does not add a duplicate sample.
        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(50, 150, true))
                .is_none()
        );
        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(60, 152, true))
                .is_none()
        );

        let finalized = recorder
            .push(&DeviceType::Local, charging_sample(100, 154, true))
            .expect("full charge should finalize session");
        let summary = summarize_stages(finalized, &DeviceType::Local, String::new()).unwrap();

        assert_eq!(summary.detail.curve.len(), 4);
        assert_eq!(summary.from_level, 40);
        assert_eq!(summary.end_level, 100);
        assert_eq!(summary.duration, 3);
        assert!(
            summary
                .detail
                .curve
                .windows(2)
                .all(|w| w[0].last_update < w[1].last_update)
        );
    }

    #[test]
    fn recorder_stages_full_endpoint_when_charging_flips_false_on_same_tick() {
        let mut recorder = HistoryRecorderState::default();

        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(80, 100, true))
                .is_none()
        );
        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(99, 105, true))
                .is_none()
        );

        let finalized = recorder
            .push(&DeviceType::Local, charging_sample(100, 105, false))
            .expect("reaching 100% with is_charging=false should still stage 100%");
        let summary = summarize_stages(finalized, &DeviceType::Local, String::new()).unwrap();

        assert_eq!(summary.detail.curve.len(), 3);
        assert_eq!(summary.from_level, 80);
        assert_eq!(summary.end_level, 100);
        assert_eq!(summary.duration, 6);
    }

    #[test]
    fn recorder_does_not_start_session_already_at_full_charge() {
        let mut recorder = HistoryRecorderState::default();
        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(100, 100, true))
                .is_none()
        );
        assert!(
            recorder
                .push(&DeviceType::Local, charging_sample(100, 102, false))
                .is_none()
        );
    }
}
