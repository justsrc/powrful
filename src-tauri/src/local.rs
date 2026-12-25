use std::time::Duration;

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{async_runtime, Manager, Runtime};
use tauri_plugin_pinia::ManagerExt;
use tauri_specta::Event;
use tokio::{select, sync::mpsc, time};
use tpower::{
    de::IORegistry,
    ffi::smc::{SMCConnection, SMCPowerData, SMCReadSensor},
    provider::{get_mac_ioreg, NormalizedResource},
};

use crate::event::{PowerUpdatedEvent, PreferenceEvent, StatusBarItem, WindowLoadedEvent};

pub enum SenderMessage {
    ImmediateSend,
    ChangeInterval(Duration),
    ChangeStatusBarItem(StatusBarItem),
    StatusBarShowCharging(bool),
}

pub fn status_bar_text(
    smc: &SMCPowerData,
    status_bar_item: &StatusBarItem,
    show_charging: bool,
) -> f32 {
    if smc.is_charging() && show_charging {
        return smc.delivery_rate.unwrap_or_default();
    }
    match status_bar_item {
        StatusBarItem::System => smc.system_total.unwrap_or_default(),
        StatusBarItem::Screen => smc.brightness.unwrap_or_default(),
        StatusBarItem::Heatpipe => smc.heatpipe.unwrap_or_default(),
    }
}

impl PowerUpdatedEvent {
    pub fn new(value: f32) -> Self {
        Self(format!("{:.1} w", value))
    }

    pub fn new_with(
        smc: &SMCPowerData,
        status_bar_item: &StatusBarItem,
        show_charging: bool,
    ) -> Self {
        Self::new(status_bar_text(smc, status_bar_item, show_charging))
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Event, Type)]
#[serde(rename_all = "camelCase")]
pub struct PowerTickEvent {
    pub data: NormalizedResource,
}

fn build_local_resource(ioreg: &IORegistry, smc: Option<&SMCPowerData>) -> NormalizedResource {
    match smc {
        Some(smc_data) => (ioreg, smc_data).into(),
        None => {
            let mut resource = NormalizedResource::from(ioreg);
            resource.is_local = true;
            resource
        }
    }
}

fn local_status_bar_value(
    resource: &NormalizedResource,
    status_bar_item: &StatusBarItem,
    show_charging: bool,
) -> f32 {
    if resource.is_charging && show_charging {
        return resource.system_in;
    }
    match status_bar_item {
        StatusBarItem::System => resource.system_load,
        StatusBarItem::Screen => resource.brightness_power,
        StatusBarItem::Heatpipe => resource.heatpipe_power,
    }
}

fn emit_power_snapshot<R: Runtime>(
    app: &tauri::AppHandle<R>,
    smc_conn: Option<&mut SMCConnection>,
    status_bar_item: &StatusBarItem,
    show_charging: bool,
) {
    let smc = smc_conn.map(SMCReadSensor::read_sensor);
    match get_mac_ioreg() {
        Ok(registry) => {
            let data = build_local_resource(&registry, smc.as_ref());
            let value = local_status_bar_value(&data, status_bar_item, show_charging);
            PowerUpdatedEvent::new(value)
                .emit(app)
                .unwrap_or_else(|error| log::error!("failed to emit power update: {error}"));
            if let Err(error) = (PowerTickEvent { data }).emit(app) {
                log::error!("failed to emit power telemetry: {error}");
            }
        }
        Err(error) => {
            if let Some(smc_data) = smc.as_ref() {
                PowerUpdatedEvent::new_with(smc_data, status_bar_item, show_charging)
                    .emit(app)
                    .unwrap_or_else(|error| log::error!("failed to emit power update: {error}"));
            }
            log::error!("failed to read power telemetry: {error}");
        }
    }
}

fn emit_status_bar_update<R: Runtime>(
    app: &tauri::AppHandle<R>,
    smc_conn: Option<&mut SMCConnection>,
    status_bar_item: &StatusBarItem,
    show_charging: bool,
) {
    let smc = smc_conn.map(SMCReadSensor::read_sensor);
    let value = match get_mac_ioreg() {
        Ok(ioreg) => {
            let resource = build_local_resource(&ioreg, smc.as_ref());
            local_status_bar_value(&resource, status_bar_item, show_charging)
        }
        Err(error) => {
            log::error!("failed to read power telemetry: {error}");
            let Some(smc_data) = smc.as_ref() else {
                return;
            };
            status_bar_text(smc_data, status_bar_item, show_charging)
        }
    };
    PowerUpdatedEvent::new(value)
        .emit(app)
        .unwrap_or_else(|error| log::error!("failed to emit power update: {error}"));
}

