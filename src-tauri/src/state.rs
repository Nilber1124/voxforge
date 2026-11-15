//! Application state and orchestration between the audio engine, the
//! database, profiles, hotkeys, tray and UI events.
//!
//! Tauri commands are thin wrappers around the methods in this file.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::audio::telemetry::MeterSnapshot;
use crate::audio::types::*;
use crate::audio::{AudioEngine, AudioNotification};
use crate::error::{AppError, AppResult};
use crate::hotkeys::{self, HotkeyManager, HotkeyRequest, HotkeyStatus};
use crate::persistence::models::*;
use crate::persistence::Db;
use crate::soundboard::{self, decoder};
use crate::tray::{self, TrayHandle};

pub mod events {
    pub const METERS: &str = "vf://meters";
    pub const STATUS: &str = "vf://status";
    pub const DEVICES: &str = "vf://devices";
    pub const VOICE: &str = "vf://voice";
    pub const ERROR: &str = "vf://error";
    pub const CONFIG: &str = "vf://config";
    pub const HOTKEYS: &str = "vf://hotkeys";
    pub const SOUND_LOAD: &str = "vf://sound-load";
    pub const PROFILE: &str = "vf://profile";
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusPayload {
    pub status: EngineStatus,
    pub consumers: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePayload {
    pub sound_id: i64,
    pub state: Option<VoiceState>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundLoadPayload {
    pub sound_id: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub db_path: String,
    pub virtual_mic_node: String,
    pub virtual_mic_description: String,
    pub session_type: String,
    pub desktop: String,
    /// QA/dev aid: initial page from `VOXFORGE_START_PAGE`.
    pub start_page: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryUsage {
    pub bytes: u64,
    pub files: usize,
    pub sounds: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub config: EngineConfig,
    pub status: StatusPayload,
    pub devices: Vec<AudioDevice>,
    pub sounds: Vec<Sound>,
    pub categories: Vec<Category>,
    pub boards: Vec<Board>,
    pub profiles: Vec<Profile>,
    pub active_profile_id: i64,
    pub board_id: Option<i64>,
    pub hotkeys: Vec<HotkeyBinding>,
    pub hotkey_status: HotkeyStatus,
    pub settings: AppSettings,
    pub voices: HashMap<i64, VoiceState>,
    pub sound_errors: HashMap<i64, String>,
    pub loading_sounds: Vec<i64>,
    pub info: AppInfo,
    pub library: LibraryUsage,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportError {
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported: Vec<Sound>,
    pub errors: Vec<ImportError>,
    pub boards: Vec<Board>,
}

pub struct AppState {
    pub db: Db,
    pub engine: AudioEngine,
    pub settings: Mutex<AppSettings>,
    pub profile: Mutex<Profile>,
    pub sound_errors: Mutex<HashMap<i64, String>>,
    pub loading: Mutex<HashSet<i64>>,
    pub hotkeys: HotkeyManager,
    pub tray: Mutex<Option<TrayHandle>>,
    profile_dirty: AtomicBool,
    quitting: AtomicBool,
    pub data_dir: PathBuf,
}

fn presets() -> Vec<(&'static str, &'static str, ProfileData)> {
    let base = EngineConfig::default();
    let mut gaming = base.clone();
    gaming.denoise.intensity = 0.95;
    gaming.gate.threshold_db = -44.0;
    gaming.mixer.soundboard.volume = 0.8;
    let mut discord = base.clone();
    discord.denoise.intensity = 1.0;
    discord.gate.threshold_db = -50.0;
    discord.compressor.ratio = 2.5;
    discord.compressor.makeup_db = 3.0;
    let mut streaming = base.clone();
    streaming.denoise.intensity = 0.75;
    streaming.gate.threshold_db = -55.0;
    streaming.gate.release_ms = 250.0;
    streaming.compressor.threshold_db = -22.0;
    streaming.compressor.ratio = 4.0;
    streaming.compressor.makeup_db = 6.0;
    let mk = |engine| ProfileData { engine, board_id: None, hotkeys: vec![] };
    vec![
        ("Predeterminado", "sparkles", mk(base)),
        ("Gaming", "gamepad-2", mk(gaming)),
        ("Discord", "message-circle", mk(discord)),
        ("Streaming", "radio", mk(streaming)),
    ]
}

impl AppState {
    pub fn init(app: &AppHandle) -> AppResult<Self> {
        let data_dir = dirs::data_dir()
            .ok_or_else(|| AppError::internal("No se encontró el directorio de datos del usuario (XDG_DATA_HOME)."))?
            .join("voxforge");
        std::fs::create_dir_all(&data_dir)?;
        let db = Db::open(&data_dir.join("voxforge.db"))?;

        let mut settings = db.get_settings()?;
        if settings.library_dir.is_empty() {
            settings.library_dir = data_dir.join("sounds").to_string_lossy().into_owned();
        }
        std::fs::create_dir_all(&settings.library_dir)?;

        // First run: presets and a default board.
        if db.list_profiles()?.is_empty() {
            for (i, (name, icon, data)) in presets().into_iter().enumerate() {
                let p = db.create_profile(name, icon, &data)?;
                if i == 0 {
                    db.set_default_profile(p.id)?;
                }
            }
        }
        if db.list_boards()?.is_empty() {
            db.create_board("Principal", "layout-grid")?;
        }

        let profiles = db.list_profiles()?;
        let profile = settings
            .active_profile_id
            .and_then(|id| profiles.iter().find(|p| p.id == id).cloned())
            .or_else(|| profiles.iter().find(|p| p.is_default).cloned())
            .or_else(|| profiles.first().cloned())
            .ok_or_else(|| AppError::internal("No hay perfiles."))?;
        settings.active_profile_id = Some(profile.id);
        db.save_settings(&settings)?;

        let handle = app.clone();
        let engine = AudioEngine::start(profile.data.engine.clone(), move |n| on_audio(&handle, n));

        Ok(Self {
            db,
            engine,
            settings: Mutex::new(settings),
            profile: Mutex::new(profile),
            sound_errors: Mutex::new(HashMap::new()),
            loading: Mutex::new(HashSet::new()),
            hotkeys: HotkeyManager::new(),
            tray: Mutex::new(None),
            profile_dirty: AtomicBool::new(false),
            quitting: AtomicBool::new(false),
            data_dir,
        })
    }

    /// Background work started once the state is managed by Tauri.
    pub fn start_background(app: &AppHandle) {
        // Decode the library off the UI and audio threads.
        let a = app.clone();
        std::thread::Builder::new()
            .name("voxforge-library".into())
            .spawn(move || {
                let state = a.state::<AppState>();
                let sounds = state.db.list_sounds().unwrap_or_default();
                state.loading.lock().extend(sounds.iter().map(|s| s.id));
                for s in sounds {
                    state.load_sound_file(&a, &s);
                }
            })
            .ok();

        // Debounced profile persistence.
        let a = app.clone();
        std::thread::Builder::new()
            .name("voxforge-saver".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(400));
                let state = a.state::<AppState>();
                if state.profile_dirty.swap(false, Ordering::SeqCst) {
                    let p = state.profile.lock().clone();
                    if let Err(e) = state.db.save_profile_data(p.id, &p.data) {
                        log::error!("saving profile: {e}");
                    }
                }
            })
            .ok();

        // Meters at ~30 fps.
        let a = app.clone();
        std::thread::Builder::new()
            .name("voxforge-meters".into())
            .spawn(move || {
                let telemetry = a.state::<AppState>().engine.telemetry();
                loop {
                    std::thread::sleep(Duration::from_millis(33));
                    let visible = a
                        .get_webview_window("main")
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);
                    let snap: MeterSnapshot = telemetry.snapshot();
                    if visible {
                        let _ = a.emit(events::METERS, snap);
                    }
                }
            })
            .ok();

        // Tray + hotkeys.
        let state = app.state::<AppState>();
        let cfg = state.engine.config();
        *state.tray.lock() = Some(tray::spawn(app.clone(), cfg.virtual_mic_enabled, cfg.mixer.mic.muted));
        state.apply_hotkeys(app);
    }

    fn load_sound_file(&self, app: &AppHandle, s: &Sound) {
        let library = PathBuf::from(&self.settings.lock().library_dir);
        let result = soundboard::library_path(&library, &s.file_name).and_then(|p| {
            if !p.exists() {
                return Err(AppError::not_found(
                    "Archivo no encontrado en la biblioteca. Elimínalo y vuelve a importarlo.",
                ));
            }
            decoder::decode_file(&p)
        });
        let error = match result {
            Ok(decoded) => {
                self.engine.load_sound(s.id, Arc::new(decoded.data));
                self.sound_errors.lock().remove(&s.id);
                None
            }
            Err(e) => {
                let msg = e.to_string();
                self.sound_errors.lock().insert(s.id, msg.clone());
                Some(msg)
            }
        };
        self.loading.lock().remove(&s.id);
        let _ = app.emit(events::SOUND_LOAD, SoundLoadPayload { sound_id: s.id, error });
    }

    pub fn info(&self) -> AppInfo {
        AppInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            data_dir: self.data_dir.to_string_lossy().into_owned(),
            db_path: self.data_dir.join("voxforge.db").to_string_lossy().into_owned(),
            virtual_mic_node: crate::audio::pw_engine::VIRTUAL_MIC_NODE.into(),
            virtual_mic_description: crate::audio::pw_engine::VIRTUAL_MIC_DESCRIPTION.into(),
            session_type: std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "desconocido".into()),
            desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "desconocido".into()),
            start_page: std::env::var("VOXFORGE_START_PAGE").ok(),
        }
    }

    pub fn library_usage(&self) -> AppResult<LibraryUsage> {
        let dir = PathBuf::from(&self.settings.lock().library_dir);
        let (bytes, files) = soundboard::library_usage(&dir);
        Ok(LibraryUsage { bytes, files, sounds: self.db.list_sounds()?.len() })
    }

    pub fn bootstrap(&self) -> AppResult<Bootstrap> {
        let (status, consumers) = self.engine.status();
        let profile = self.profile.lock().clone();
        // Take each lock in its own statement: guards created inside the
        // struct literal would live until its end and deadlock library_usage().
        let settings = self.settings.lock().clone();
        let sound_errors = self.sound_errors.lock().clone();
        let loading_sounds: Vec<i64> = self.loading.lock().iter().copied().collect();
        let library = self.library_usage()?;
        Ok(Bootstrap {
            config: self.engine.config(),
            status: StatusPayload { status, consumers },
            devices: self.engine.devices(),
            sounds: self.db.list_sounds()?,
            categories: self.db.list_categories()?,
            boards: self.db.list_boards()?,
            profiles: self.db.list_profiles()?,
            active_profile_id: profile.id,
            board_id: profile.data.board_id,
            hotkeys: profile.data.hotkeys.clone(),
            hotkey_status: self.hotkeys.status(),
            settings,
            voices: self.engine.voices(),
            sound_errors,
            loading_sounds,
            info: self.info(),
            library,
        })
    }

    // ------------------------------------------------------------ engine

    /// Applies a change to the live engine configuration and stores it in
    /// the active profile (persisted by the debounced saver).
    pub fn update_engine(&self, app: &AppHandle, f: impl FnOnce(&mut EngineConfig)) -> EngineConfig {
        let cfg = self.engine.update_config(f);
        self.profile.lock().data.engine = cfg.clone();
        self.profile_dirty.store(true, Ordering::SeqCst);
        if let Some(t) = self.tray.lock().as_ref() {
            tray::update(t, cfg.virtual_mic_enabled, cfg.mixer.mic.muted);
        }
        let _ = app.emit(events::CONFIG, cfg.clone());
        cfg
    }

    pub fn toggle_virtual_mic(&self, app: &AppHandle) {
        self.update_engine(app, |c| c.virtual_mic_enabled = !c.virtual_mic_enabled);
    }

    pub fn toggle_mic_mute(&self, app: &AppHandle) {
        self.update_engine(app, |c| c.mixer.mic.muted = !c.mixer.mic.muted);
    }

    // -------------------------------------------------------- soundboard

    pub fn import_sounds(
        &self,
        app: &AppHandle,
        paths: Vec<String>,
        board_id: Option<i64>,
        category_id: Option<i64>,
    ) -> AppResult<ImportResult> {
        let library = PathBuf::from(&self.settings.lock().library_dir);
        let existing = self.db.list_sounds()?.len();
        let mut imported = Vec::new();
        let mut errors = Vec::new();
        for (i, raw) in paths.into_iter().enumerate() {
            let path = PathBuf::from(&raw);
            let file = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or(raw.clone());
            // Decode first: proves the file is valid before copying it.
            let decoded = match decoder::decode_file(&path) {
                Ok(d) => d,
                Err(e) => {
                    errors.push(ImportError { file, message: e.to_string() });
                    continue;
                }
            };
            let stored = match soundboard::copy_into_library(&path, &library) {
                Ok(name) => name,
                Err(e) => {
                    errors.push(ImportError { file, message: e.to_string() });
                    continue;
                }
            };
            let sound = match self.db.insert_sound(
                &soundboard::display_name(&path),
                &stored,
                &file,
                decoded.duration_ms,
                "audio-lines",
                soundboard::color_for(existing + i),
                category_id,
            ) {
                Ok(s) => s,
                Err(e) => {
                    let _ = std::fs::remove_file(library.join(&stored));
                    errors.push(ImportError { file, message: e.to_string() });
                    continue;
                }
            };
            self.engine.load_sound(sound.id, Arc::new(decoded.data));
            imported.push(sound);
        }
        if let Some(b) = board_id {
            let ids: Vec<i64> = imported.iter().map(|s| s.id).collect();
            self.db.add_sounds_to_board(b, &ids)?;
        }
        let _ = app;
        Ok(ImportResult { imported, errors, boards: self.db.list_boards()? })
    }

    pub fn delete_sound(&self, app: &AppHandle, id: i64) -> AppResult<()> {
        self.engine.unload_sound(id);
        let s = self.db.delete_sound(id)?;
        let library = PathBuf::from(&self.settings.lock().library_dir);
        if let Ok(p) = soundboard::library_path(&library, &s.file_name) {
            let _ = std::fs::remove_file(p);
        }
        self.sound_errors.lock().remove(&id);
        // Drop hotkeys bound to this sound in every profile.
        for mut p in self.db.list_profiles()? {
            let before = p.data.hotkeys.len();
            p.data.hotkeys.retain(|h| !matches!(h.action, HotkeyAction::PlaySound { sound_id } if sound_id == id));
            if p.data.hotkeys.len() != before {
                self.db.save_profile_data(p.id, &p.data)?;
                let mut active = self.profile.lock();
                if active.id == p.id {
                    active.data.hotkeys = p.data.hotkeys.clone();
                }
            }
        }
        self.apply_hotkeys(app);
        Ok(())
    }

    /// Plays a sound, or stops it if it is already playing.
    pub fn trigger_sound(&self, id: i64) -> AppResult<bool> {
        if let Some(err) = self.sound_errors.lock().get(&id) {
            return Err(AppError::invalid(err.clone()));
        }
        if self.loading.lock().contains(&id) {
            return Err(AppError::invalid("El sonido aún se está cargando."));
        }
        if self.engine.voices().get(&id) == Some(&VoiceState::Playing) {
            self.engine.stop(id);
            return Ok(false);
        }
        let s = self.db.get_sound(id)?;
        if !self.engine.play(id, s.volume, s.looped) {
            return Err(AppError::internal(
                "El motor de audio no está disponible. Comprueba que PipeWire está en ejecución.",
            ));
        }
        Ok(true)
    }

    pub fn update_sound(&self, id: i64, patch: SoundPatch) -> AppResult<Sound> {
        let s = self.db.update_sound(id, &patch)?;
        if patch.volume.is_some() {
            self.engine.set_voice_gain(id, s.volume);
        }
        if patch.looped.is_some() {
            self.engine.set_voice_loop(id, s.looped);
        }
        Ok(s)
    }

    pub fn set_active_board(&self, board_id: Option<i64>) {
        self.profile.lock().data.board_id = board_id;
        self.profile_dirty.store(true, Ordering::SeqCst);
    }

    // ---------------------------------------------------------- profiles

    fn flush_profile(&self) -> AppResult<()> {
        let p = self.profile.lock().clone();
        self.profile_dirty.store(false, Ordering::SeqCst);
        self.db.save_profile_data(p.id, &p.data)
    }

    pub fn activate_profile(&self, app: &AppHandle, id: i64) -> AppResult<Profile> {
        self.flush_profile()?;
        let p = self.db.get_profile(id)?;
        let engine_cfg = p.data.engine.clone();
        self.engine.update_config(|c| *c = engine_cfg);
        *self.profile.lock() = p.clone();
        {
            let mut s = self.settings.lock();
            s.active_profile_id = Some(id);
            self.db.save_settings(&s)?;
        }
        if let Some(t) = self.tray.lock().as_ref() {
            tray::update(t, p.data.engine.virtual_mic_enabled, p.data.engine.mixer.mic.muted);
        }
        self.apply_hotkeys(app);
        let _ = app.emit(events::PROFILE, p.clone());
        Ok(p)
    }

    pub fn create_profile(&self, name: &str, icon: &str, copy_from: Option<i64>) -> AppResult<Profile> {
        self.flush_profile()?;
        let data = match copy_from {
            Some(src) => self.db.get_profile(src)?.data,
            None => ProfileData::default(),
        };
        self.db.create_profile(name, icon, &data)
    }

    pub fn delete_profile(&self, app: &AppHandle, id: i64) -> AppResult<()> {
        self.db.delete_profile(id)?;
        if self.profile.lock().id == id {
            let fallback = self
                .db
                .list_profiles()?
                .into_iter()
                .find(|p| p.is_default)
                .ok_or_else(|| AppError::internal("No hay perfil predeterminado."))?;
            self.activate_profile(app, fallback.id)?;
        }
        Ok(())
    }

    pub fn rename_profile(&self, id: i64, name: &str, icon: &str) -> AppResult<()> {
        self.db.rename_profile(id, name, icon)?;
        let mut p = self.profile.lock();
        if p.id == id {
            p.name = name.trim().into();
            p.icon = icon.into();
        }
        Ok(())
    }

    // ----------------------------------------------------------- hotkeys

    pub fn set_hotkeys(&self, app: &AppHandle, mut bindings: Vec<HotkeyBinding>) -> AppResult<Vec<HotkeyBinding>> {
        hotkeys::validate_bindings(&mut bindings)?;
        self.profile.lock().data.hotkeys = bindings.clone();
        self.flush_profile()?;
        self.apply_hotkeys(app);
        Ok(bindings)
    }

    fn describe(&self, action: &HotkeyAction) -> String {
        match action {
            HotkeyAction::PlaySound { sound_id } => {
                let name = self.db.get_sound(*sound_id).map(|s| s.name).unwrap_or_else(|_| "sonido".into());
                format!("VOXFORGE · Reproducir «{name}»")
            }
            HotkeyAction::StopAll => "VOXFORGE · Detener todos los sonidos".into(),
            HotkeyAction::ToggleMicMute => "VOXFORGE · Silenciar / activar micrófono".into(),
            HotkeyAction::ToggleVirtualMic => "VOXFORGE · Activar / desactivar micrófono virtual".into(),
            HotkeyAction::SwitchProfile { profile_id } => {
                let name = self.db.get_profile(*profile_id).map(|p| p.name).unwrap_or_else(|_| "perfil".into());
                format!("VOXFORGE · Cambiar al perfil «{name}»")
            }
        }
    }

    pub fn apply_hotkeys(&self, app: &AppHandle) {
        let bindings = self.profile.lock().data.hotkeys.clone();
        let requests: Vec<HotkeyRequest> = bindings
            .into_iter()
            .map(|b| HotkeyRequest { description: self.describe(&b.action), binding: b })
            .collect();
        let a1 = app.clone();
        let a2 = app.clone();
        self.hotkeys.apply(
            requests,
            Arc::new(move |binding_id| {
                let a = a1.clone();
                // Leave the D-Bus task quickly; actions may touch the DB.
                std::thread::spawn(move || a.state::<AppState>().handle_hotkey(&a, &binding_id));
            }),
            Arc::new(move |status| {
                let _ = a2.emit(events::HOTKEYS, status);
            }),
        );
    }

    pub fn handle_hotkey(&self, app: &AppHandle, binding_id: &str) {
        let action = self
            .profile
            .lock()
            .data
            .hotkeys
            .iter()
            .find(|h| h.id == binding_id)
            .map(|h| h.action.clone());
        let Some(action) = action else { return };
        let result = match action {
            HotkeyAction::PlaySound { sound_id } => self.trigger_sound(sound_id).map(|_| ()),
            HotkeyAction::StopAll => {
                self.engine.stop_all();
                Ok(())
            }
            HotkeyAction::ToggleMicMute => {
                self.toggle_mic_mute(app);
                Ok(())
            }
            HotkeyAction::ToggleVirtualMic => {
                self.toggle_virtual_mic(app);
                Ok(())
            }
            HotkeyAction::SwitchProfile { profile_id } => self.activate_profile(app, profile_id).map(|p| {
                self.notify_desktop(app, "Perfil activo", &p.name);
            }),
        };
        if let Err(e) = result {
            let _ = app.emit(events::ERROR, e.to_string());
        }
    }

    // ---------------------------------------------------------- settings

    pub fn save_settings(&self, new: AppSettings) -> AppResult<AppSettings> {
        let mut s = self.settings.lock();
        let mut new = new;
        // Library location and active profile are changed through their own flows.
        new.library_dir = s.library_dir.clone();
        new.active_profile_id = s.active_profile_id;
        self.db.save_settings(&new)?;
        *s = new.clone();
        Ok(new)
    }

    /// Moves every sound file to a new library directory.
    pub fn move_library(&self, new_dir: &str) -> AppResult<AppSettings> {
        let new_dir = PathBuf::from(new_dir);
        if !new_dir.is_absolute() {
            return Err(AppError::invalid("Elige una carpeta con ruta absoluta."));
        }
        std::fs::create_dir_all(&new_dir)?;
        let old_dir = PathBuf::from(&self.settings.lock().library_dir);
        if old_dir == new_dir {
            return Ok(self.settings.lock().clone());
        }
        let sounds = self.db.list_sounds()?;
        // Copy everything first; only delete the originals once all copies succeeded.
        for s in &sounds {
            let src = soundboard::library_path(&old_dir, &s.file_name)?;
            if src.exists() {
                std::fs::copy(&src, new_dir.join(&s.file_name))?;
            }
        }
        for s in &sounds {
            let _ = std::fs::remove_file(old_dir.join(&s.file_name));
        }
        let mut st = self.settings.lock();
        st.library_dir = new_dir.to_string_lossy().into_owned();
        self.db.save_settings(&st)?;
        Ok(st.clone())
    }

    /// Deletes files in the library directory that no sound references.
    pub fn clean_library(&self) -> AppResult<usize> {
        let dir = PathBuf::from(&self.settings.lock().library_dir);
        let known: HashSet<String> = self.db.list_sounds()?.into_iter().map(|s| s.file_name).collect();
        let mut removed = 0;
        for entry in std::fs::read_dir(&dir)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_audio = Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| decoder::SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
                .unwrap_or(false);
            if entry.path().is_file() && is_audio && !known.contains(&name) && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Desktop notification through org.freedesktop.Notifications, only
    /// when enabled and the window is not visible.
    pub fn notify_desktop(&self, app: &AppHandle, summary: &str, body: &str) {
        if !self.settings.lock().notifications {
            return;
        }
        let visible = app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false);
        if visible {
            return;
        }
        let summary = summary.to_string();
        let body = body.to_string();
        tauri::async_runtime::spawn(async move {
            let Ok(conn) = zbus::Connection::session().await else { return };
            let hints: HashMap<&str, zbus::zvariant::Value> = HashMap::new();
            let _ = conn
                .call_method(
                    Some("org.freedesktop.Notifications"),
                    "/org/freedesktop/Notifications",
                    Some("org.freedesktop.Notifications"),
                    "Notify",
                    &("VOXFORGE", 0u32, "audio-input-microphone", summary, body, Vec::<String>::new(), hints, 4000i32),
                )
                .await;
        });
    }

    pub fn request_quit(&self, app: &AppHandle) {
        if self.quitting.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.flush_profile();
        self.engine.shutdown();
        if let Some(t) = self.tray.lock().take() {
            t.shutdown();
        }
        app.exit(0);
    }

    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::SeqCst)
    }
}

/// Engine notifications -> UI events (+ desktop notifications for problems).
fn on_audio(app: &AppHandle, n: AudioNotification) {
    match n {
        AudioNotification::Status(status, consumers) => {
            if let Some(state) = app.try_state::<AppState>() {
                if status.state == EngineState::Reconnecting {
                    state.notify_desktop(app, "Audio desconectado", "PipeWire no responde. Reintentando…");
                }
            }
            let _ = app.emit(events::STATUS, StatusPayload { status, consumers });
        }
        AudioNotification::Devices(list) => {
            let _ = app.emit(events::DEVICES, list);
        }
        AudioNotification::Voice(id, state) => {
            let _ = app.emit(events::VOICE, VoicePayload { sound_id: id, state });
        }
        AudioNotification::Error(e) => {
            let _ = app.emit(events::ERROR, e);
        }
    }
}
