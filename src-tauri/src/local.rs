use std::time::Duration;

use powrful_core::{
    de::IORegistry,
    ffi::smc::{SMCConnection, SMCPowerData, SMCReadSensor},
    provider::{read_mac_ioreg, MacBatteryError, NormalizedResource},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{async_runtime, Manager, Runtime};
use tauri_plugin_pinia::ManagerExt;
use tauri_specta::Event;
use tokio::{
    select,
    sync::mpsc,
    time::{self, Instant},
};

use crate::{
    event::{PowerUpdatedEvent, PreferenceEvent, StatusBarItem, WindowLoadedEvent},
    util::log_err,
};

pub enum SenderMessage {
    ImmediateSend,
    ChangeInterval(Duration),
    ChangeStatusBarItem(StatusBarItem),
    StatusBarShowCharging(bool),
}

const MIN_INTERVAL: Duration = Duration::from_millis(500);
const MAX_INTERVAL: Duration = Duration::from_secs(60);
const DEFAULT_INTERVAL_MS: u64 = 1500;
const SOURCE_RETRY_INTERVAL: Duration = Duration::from_secs(30);

fn make_interval(period: Duration) -> time::Interval {
    let mut timer = time::interval(period.clamp(MIN_INTERVAL, MAX_INTERVAL));
    timer.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    timer
}

/// Cached subset of the last emitted sample used to redraw the status bar
/// without re-reading sensors when display preferences change.
#[derive(Default, Clone, Copy)]
struct StatusBarSample {
    is_charging: bool,
    system_in: f32,
    system_load: f32,
    brightness_power: f32,
    heatpipe_power: f32,
}

impl From<&NormalizedResource> for StatusBarSample {
    fn from(resource: &NormalizedResource) -> Self {
        Self {
            is_charging: resource.is_charging,
            system_in: resource.system_in,
            system_load: resource.system_load,
            brightness_power: resource.brightness_power,
            heatpipe_power: resource.heatpipe_power,
        }
    }
}

impl StatusBarSample {
    const fn value(self, status_bar_item: &StatusBarItem, show_charging: bool) -> f32 {
        if self.is_charging && show_charging {
            return self.system_in;
        }
        match status_bar_item {
            StatusBarItem::System => self.system_load,
            StatusBarItem::Screen => self.brightness_power,
            StatusBarItem::Heatpipe => self.heatpipe_power,
        }
    }
}

impl PowerUpdatedEvent {
    /// Right-align with U+2007 figure spaces so the menu bar item keeps
    /// constant width across digit changes. Clamp negative, `-0.0`, and
    /// non-finite readings to `0.0` so no sign or `NaN` shifts the width.
    pub fn new(value: f32) -> Self {
        let watts = if value.is_finite() && value > 0.0 {
            value
        } else {
            0.0
        };
        Self(format!("{watts:\u{2007}>4.1} w"))
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Event, Type)]
#[serde(rename_all = "camelCase")]
pub struct PowerTickEvent {
    pub data: NormalizedResource,
}

const fn has_smc_readings(smc: &SMCPowerData) -> bool {
    smc.battery_rate.is_some()
        || smc.delivery_rate.is_some()
        || smc.system_total.is_some()
        || smc.heatpipe.is_some()
        || smc.brightness.is_some()
        || smc.full_charge_capacity.is_some()
        || smc.current_capacity.is_some()
        || smc.charging_status.is_some()
        || smc.time_to_empty.is_some()
        || smc.time_to_full.is_some()
        || smc.temperature.is_some()
}

/// Reads local SMC and `AppleSmartBattery` sources with backoff when either is
/// absent (e.g. desktop Macs without a battery), while skipping transient battery
/// read errors so history stays clean and reconnecting stale SMC handles.
struct Sampler<S = SMCConnection> {
    smc: Option<S>,
    next_smc_attempt: Instant,
    next_battery_attempt: Instant,
    has_battery: bool,
}

impl<S: SMCReadSensor> Sampler<S> {
    fn new() -> Self {
        Self::new_at(Instant::now())
    }

    const fn new_at(now: Instant) -> Self {
        Self {
            smc: None,
            next_smc_attempt: now,
            next_battery_attempt: now,
            has_battery: false,
        }
    }

    fn sample_at(
        &mut self,
        now: Instant,
        open_smc: impl FnOnce() -> Result<S, i32>,
        read_ioreg: impl FnOnce() -> Result<IORegistry, MacBatteryError>,
    ) -> Option<NormalizedResource> {
        if self.smc.is_none() && now >= self.next_smc_attempt {
            match open_smc() {
                Ok(conn) => self.smc = Some(conn),
                Err(error) => {
                    log::warn!("AppleSMC unavailable (kern {error}), retrying later");
                    self.next_smc_attempt = now + SOURCE_RETRY_INTERVAL;
                }
            }
        }

        let smc = if let Some(conn) = self.smc.as_mut() {
            let data = conn.read_sensor();
            if has_smc_readings(&data) {
                Some(data)
            } else {
                log::warn!("AppleSMC returned no sensor readings, reconnecting later");
                self.smc = None;
                self.next_smc_attempt = now + SOURCE_RETRY_INTERVAL;
                None
            }
        } else {
            None
        };

        let ioreg = if now >= self.next_battery_attempt {
            match read_ioreg() {
                Ok(io) => {
                    self.has_battery = true;
                    Some(io)
                }
                Err(MacBatteryError::ServiceNotFound) if !self.has_battery => {
                    log::warn!("AppleSmartBattery unavailable, retrying later");
                    self.next_battery_attempt = now + SOURCE_RETRY_INTERVAL;
                    None
                }
                Err(error) => {
                    if matches!(
                        error,
                        MacBatteryError::Properties(_) | MacBatteryError::Parse(_)
                    ) {
                        self.has_battery = true;
                    }
                    log::warn!("failed to read AppleSmartBattery, skipping sample: {error}");
                    return None;
                }
            }
        } else {
            None
        };

        (ioreg.is_some() || smc.is_some())
            .then(|| NormalizedResource::local(ioreg.as_ref(), smc.as_ref()))
    }
}

impl Sampler<SMCConnection> {
    fn sample(&mut self) -> Option<NormalizedResource> {
        self.sample_at(
            Instant::now(),
            || SMCConnection::new("AppleSMC"),
            read_mac_ioreg,
        )
    }
}

pub fn start_sender<R: Runtime>(
    app: &impl Manager<R>,
    mut rx: mpsc::UnboundedReceiver<SenderMessage>,
) -> async_runtime::JoinHandle<()> {
    let app = app.app_handle().clone();
    let mut sampler = Sampler::new();
    let mut last = StatusBarSample::default();

    let mut current_interval = Duration::from_millis(
        app.pinia()
            .get::<u64>("preference", "updateInterval")
            .unwrap_or(DEFAULT_INTERVAL_MS),
    )
    .clamp(MIN_INTERVAL, MAX_INTERVAL);
    let mut timer = make_interval(current_interval);
    let mut status_bar_item = app
        .pinia()
        .get::<StatusBarItem>("preference", "statusBarItem")
        .unwrap_or_default();
    let mut show_charging = app
        .pinia()
        .get::<bool>("preference", "statusBarShowCharging")
        .unwrap_or(true);

    async_runtime::spawn(async move {
        loop {
            select! {
                _ = timer.tick() => {}
                Some(msg) = rx.recv() => match msg {
                    SenderMessage::ImmediateSend => {}
                    SenderMessage::ChangeInterval(interval) => {
                        let clamped = interval.clamp(MIN_INTERVAL, MAX_INTERVAL);
                        if clamped != current_interval {
                            current_interval = clamped;
                            timer = make_interval(current_interval);
                        }
                        continue;
                    }
                    SenderMessage::ChangeStatusBarItem(item) => {
                        status_bar_item = item;
                        let value = last.value(&status_bar_item, show_charging);
                        log_err(
                            PowerUpdatedEvent::new(value).emit(&app),
                            "emit PowerUpdatedEvent",
                        );
                        continue;
                    }
                    SenderMessage::StatusBarShowCharging(show) => {
                        show_charging = show;
                        let value = last.value(&status_bar_item, show_charging);
                        log_err(
                            PowerUpdatedEvent::new(value).emit(&app),
                            "emit PowerUpdatedEvent",
                        );
                        continue;
                    }
                }
            }

            let Some(data) = sampler.sample() else {
                continue;
            };
            last = StatusBarSample::from(&data);
            let value = last.value(&status_bar_item, show_charging);
            log_err(
                PowerUpdatedEvent::new(value).emit(&app),
                "emit PowerUpdatedEvent",
            );
            log_err(PowerTickEvent { data }.emit(&app), "emit PowerTickEvent");
        }
    })
}

pub fn setup_sender_with_events<R: Runtime>(app: &impl Manager<R>) {
    let app = app.app_handle();
    let (sender_tx, rx) = mpsc::unbounded_channel();
    start_sender(app, rx);

    let tx = sender_tx.clone();
    WindowLoadedEvent::listen(app, move |_| {
        log_err(
            tx.send(SenderMessage::ImmediateSend),
            "request power update",
        );
    });

    let tx = sender_tx;
    PreferenceEvent::listen(app, move |event| {
        let msg = match event.payload {
            PreferenceEvent::UpdateInterval(interval) => Some(SenderMessage::ChangeInterval(
                Duration::from_millis(interval.into()),
            )),
            PreferenceEvent::StatusBarItem(item) => Some(SenderMessage::ChangeStatusBarItem(item)),
            PreferenceEvent::StatusBarShowCharging(show) => {
                Some(SenderMessage::StatusBarShowCharging(show))
            }
            _ => None,
        };
        if let Some(msg) = msg {
            log_err(tx.send(msg), "apply preference update");
        }
    });
}

#[cfg(test)]
#[allow(
    clippy::float_cmp,
    reason = "assertions compare computed values against exact expected fixtures"
)]
mod tests {
    use super::*;
    use powrful_core::{
        de::{IORegistry, PowerTelemetryData},
        ffi::smc::SMCPowerData,
    };

