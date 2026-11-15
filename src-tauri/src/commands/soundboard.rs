//! Sound library, categories, boards and playback commands.

use tauri::{AppHandle, State};

use crate::error::AppResult;
use crate::persistence::models::*;
use crate::state::{AppState, ImportResult};

#[tauri::command]
pub async fn import_sounds(
    app: AppHandle,
    paths: Vec<String>,
    board_id: Option<i64>,
    category_id: Option<i64>,
) -> AppResult<ImportResult> {
    // Decoding can take a while: keep it off the main thread.
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        state.import_sounds(&app, paths, board_id, category_id)
    })
    .await
    .map_err(|e| crate::error::AppError::internal(e.to_string()))?
}

#[tauri::command]
pub fn update_sound(state: State<'_, AppState>, id: i64, patch: SoundPatch) -> AppResult<Sound> {
    state.update_sound(id, patch)
}

#[tauri::command]
pub fn delete_sound(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.delete_sound(&app, id)
}

/// Plays the sound or stops it when already playing. Returns `true` when it started.
#[tauri::command]
pub fn trigger_sound(state: State<'_, AppState>, id: i64) -> AppResult<bool> {
    state.trigger_sound(id)
}

#[tauri::command]
pub fn stop_sound(state: State<'_, AppState>, id: i64) {
    state.engine.stop(id);
}

#[tauri::command]
pub fn pause_sound(state: State<'_, AppState>, id: i64) {
    state.engine.toggle_pause(id);
}

#[tauri::command]
pub fn stop_all_sounds(state: State<'_, AppState>) {
    state.engine.stop_all();
}

#[tauri::command]
pub fn create_category(state: State<'_, AppState>, name: String, color: String) -> AppResult<Category> {
    state.db.create_category(&name, &color)
}

#[tauri::command]
pub fn update_category(state: State<'_, AppState>, id: i64, name: String, color: String) -> AppResult<()> {
    state.db.update_category(id, &name, &color)
}

#[tauri::command]
pub fn delete_category(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.db.delete_category(id)
}

#[tauri::command]
pub fn create_board(state: State<'_, AppState>, name: String, icon: String) -> AppResult<Board> {
    state.db.create_board(&name, &icon)
}

#[tauri::command]
pub fn update_board(state: State<'_, AppState>, id: i64, name: String, icon: String) -> AppResult<()> {
    state.db.update_board(id, &name, &icon)
}

#[tauri::command]
pub fn delete_board(state: State<'_, AppState>, id: i64) -> AppResult<Vec<Board>> {
    state.db.delete_board(id)?;
    state.db.list_boards()
}

#[tauri::command]
pub fn set_board_sounds(state: State<'_, AppState>, board_id: i64, sound_ids: Vec<i64>) -> AppResult<Vec<Board>> {
    state.db.set_board_sounds(board_id, &sound_ids)?;
    state.db.list_boards()
}

#[tauri::command]
pub fn add_sounds_to_board(state: State<'_, AppState>, board_id: i64, sound_ids: Vec<i64>) -> AppResult<Vec<Board>> {
    state.db.add_sounds_to_board(board_id, &sound_ids)?;
    state.db.list_boards()
}

#[tauri::command]
pub fn remove_sound_from_board(state: State<'_, AppState>, board_id: i64, sound_id: i64) -> AppResult<Vec<Board>> {
    state.db.remove_sound_from_board(board_id, sound_id)?;
    state.db.list_boards()
}

#[tauri::command]
pub fn set_active_board(state: State<'_, AppState>, board_id: Option<i64>) {
    state.set_active_board(board_id);
}
