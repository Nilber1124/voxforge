//! Device selection, DSP, mixer, monitoring and virtual-mic commands.

use tauri::{AppHandle, State};

use crate::audio::types::*;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[tauri::command]
pub fn set_input_device(app: AppHandle, state: State<'_, AppState>, name: Option<String>) -> AppResult<EngineConfig> {
    Ok(state.update_engine(&app, |c| c.input_device = name))
}

#[tauri::command]
pub fn set_virtual_mic(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> AppResult<EngineConfig> {
    Ok(state.update_engine(&app, |c| c.virtual_mic_enabled = enabled))
}

#[tauri::command]
pub fn set_denoise(app: AppHandle, state: State<'_, AppState>, params: DenoiseParams) -> AppResult<EngineConfig> {
    if !(0.0..=1.0).contains(&params.intensity) {
        return Err(AppError::invalid("La intensidad debe estar entre 0 y 100 %."));
    }
    Ok(state.update_engine(&app, |c| c.denoise = params))
}

#[tauri::command]
pub fn set_gate(app: AppHandle, state: State<'_, AppState>, params: GateParams) -> AppResult<EngineConfig> {
    let p = GateParams {
        threshold_db: params.threshold_db.clamp(-90.0, 0.0),
        attack_ms: params.attack_ms.clamp(0.1, 500.0),
        hold_ms: params.hold_ms.clamp(0.0, 2000.0),
        release_ms: params.release_ms.clamp(1.0, 3000.0),
        ..params
    };
    Ok(state.update_engine(&app, |c| c.gate = p))
}

#[tauri::command]
pub fn set_compressor(app: AppHandle, state: State<'_, AppState>, params: CompressorParams) -> AppResult<EngineConfig> {
    let p = CompressorParams {
        threshold_db: params.threshold_db.clamp(-60.0, 0.0),
        ratio: params.ratio.clamp(1.0, 20.0),
        attack_ms: params.attack_ms.clamp(0.1, 200.0),
        release_ms: params.release_ms.clamp(5.0, 2000.0),
        makeup_db: params.makeup_db.clamp(0.0, 24.0),
        ..params
    };
    Ok(state.update_engine(&app, |c| c.compressor = p))
}

#[derive(serde::Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    Mic,
    Soundboard,
    Monitor,
    Output,
}

#[tauri::command]
pub fn set_channel(
    app: AppHandle,
    state: State<'_, AppState>,
    channel: Channel,
    params: ChannelParams,
) -> AppResult<EngineConfig> {
    let p = ChannelParams { volume: params.volume.clamp(0.0, 1.5), muted: params.muted };
    Ok(state.update_engine(&app, |c| match channel {
        Channel::Mic => c.mixer.mic = p,
        Channel::Soundboard => c.mixer.soundboard = p,
        Channel::Monitor => c.mixer.monitor = p,
        Channel::Output => c.mixer.output = p,
    }))
}

#[tauri::command]
pub fn set_monitor(app: AppHandle, state: State<'_, AppState>, params: MonitorParams) -> AppResult<EngineConfig> {
    Ok(state.update_engine(&app, |c| c.monitor = params))
}

#[tauri::command]
pub fn set_buffer_size(app: AppHandle, state: State<'_, AppState>, frames: u32) -> AppResult<EngineConfig> {
    if !ALLOWED_BUFFER_FRAMES.contains(&frames) {
        return Err(AppError::invalid("Tamaño de buffer no permitido."));
    }
    Ok(state.update_engine(&app, |c| c.buffer_frames = frames))
}
