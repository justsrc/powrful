use tauri::{Manager, Runtime, WebviewWindow, WebviewWindowBuilder};

pub trait WebviewWindowExt<R: Runtime>: Manager<R> + Sized {
    fn get_or_create_window(&self, label: &str) -> tauri::Result<(WebviewWindow<R>, bool)> {
        if let Some(window) = self.get_webview_window(label) {
            Ok((window, false))
        } else {
            let config = self
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == label)
                .ok_or(tauri::Error::WindowNotFound)?;
            WebviewWindowBuilder::from_config(self, config)?
                .build()
                .map(|window| (window, true))
        }
    }

    fn main_window(&self) -> Option<WebviewWindow<R>> {
        self.get_webview_window("main")
    }

    fn popover_window(&self) -> Option<WebviewWindow<R>> {
        self.get_webview_window("popover")
    }

    #[allow(dead_code)]
    fn settings_window(&self) -> Option<WebviewWindow<R>> {
        match self.get_or_create_window("settings") {
            Ok((window, _)) => Some(window),
            Err(error) => {
                log::error!("failed to open settings window: {error}");
                None
            }
        }
    }
}

impl<R: Runtime, T: Manager<R> + Sized> WebviewWindowExt<R> for T {}
