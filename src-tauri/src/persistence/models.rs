//! Persisted entities (serialised to the UI in camelCase).

use serde::{Deserialize, Serialize};

use crate::audio::types::EngineConfig;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sound {
    pub id: i64,
    pub name: String,
    /// File name inside the sound library directory.
    pub file_name: String,
    pub original_name: String,
    pub duration_ms: u64,
    pub icon: String,
    pub color: String,
    /// Linear 0..=1.5
    pub volume: f32,
    pub looped: bool,
    pub favorite: bool,
    pub category_id: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SoundPatch {
    pub name: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub volume: Option<f32>,
    pub looped: Option<bool>,
    pub favorite: Option<bool>,
    /// `Some(None)` clears the category.
    #[serde(default, with = "double_option")]
    pub category_id: Option<Option<i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub position: i64,
    pub sound_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HotkeyAction {
    /// Plays the sound, or stops it if it is already playing.
    #[serde(rename_all = "camelCase")]
    PlaySound { sound_id: i64 },
    StopAll,
    ToggleMicMute,
    ToggleVirtualMic,
    #[serde(rename_all = "camelCase")]
    SwitchProfile { profile_id: i64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyBinding {
    /// Stable id used as the portal shortcut id.
    pub id: String,
    /// XDG shortcut syntax, e.g. `CTRL+SHIFT+F1`.
    pub accelerator: String,
    pub action: HotkeyAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileData {
    pub engine: EngineConfig,
    pub board_id: Option<i64>,
    pub hotkeys: Vec<HotkeyBinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: i64,
    pub name: String,
    pub icon: String,
    pub is_default: bool,
    pub data: ProfileData,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub library_dir: String,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub autostart: bool,
    pub notifications: bool,
    pub theme: String,
    pub active_profile_id: Option<i64>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            library_dir: String::new(),
            minimize_to_tray: false,
            close_to_tray: true,
            start_minimized: false,
            autostart: false,
            notifications: true,
            theme: "graphite".into(),
            active_profile_id: None,
        }
    }
}

/// Serde helper: distinguishes "field absent" from "field: null".
mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<Option<i64>>, s: S) -> Result<S::Ok, S::Error> {
        v.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
        Ok(Some(Option::deserialize(d)?))
    }
}