pub fn start_sender<R: Runtime>(
    app: &impl Manager<R>,
    mut rx: mpsc::Receiver<SenderMessage>,
) -> async_runtime::JoinHandle<()> {
    let app = app.app_handle().clone();
    let mut smc_conn = match SMCConnection::new("AppleSMC") {
        Ok(conn) => Some(conn),
        Err(error) => {
            log::warn!(
                "failed to connect to AppleSMC (kern error {error}), falling back to IORegistry telemetry"
            );
            None
        }
    };

    let mut timer = time::interval(Duration::from_millis(
        app.pinia()
            .try_get::<u64>("preference", "updateInterval")
            .unwrap_or(2000),
    ));
    let mut status_bar_item = app
        .pinia()
        .try_get::<StatusBarItem>("preference", "statusBarItem")
        .unwrap_or(StatusBarItem::System);
    let mut show_charging = app
        .pinia()
        .try_get::<bool>("preference", "statusBarShowCharging")
        .unwrap_or(true);

    async_runtime::spawn(async move {
        loop {
            select! {
                _ = timer.tick() => {
                    emit_power_snapshot(&app, smc_conn.as_mut(), &status_bar_item, show_charging);
                }
                Some(msg) = rx.recv() => match msg {
                    SenderMessage::ImmediateSend => {
                        emit_power_snapshot(&app, smc_conn.as_mut(), &status_bar_item, show_charging);
                    },
                    SenderMessage::ChangeInterval(interval) => {
                        timer = time::interval(if interval < Duration::from_millis(500) {
                            log::warn!("interval is too small, set to 500ms");
                            Duration::from_millis(500)
                        } else {
                            interval
                        });
                    },
                    SenderMessage::ChangeStatusBarItem(item) => {
                        status_bar_item = item;
                        emit_status_bar_update(&app, smc_conn.as_mut(), &status_bar_item, show_charging);
                    },
                    SenderMessage::StatusBarShowCharging(show) => {
                        show_charging = show;
                        emit_status_bar_update(&app, smc_conn.as_mut(), &status_bar_item, show_charging);
                    }
                }
            }
        }
    })
}

pub fn setup_sender_with_events<R: Runtime>(app: &impl Manager<R>) {
    let app = app.app_handle();
    let (sender_tx, rx) = mpsc::channel(10);
    start_sender(app, rx);

    // send an immediate update when the main window is loaded
    let tx = sender_tx.clone();
    WindowLoadedEvent::listen(app, move |_| {
        let tx = tx.clone();
        async_runtime::spawn(async move {
            tx.send(SenderMessage::ImmediateSend)
                .await
                .unwrap_or_else(|error| log::error!("power sender is gone: {error}"));
        });
    });

    let tx = sender_tx.clone();
    PreferenceEvent::listen(app, move |event| {
        if let Some(msg) = match event.payload {
            PreferenceEvent::UpdateInterval(interval) => Some(SenderMessage::ChangeInterval(
                Duration::from_millis(interval.into()),
            )),
            PreferenceEvent::StatusBarItem(item) => Some(SenderMessage::ChangeStatusBarItem(item)),
            PreferenceEvent::StatusBarShowCharging(show) => {
                Some(SenderMessage::StatusBarShowCharging(show))
            }
            PreferenceEvent::Language(_) => {
                // No need to send, perform some menu refreshing
                None
            }
            _ => None,
        } {
            let tx = tx.clone();
            async_runtime::spawn(async move {
                tx.send(msg)
                    .await
                    .unwrap_or_else(|error| log::error!("power sender is gone: {error}"));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tpower::de::PowerTelemetryData;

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

        let resource = build_local_resource(&ioreg, None);
        assert!(resource.is_local);
        assert_eq!(
            local_status_bar_value(&resource, &StatusBarItem::System, true),
            45.0
        );
        assert_eq!(
            local_status_bar_value(&resource, &StatusBarItem::System, false),
            18.5
        );
        assert_eq!(
            local_status_bar_value(&resource, &StatusBarItem::Screen, false),
            0.0
        );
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
        let resource = build_local_resource(&ioreg, Some(&smc));
        assert!(!resource.is_charging);
        assert_eq!(
            local_status_bar_value(&resource, &StatusBarItem::System, true),
            18.5
        );
    }
}