    #[test]
    fn ioreg_fallback_marks_resource_local_and_selects_status_bar_power() {
        let ioreg = IORegistry {
            is_charging: true,
            power_telemetry_data: Some(PowerTelemetryData {
                system_power_in: 45_000,
                system_load: 18_500,
                ..Default::default()
            }),
            ..Default::default()
        };

        let resource = NormalizedResource::local(Some(&ioreg), None);
        assert!(resource.is_local);
        let sample = StatusBarSample::from(&resource);
        assert_eq!(sample.value(&StatusBarItem::System, true), 45.0);
        assert_eq!(sample.value(&StatusBarItem::System, false), 18.5);
        assert_eq!(sample.value(&StatusBarItem::Screen, false), 0.0);
    }

    #[test]
    fn smc_status_bar_follows_ioregistry_charging_flag_over_chcc() {
        let ioreg = IORegistry {
            is_charging: false,
            external_connected: Some(true),
            ..Default::default()
        };
        let smc = SMCPowerData {
            charging_status: Some(1.0),
            delivery_rate: Some(45.0),
            system_total: Some(18.5),
            ..Default::default()
        };
        let resource = NormalizedResource::local(Some(&ioreg), Some(&smc));
        assert!(!resource.is_charging);
        assert_eq!(
            StatusBarSample::from(&resource).value(&StatusBarItem::System, true),
            18.5
        );
    }

