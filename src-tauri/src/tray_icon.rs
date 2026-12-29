use objc2_app_kit::{NSFont, NSFontWeightRegular};
use tauri::{
    AppHandle, Manager, Runtime,
    menu::{Menu, MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_nspopover::{AppExt, ToPopoverOptions, WindowExt as _};
use tauri_plugin_pinia::ManagerExt;
use tauri_specta::Event;

use crate::{
    event::PowerUpdatedEvent, ext::WebviewWindowExt, open_settings_window, show_main_window,
    util::log_err,
};

pub fn setup_tray_icon<R: Runtime>(app: &impl Manager<R>) -> tauri::Result<()> {
    let show = MenuItemBuilder::new("Show Window").build(app)?;
    let settings = MenuItemBuilder::new("Settings").build(app)?;
    let quit = MenuItemBuilder::new("Quit").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&show)
        .item(&settings)
        .separator()
        .item(&quit)
        .build()?;

    // Keep the menu detached from NSStatusItem so AppKit does not swallow left
    // clicks on macOS 27 before TrayIconEvent::Click can toggle the popover.
    let menu_for_right_click = menu;
    let initial_title = PowerUpdatedEvent::new(0.0).0;

    let tray_icon = TrayIconBuilder::with_id("main")
        .title(&initial_title)
        .show_menu_on_left_click(false)
        .build(app)?;

    // Initialize NSPopover state anchored to the status bar button before
    // registering click handlers.
    app.popover_window()
        .ok_or(tauri::Error::WindowNotFound)?
        .to_popover(ToPopoverOptions {
            is_fullsize_content: false,
        });

    set_monospaced_status_bar_font(app.app_handle());
    // Re-sync TrayTarget dimensions after switching the button font so hit
    // testing matches the monospaced width before the first telemetry tick.
    log_err(tray_icon.set_title(Some(initial_title)), "set tray title");

    tray_icon.on_menu_event(move |app, event| match event.id() {
        val if val == show.id() => show_main_window(app),
        val if val == settings.id() => open_settings_window(app),
        val if val == quit.id() => {
            log_err(app.pinia().save_all_now(), "save preferences");
            app.exit(0);
        }
        _ => {}
    });

    tray_icon.on_tray_icon_event(move |tray_handle, event| {
        tauri_plugin_positioner::on_tray_event(tray_handle.app_handle(), &event);
        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                let handle = tray_handle.app_handle();
                if handle.is_popover_shown() {
                    handle.hide_popover();
                } else {
                    handle.show_popover();
                }
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Down,
                ..
            } => {
                let handle = tray_handle.app_handle();
                if handle.is_popover_shown() {
                    handle.hide_popover();
                }
                if let Err(error) = tray_handle.set_menu(Some(menu_for_right_click.clone())) {
                    log::error!("failed to attach tray menu: {error}");
                    return;
                }
                let button = handle.ns_statusbar_button();
                // SAFETY: `on_tray_icon_event` runs on the AppKit main thread and
                // the right-click menu was just attached to this status item.
                unsafe { button.performClick(None) };
                log_err(
                    tray_handle.set_menu(None::<Menu<R>>),
                    "detach tray menu after right click",
                );
            }
            _ => {}
        }
    });

    PowerUpdatedEvent::listen(app.app_handle(), move |event| {
        log_err(
            tray_icon.set_title(Some(event.payload.0)),
            "update tray title",
        );
    });

    Ok(())
}

/// Switch the status item's `NSStatusBarButton` to the monospaced-digit menu
/// bar font so digit changes do not shift the menu bar item width.
fn set_monospaced_status_bar_font<R: Runtime>(app: &AppHandle<R>) {
    let button = app.ns_statusbar_button();
    // SAFETY: `setup_tray_icon` runs on the AppKit main thread after `to_popover()`
    // anchors the status item button, and `NSFont`/`NSControl` calls are valid there.
    unsafe {
        let menu_font = NSFont::menuBarFontOfSize(0.0);
        let font = NSFont::monospacedDigitSystemFontOfSize_weight(
            menu_font.pointSize(),
            NSFontWeightRegular,
        );
        button.setFont(Some(&font));
    }
}
