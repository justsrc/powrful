use std::collections::HashSet;

use database::{setup_database, ChargingHistory};
use device::{setup_device_listener, start_device_sender, DevicePowerTickEvent, DeviceState};
use event::{DeviceEvent, PowerUpdatedEvent, PreferenceEvent, Theme, WindowLoadedEvent};
use ext::WebviewWindowExt;
use history::{setup_history_recorder, ChargingHistoryDetail, HistoryRecordedEvent};
use local::{setup_sender_with_events, PowerTickEvent};
use menu::setup_menu;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameVibrantDark,
    NSAppearanceNameVibrantLight, NSWindow,
};
use objc2_foundation::MainThreadMarker;
#[cfg(any(debug_assertions, test))]
use specta_typescript::{BigIntExportBehavior, Typescript};
use sqlx::{Pool, Sqlite};
use tauri::{ActivationPolicy, AppHandle, Manager, RunEvent, Runtime, State, Window, WindowEvent};
use tauri_plugin_nspopover::AppExt as _;
use tauri_plugin_pinia::ManagerExt;
use tauri_specta::{collect_commands, collect_events};
use tpower::ffi::InterfaceType;
use tray_icon::setup_tray_icon;
use util::{log_err, setup_traffic_light_positioner};

mod database;
pub mod device;
mod event;
mod ext;
mod history;
mod local;
mod menu;
mod tray_icon;
#[allow(
    deprecated,
    reason = "window glue uses the cocoa crate; objc2 migration is tracked separately"
)]
mod util;

#[tauri::command]
#[specta::specta]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri injects an owned AppHandle into commands"
)]
fn open_app(app: AppHandle) {
    show_main_window(&app);
    if let Some(popover) = app.popover_window() {
        log_err(popover.hide(), "hide popover");
    }
}

pub(crate) fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    match app.get_or_create_window("main") {
        Ok((main, created)) => {
            if created {
                setup_traffic_light_positioner(main.clone());
            }
            log_err(main.show(), "show main window");
            log_err(main.set_focus(), "focus main window");
        }
        Err(error) => log::error!("failed to open main window: {error}"),
    }
    log_err(
        app.set_activation_policy(ActivationPolicy::Regular),
        "set activation policy",
    );
}

fn hide_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(main) = app.main_window() {
        log_err(main.hide(), "hide main window");
    }
    log_err(
        app.set_activation_policy(ActivationPolicy::Accessory),
        "set activation policy",
    );
}

#[tauri::command]
#[specta::specta]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri injects an owned AppHandle into commands"
)]
fn open_settings(app: AppHandle) {
    open_settings_window(&app);
}

pub(crate) fn open_settings_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(settings) = app.settings_window() {
        log_err(settings.show(), "show settings window");
        log_err(settings.set_focus(), "focus settings window");
    }
}

#[tauri::command]
#[specta::specta]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri injects an owned AppHandle into commands"
)]
fn is_main_window_hidden(app: AppHandle) -> bool {
    app.main_window()
        .is_some_and(|w| w.is_visible().map_or(true, |v| !v))
}

#[tauri::command]
#[specta::specta]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri injects State by value into commands"
)]
fn get_device_name(
    id: &str,
    state: State<'_, DeviceState>,
) -> Option<(String, HashSet<InterfaceType>)> {
    state.read().ok()?.get(id).cloned()
}

#[tauri::command]
#[specta::specta]
fn get_mac_name() -> Option<String> {
    tpower::util::get_mac_name()
}

fn apply_native_theme<R: Runtime>(app: &AppHandle<R>, theme: &Theme) {
    let appearance = match theme {
        Theme::Light => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameVibrantLight }),
        Theme::Dark => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameVibrantDark }),
        Theme::System => None,
    };
    for window in app.webview_windows().values() {
        match window.ns_window() {
            Ok(ns_window) => unsafe {
                if let Some(ns_window) = ns_window.cast::<NSWindow>().as_ref() {
                    ns_window.setAppearance(appearance.as_deref());
                }
            },
            Err(error) => log::warn!("failed to apply window theme: {error}"),
        }
    }
    // The tray popover moves its content view into NSPopover and hides the
    // backing WebviewWindow, so NSPopover appearance must be updated directly.
    if app.tray_by_id("main").is_some() {
        let popover = app.ns_popover();
        unsafe {
            popover.setAppearance(appearance.as_deref());
        }
    }
}

#[tauri::command]
#[specta::specta]
#[allow(
    clippy::needless_pass_by_value,
    reason = "Tauri/specta inject owned AppHandle and deserialized Theme into commands"
)]
fn switch_theme(theme: Theme, app: AppHandle) {
    if MainThreadMarker::new().is_some() {
        apply_native_theme(&app, &theme);
    } else {
        let app_handle = app.clone();
        log_err(
            app.run_on_main_thread(move || apply_native_theme(&app_handle, &theme)),
            "schedule theme update on main thread",
        );
    }
}

#[tauri::command]
#[specta::specta]
async fn get_detail_by_id(
    id: i64,
    db: State<'_, Pool<Sqlite>>,
) -> Result<ChargingHistoryDetail, String> {
    let bytes = database::get_detail_by_id(&db, id).await?;
    let detail = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;

    Ok(detail)
}

