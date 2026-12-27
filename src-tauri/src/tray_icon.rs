use std::{
    process,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
};

use tauri::{
    menu::{Menu, MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, Runtime,
};
use tauri_plugin_nspopover::{AppExt, WindowExt as _};
use tauri_specta::Event;

use crate::{event::PowerUpdatedEvent, ext::WebviewWindowExt, show_main_window, util::log_err};

const FONT_ATTEMPTS: u8 = 5;

pub fn setup_tray_icon<R: Runtime>(app: &impl Manager<R>) -> tauri::Result<()> {
    let show = MenuItemBuilder::new("Show Window").build(app)?;
    let quit = MenuItemBuilder::new("Quit").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&show)
        .separator()
        .item(&quit)
        .build()?;

    // Keep the menu detached from NSStatusItem so AppKit does not swallow left
    // clicks on macOS 27 before TrayIconEvent::Click can toggle the popover.
    let menu_for_right_click = menu;

    let tray_icon = TrayIconBuilder::with_id("main")
        .title(PowerUpdatedEvent::new(0.0).0)
        .menu_on_left_click(false)
        .build(app)?;

    // Initialize NSPopover state anchored to the status bar button before
    // registering click handlers.
    app.popover_window()
        .ok_or(tauri::Error::WindowNotFound)?
        .to_popover();

    tray_icon.on_menu_event(move |app, event| match event.id() {
        val if val == show.id() => show_main_window(app),
        val if val == quit.id() => {
            app.cleanup_before_exit();
            process::exit(0);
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
                log_err(
                    tray_handle.set_menu(None::<Menu<R>>),
                    "detach tray menu before toggling popover",
                );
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
                if let Err(error) = tray_handle.set_menu(Some(menu_for_right_click.clone())) {
                    log::error!("failed to attach tray menu: {error}");
                    return;
                }
                let button = tray_handle.app_handle().ns_statusbar_button();
                unsafe { button.performClick(None) };
                log_err(
                    tray_handle.set_menu(None::<Menu<R>>),
                    "detach tray menu after right click",
                );
            }
            _ => {}
        }
    });

    let font_attempts = Arc::new(AtomicU8::new(0));
    PowerUpdatedEvent::listen(app.app_handle(), move |event| {
        log_err(
            tray_icon.set_title(Some(event.payload.0)),
            "update tray title",
        );
        schedule_monospaced_status_bar_font(tray_icon.app_handle(), &font_attempts);
    });

    Ok(())
}

fn schedule_monospaced_status_bar_font<R: Runtime>(
    app: &tauri::AppHandle<R>,
    attempts: &Arc<AtomicU8>,
) {
    if attempts.load(Ordering::Relaxed) >= FONT_ATTEMPTS {
        return;
    }
    let attempts = Arc::clone(attempts);
    log_err(
        app.run_on_main_thread(move || {
            // SAFETY: Dispatched to the AppKit main thread.
            if unsafe { use_monospaced_digits_in_status_bar() } {
                attempts.store(u8::MAX, Ordering::Relaxed);
            } else if attempts.fetch_add(1, Ordering::Relaxed) + 1 == FONT_ATTEMPTS {
                log::warn!("status bar button not found; menu bar width may jitter");
            }
        }),
        "schedule status bar font update",
    );
}

/// Switch the status item's `NSButton` to the monospaced-digit menu bar font
/// so proportional digits do not shift menu bar width.
///
/// # Safety
/// Must be called on the AppKit main thread.
unsafe fn use_monospaced_digits_in_status_bar() -> bool {
    use cocoa::base::{id, nil, BOOL, NO};
    use objc::{class, msg_send, runtime::Class, sel, sel_impl};

    unsafe fn find_button(view: id, button_class: &Class) -> Option<id> {
        if view == nil {
            return None;
        }
        let is_button: BOOL = msg_send![view, isKindOfClass: button_class];
        if is_button != NO {
            return Some(view);
        }
        let subviews: id = msg_send![view, subviews];
        let count: usize = msg_send![subviews, count];
        (0..count).find_map(|index| {
            let child: id = msg_send![subviews, objectAtIndex: index];
            find_button(child, button_class)
        })
    }

    let (Some(status_window_class), Some(button_class)) =
        (Class::get("NSStatusBarWindow"), Class::get("NSButton"))
    else {
        return false;
    };

    let font_size: f64 = {
        let menu_font: id = msg_send![class!(NSFont), menuBarFontOfSize: 0.0f64];
        msg_send![menu_font, pointSize]
    };
    let font: id =
        msg_send![class!(NSFont), monospacedDigitSystemFontOfSize: font_size weight: 0.0f64];
    if font == nil {
        return false;
    }

    let app: id = msg_send![class!(NSApplication), sharedApplication];
    let windows: id = msg_send![app, windows];
    let count: usize = msg_send![windows, count];
    let mut found = false;
    for index in 0..count {
        let window: id = msg_send![windows, objectAtIndex: index];
        let is_status_window: BOOL = msg_send![window, isKindOfClass: status_window_class];
        if is_status_window == NO {
            continue;
        }
        let content: id = msg_send![window, contentView];
        if let Some(button) = find_button(content, button_class) {
            let _: () = msg_send![button, setFont: font];
            found = true;
        }
    }
    found
}
