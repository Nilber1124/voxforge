//! VOXFORGE — real-time audio control center for Linux.
//!
//! Module map:
//! * [`audio`]       — engine facade, PipeWire integration, mixer core, voices
//! * [`dsp`]         — noise reduction, noise gate, compressor, limiter
//! * [`soundboard`]  — sound library import / decoding
//! * [`persistence`] — SQLite storage
//! * [`hotkeys`]     — global shortcuts via XDG portal
//! * [`tray`]        — StatusNotifierItem tray
//! * [`state`]       — orchestration between all of the above
//! * [`commands`]    — Tauri IPC surface

pub mod audio;
pub mod commands;
pub mod dsp;
pub mod error;
pub mod hotkeys;
pub mod persistence;
pub mod soundboard;
pub mod state;
pub mod tray;

use tauri::{Manager, WindowEvent};

use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let start_minimized_flag = std::env::args().any(|a| a == "--minimized");

    tauri::Builder::default()
        // Must be first: a second launch focuses the running instance instead
        // of creating a second virtual microphone.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = AppState::init(&handle).map_err(|e| {
                log::error!("startup failed: {e}");
                Box::<dyn std::error::Error>::from(e.to_string())
            })?;
            let start_minimized = start_minimized_flag || state.settings.lock().start_minimized;
            app.manage(state);
            AppState::start_background(&handle);
            if let Some(w) = app.get_webview_window("main") {
                if !start_minimized {
                    let _ = w.show();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            let Some(state) = app.try_state::<AppState>() else { return };
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    let to_tray = state.settings.lock().close_to_tray && state.tray.lock().is_some();
                    if to_tray && !state.is_quitting() {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        api.prevent_close();
                        state.request_quit(app);
                    }
                }
                WindowEvent::Resized(_) => {
                    let minimize_to_tray = state.settings.lock().minimize_to_tray && state.tray.lock().is_some();
                    if minimize_to_tray && window.is_minimized().unwrap_or(false) {
                        let _ = window.hide();
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::audio::set_input_device,
            commands::audio::set_virtual_mic,
            commands::audio::set_denoise,
            commands::audio::set_gate,
            commands::audio::set_compressor,
            commands::audio::set_channel,
            commands::audio::set_monitor,
            commands::audio::set_buffer_size,
            commands::soundboard::import_sounds,
            commands::soundboard::update_sound,
            commands::soundboard::delete_sound,
            commands::soundboard::trigger_sound,
            commands::soundboard::stop_sound,
            commands::soundboard::pause_sound,
            commands::soundboard::stop_all_sounds,
            commands::soundboard::create_category,
            commands::soundboard::update_category,
            commands::soundboard::delete_category,
            commands::soundboard::create_board,
            commands::soundboard::update_board,
            commands::soundboard::delete_board,
            commands::soundboard::set_board_sounds,
            commands::soundboard::add_sounds_to_board,
            commands::soundboard::remove_sound_from_board,
            commands::soundboard::set_active_board,
            commands::profiles::list_profiles,
            commands::profiles::activate_profile,
            commands::profiles::create_profile,
            commands::profiles::rename_profile,
            commands::profiles::delete_profile,
            commands::profiles::set_default_profile,
            commands::profiles::set_hotkeys,
            commands::profiles::get_hotkey_status,
            commands::profiles::validate_accelerator,
            commands::settings::save_settings,
            commands::settings::move_library,
            commands::settings::clean_library,
            commands::settings::library_usage,
            commands::settings::open_folder,
            commands::settings::quit_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building VOXFORGE")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                if let Some(state) = app.try_state::<AppState>() {
                    // Make sure the virtual microphone is removed cleanly.
                    if !state.is_quitting() {
                        state.engine.shutdown();
                    }
                }
            }
        });
}