#[tauri::command]
#[specta::specta]
async fn delete_history_by_id(id: i64, db: State<'_, Pool<Sqlite>>) -> Result<u64, String> {
    database::delete_history_by_id(&db, id)
        .await
        .map(|v| v.rows_affected())
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
async fn get_all_charging_history(
    db: State<'_, Pool<Sqlite>>,
) -> Result<Vec<ChargingHistory>, String> {
    database::get_all_charging_history(&db)
        .await
        .map_err(|e| e.to_string())
}

fn specta_builder() -> tauri_specta::Builder {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            open_app,
            is_main_window_hidden,
            open_settings,
            get_device_name,
            get_mac_name,
            switch_theme,
            get_detail_by_id,
            get_all_charging_history,
            delete_history_by_id
        ])
        .events(collect_events![
            DeviceEvent,
            DevicePowerTickEvent,
            PowerTickEvent,
            PreferenceEvent,
            PowerUpdatedEvent,
            WindowLoadedEvent,
            HistoryRecordedEvent,
        ])
}

#[cfg(any(debug_assertions, test))]
fn export_bindings(builder: &tauri_specta::Builder<tauri::Wry>, path: &str) {
    builder
        .export(
            Typescript::default()
                .bigint(BigIntExportBehavior::Number)
                .header("// @ts-nocheck"),
            path,
        )
        .expect("Failed to export typescript bindings");
}

fn parse_hide_on_startup(value: Option<serde_json::Value>) -> bool {
    value
        .and_then(|v| serde_json::from_value::<bool>(v).ok())
        .unwrap_or(false)
}

fn should_hide_on_startup<R: Runtime>(app: &AppHandle<R>) -> bool {
    parse_hide_on_startup(app.pinia().get_raw("preference", "hideOnStartup"))
}

const fn should_prevent_exit(code: Option<i32>) -> bool {
    code.is_none()
}

/// Runs the Tauri application.
///
/// # Panics
/// Panics if the application fails to build or run (for example, if the
/// runtime cannot be created or the event loop exits with an error).
#[allow(
    clippy::large_stack_frames,
    reason = "the Tauri builder chain is constructed in a single setup scope"
)]
pub fn run() {
    let specta = specta_builder();
    #[cfg(debug_assertions)]
    export_bindings(
        &specta,
        concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts"),
    );
    let mut app = tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_positioner::init())
        .plugin(tauri_plugin_pinia::init())
        .plugin(tauri_plugin_nspopover::init())
        .invoke_handler(specta.invoke_handler())
        .manage(DeviceState::default())
        .menu(setup_menu)
        .on_window_event(handle_window_event)
        .setup(move |app| {
            specta.mount_events(app);

            setup_database(app.handle().clone())?;

            setup_tray_icon(app)?;
            setup_sender_with_events(app);
            let _device_sender = start_device_sender(app.app_handle().clone());
            setup_device_listener(app.app_handle().clone());
            setup_history_recorder(app.app_handle().clone());

            if let Some(main) = app.main_window() {
                setup_traffic_light_positioner(main);
            }

            // Main starts hidden in tauri.conf.json so accessory-only startups do
            // not flash a window before `hideOnStartup` is read.
            if should_hide_on_startup(app.app_handle()) {
                hide_main_window(app.app_handle());
            } else {
                show_main_window(app.app_handle());
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application");

    // Apply Accessory policy before `app.run` so tao initializes with it in
    // `applicationDidFinishLaunching` rather than switching after setup.
    if should_hide_on_startup(app.handle()) {
        app.set_activation_policy(ActivationPolicy::Accessory);
    }

    app.run(|app, event| match event {
        // Prevent exit when all windows close, while allowing explicit `app.exit(...)`.
        RunEvent::ExitRequested { code, api, .. } if should_prevent_exit(code) => {
            api.prevent_exit();
        }
        RunEvent::Reopen {
            has_visible_windows,
            ..
        } if !has_visible_windows => show_main_window(app),
        _ => (),
    });
}

fn handle_window_event(window: &Window, event: &WindowEvent) {
    if window.label() == "main" {
        match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide_main_window(window.app_handle());
            }
            WindowEvent::ThemeChanged(theme) => {
                log::debug!("theme changed to: {theme}");
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;

    use super::{export_bindings, parse_hide_on_startup, should_prevent_exit, specta_builder};

    #[test]
    fn bindings_match_committed_typescript() {
        let dir = std::env::temp_dir().join("powrful-bindings-test");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bindings.ts");
        export_bindings(&specta_builder(), path.to_str().unwrap());
        let exported = fs::read_to_string(&path).unwrap();
        let committed = include_str!("../../src/bindings.ts");
        assert_eq!(exported, committed);
    }

    #[test]
    fn parse_hide_on_startup_defaults_to_false_on_missing_or_invalid_values() {
        assert!(!parse_hide_on_startup(None));
        assert!(!parse_hide_on_startup(Some(json!(false))));
        assert!(!parse_hide_on_startup(Some(json!(null))));
        assert!(!parse_hide_on_startup(Some(json!("true"))));
        assert!(!parse_hide_on_startup(Some(json!(1))));
        assert!(parse_hide_on_startup(Some(json!(true))));
    }

    #[test]
    fn should_prevent_exit_only_when_no_exit_code_is_provided() {
        assert!(should_prevent_exit(None));
        assert!(!should_prevent_exit(Some(0)));
        assert!(!should_prevent_exit(Some(1)));
    }
}