    #[tokio::test]
    async fn interval_is_clamped_to_supported_bounds() {
        assert_eq!(
            make_interval(Duration::from_millis(1)).period(),
            MIN_INTERVAL
        );
        assert_eq!(
            make_interval(Duration::from_hours(24)).period(),
            MAX_INTERVAL
        );
    }

    struct StubSmc(Vec<SMCPowerData>);

    impl SMCReadSensor for StubSmc {
        fn read_sensor(&mut self) -> SMCPowerData {
            if self.0.is_empty() {
                SMCPowerData::default()
            } else {
                self.0.remove(0)
            }
        }
    }

    #[test]
    fn desktop_sampler_drops_empty_smc_and_retries_absent_battery() {
        let t0 = Instant::now();
        let mut sampler = Sampler::new_at(t0);
        let desktop_smc = SMCPowerData {
            system_total: Some(18.0),
            ..Default::default()
        };

        // Initial desktop Mac sample succeeds via SMC while battery is absent.
        let mut open_calls = 0;
        let mut ioreg_calls = 0;
        let first = sampler
            .sample_at(
                t0,
                || {
                    open_calls += 1;
                    Ok(StubSmc(vec![desktop_smc.clone(), SMCPowerData::default()]))
                },
                || {
                    ioreg_calls += 1;
                    Err(MacBatteryError::ServiceNotFound)
                },
            )
            .unwrap();
        assert_eq!(open_calls, 1);
        assert_eq!(ioreg_calls, 1);
        assert!(first.external_connected);
        assert_eq!(first.system_load, 18.0);

        // Next tick within backoff skips IORegistry; empty SMC readings clear the stale connection.
        let stale = sampler.sample_at(
            t0 + Duration::from_secs(2),
            || unreachable!("already holds connection before empty read"),
            || unreachable!("battery retry should be backed off"),
        );
        assert!(stale.is_none());
        assert!(sampler.smc.is_none());

        // Within SMC backoff, nothing attempts to reopen AppleSMC yet.
        let backed_off = sampler.sample_at(
            t0 + Duration::from_secs(10),
            || unreachable!("SMC retry should be backed off"),
            || unreachable!("battery retry should be backed off"),
        );
        assert!(backed_off.is_none());

        // After backoff expires, both sources are retried.
        let recovered = sampler
            .sample_at(
                t0 + SOURCE_RETRY_INTERVAL + Duration::from_secs(3),
                || {
                    open_calls += 1;
                    Ok(StubSmc(vec![desktop_smc]))
                },
                || {
                    ioreg_calls += 1;
                    Err(MacBatteryError::ServiceNotFound)
                },
            )
            .unwrap();
        assert_eq!(open_calls, 2);
        assert_eq!(ioreg_calls, 2);
        assert_eq!(recovered.system_load, 18.0);
    }

