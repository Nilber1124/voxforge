//! Profiles and hotkeys commands.

use tauri::{AppHandle, State};

use crate::error::AppResult;
use crate::hotkeys::HotkeyStatus;
use crate::persistence::models::*;
use crate::state::AppState;

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> AppResult<Vec<Profile>> {
    state.db.list_profiles()
}

#[tauri::command]
pub fn activate_profile(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<Profile> {
    state.activate_profile(&app, id)
}

/// Creates a profile. `copyFrom` duplicates another profile's settings
/// (used both for "duplicate" and "new from current").
#[tauri::command]
pub fn create_profile(
    state: State<'_, AppState>,
    name: String,
    icon: String,
    copy_from: Option<i64>,
) -> AppResult<Profile> {
    state.create_profile(&name, &icon, copy_from)
}

#[tauri::command]
pub fn rename_profile(state: State<'_, AppState>, id: i64, name: String, icon: String) -> AppResult<()> {
    state.rename_profile(id, &name, &icon)
}

#[tauri::command]
pub fn delete_profile(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.delete_profile(&app, id)
}

#[tauri::command]
pub fn set_default_profile(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.db.set_default_profile(id)
}

#[tauri::command]
pub fn set_hotkeys(
    app: AppHandle,
    state: State<'_, AppState>,
    bindings: Vec<HotkeyBinding>,
) -> AppResult<Vec<HotkeyBinding>> {
    state.set_hotkeys(&app, bindings)
}

#[tauri::command]
pub fn get_hotkey_status(state: State<'_, AppState>) -> HotkeyStatus {
    state.hotkeys.status()
}

#[tauri::command]
pub fn validate_accelerator(accelerator: String) -> AppResult<String> {
    crate::hotkeys::normalize_accelerator(&accelerator)
}
