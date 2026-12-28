use powrful_core::ffi::{Action, InterfaceType};
use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;
use tauri_specta::Event;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    Light,
    Dark,
    System,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub enum StatusBarItem {
    #[default]
    System,
    Screen,
    Heatpipe,
}

// Fall back to `System` when older builds persisted an obsolete variant
// such as `"none"` so preference events do not fail deserialization.
impl<'de> Deserialize<'de> for StatusBarItem {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        match raw.as_str() {
            "system" => Ok(Self::System),
            "screen" => Ok(Self::Screen),
            "heatpipe" => Ok(Self::Heatpipe),
            other => {
                log::warn!("unknown statusBarItem {other:?}; falling back to system");
                Ok(Self::System)
            }
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Event, Type)]
#[serde(rename_all = "camelCase")]
pub enum PreferenceEvent {
    Theme(Theme),
    AnimationsEnabled(bool),
    UpdateInterval(u32),
    Language(String),
    StatusBarItem(StatusBarItem),
    StatusBarShowCharging(bool),
    HideOnStartup(bool),
}

#[derive(Serialize, Deserialize, Debug, Clone, Event, Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceEvent {
    pub udid: String,
    pub name: String,
    pub interface: InterfaceType,
    pub action: Action,
}

#[derive(Serialize, Deserialize, Debug, Clone, Event, Type)]
pub struct PowerUpdatedEvent(pub String);

#[derive(Serialize, Deserialize, Debug, Clone, Event, Type)]
pub struct WindowLoadedEvent;

#[cfg(test)]
mod tests {
    use super::{PreferenceEvent, StatusBarItem};

    #[test]
    fn unknown_status_bar_item_falls_back_to_system() {
        assert_eq!(
            serde_json::from_str::<StatusBarItem>("\"screen\"").unwrap(),
            StatusBarItem::Screen
        );
        assert_eq!(
            serde_json::from_str::<StatusBarItem>("\"none\"").unwrap(),
            StatusBarItem::System
        );
    }

    #[test]
    fn hide_on_startup_event_round_trips_camel_case() {
        for enabled in [false, true] {
            let event = PreferenceEvent::HideOnStartup(enabled);
            let json = serde_json::to_string(&event).unwrap();
            assert_eq!(json, format!("{{\"hideOnStartup\":{enabled}}}"));
            assert_eq!(
                serde_json::from_str::<PreferenceEvent>(&json).unwrap(),
                event
            );
        }
    }
}
