//! Application settings, storage management and app lifecycle commands.

use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt;

use crate::error::{AppError, AppResult};
use crate::persistence::models::AppSettings;
use crate::state::{AppState, LibraryUsage};

#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: AppSettings) -> AppResult<AppSettings> {
    let autolaunch = app.autolaunch();
    let currently = autolaunch.is_enabled().unwrap_or(false);
    if settings.autostart != currently {
        let r = if settings.autostart { autolaunch.enable() } else { autolaunch.disable() };
        r.map_err(|e| AppError::internal(format!("No se pudo configurar el inicio automático: {e}")))?;
    }
    state.save_settings(settings)
}

#[tauri::command]
pub fn move_library(state: State<'_, AppState>, dir: String) -> AppResult<AppSettings> {
    state.move_library(&dir)
}

#[tauri::command]
pub fn clean_library(state: State<'_, AppState>) -> AppResult<usize> {
    state.clean_library()
}

#[tauri::command]
pub fn library_usage(state: State<'_, AppState>) -> AppResult<LibraryUsage> {
    state.library_usage()
}

/// Opens a folder managed by VOXFORGE in the user's file manager.
#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, which: String) -> AppResult<()> {
    let path = match which.as_str() {
        "library" => state.settings.lock().library_dir.clone(),
        "data" => state.data_dir.to_string_lossy().into_owned(),
        _ => return Err(AppError::invalid("Carpeta desconocida.")),
    };
    std::process::Command::new("xdg-open")
        .arg(&path)
        .spawn()
        .map_err(|e| AppError::internal(format!("No se pudo abrir el gestor de archivos: {e}")))?;
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle, state: State<'_, AppState>) {
    state.request_quit(&app);
}
