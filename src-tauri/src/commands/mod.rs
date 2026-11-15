//! Tauri command layer. Each command validates its input and delegates to
//! [`crate::state::AppState`]. No audio processing happens here.

pub mod audio;
pub mod profiles;
pub mod settings;
pub mod soundboard;

use tauri::State;

use crate::error::AppResult;
use crate::state::{AppState, Bootstrap};

#[tauri::command]
pub fn get_bootstrap(state: State<'_, AppState>) -> AppResult<Bootstrap> {
    state.bootstrap()
}