    #[test]
    fn initial_transient_ioreg_error_skips_sample_instead_of_emitting_zero_battery() {
        let t0 = Instant::now();
        let mut sampler = Sampler::new_at(t0);
        let smc = SMCPowerData {
            charging_status: Some(1.0),
            system_total: Some(15.0),
            ..Default::default()
        };

        let first = sampler.sample_at(
            t0,
            || Ok(StubSmc(vec![smc.clone(), smc])),
            || Err(MacBatteryError::Properties(-1)),
        );
        assert!(first.is_none());
        assert!(sampler.has_battery);

        // Subsequent poll does not back off for 30s and recovers immediately once IORegistry works.
        let recovered = sampler
            .sample_at(
                t0 + Duration::from_secs(2),
                || unreachable!("SMC connection already open"),
                || {
                    Ok(IORegistry {
                        current_capacity: 55,
                        ..Default::default()
                    })
                },
            )
            .unwrap();
        assert_eq!(recovered.battery_level, 55);
    }

    #[test]
    fn status_bar_text_is_padded_with_figure_spaces() {
        assert_eq!(PowerUpdatedEvent::new(0.0).0, "\u{2007}0.0 w");
        assert_eq!(PowerUpdatedEvent::new(-0.0).0, "\u{2007}0.0 w");
        assert_eq!(PowerUpdatedEvent::new(-5.0).0, "\u{2007}0.0 w");
        assert_eq!(PowerUpdatedEvent::new(f32::NAN).0, "\u{2007}0.0 w");
        assert_eq!(PowerUpdatedEvent::new(f32::INFINITY).0, "\u{2007}0.0 w");
        assert_eq!(PowerUpdatedEvent::new(3.3).0, "\u{2007}3.3 w");
        assert_eq!(PowerUpdatedEvent::new(12.0).0, "12.0 w");
        assert_eq!(PowerUpdatedEvent::new(99.9).0, "99.9 w");
        assert_eq!(PowerUpdatedEvent::new(100.0).0, "100.0 w");
    }
}
