//! Audio engine facade.
//!
//! [`AudioEngine`] is the only type the rest of the application talks to.
//! It owns a supervisor thread that runs the PipeWire loop
//! ([`pw_engine::run`]) and restarts it with back-off whenever PipeWire goes
//! away (e.g. `systemctl --user restart pipewire`), re-applying the full
//! configuration and re-loading every sound so the user does not notice.
//!
//! Communication:
//! * app -> engine: [`EngineCommand`] over a `pipewire::channel` (wakes the
//!   loop, never blocks the caller);
//! * engine -> app: [`EngineEvent`] / [`CoreEvent`] over bounded crossbeam
//!   channels (`try_send`, never blocks the audio side);
//! * meters: lock-free atomics in [`telemetry::Telemetry`].

pub mod core;
pub mod fifo;
pub mod pw_engine;
pub mod telemetry;
pub mod types;
pub mod voices;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use parking_lot::Mutex;

use self::core::{CoreEvent, EngineCore};
use telemetry::Telemetry;
use types::{AudioDevice, EngineConfig, EngineState, EngineStatus, SoundHandle, VoiceState};

pub enum EngineCommand {
    SetConfig(Box<EngineConfig>),
    LoadSound(i64, SoundHandle),
    UnloadSound(i64),
    Play { id: i64, gain: f32, looped: bool },
    Stop(i64),
    StopAll,
    TogglePause(i64),
    SetVoiceGain(i64, f32),
    SetVoiceLoop(i64, bool),
    Shutdown,
}

pub enum EngineEvent {
    /// Status plus names of the applications using the virtual microphone.
    Status(EngineStatus, Vec<String>),
    Devices(Vec<AudioDevice>),
}

/// Events delivered to the application layer.
#[derive(Debug, Clone)]
pub enum AudioNotification {
    Status(EngineStatus, Vec<String>),
    Devices(Vec<AudioDevice>),
    Voice(i64, Option<VoiceState>),
    Error(String),
}

type Notify = Arc<dyn Fn(AudioNotification) + Send + Sync>;

struct Inner {
    sender: Mutex<Option<pipewire::channel::Sender<EngineCommand>>>,
    config: Mutex<EngineConfig>,
    sounds: Mutex<HashMap<i64, SoundHandle>>,
    telemetry: Arc<Telemetry>,
    status: Mutex<(EngineStatus, Vec<String>)>,
    devices: Mutex<Vec<AudioDevice>>,
    voices: Mutex<HashMap<i64, VoiceState>>,
    shutdown: AtomicBool,
    notify: Notify,
}

pub struct AudioEngine {
    inner: Arc<Inner>,
    supervisor: Mutex<Option<JoinHandle<()>>>,
}

impl AudioEngine {
    pub fn start(config: EngineConfig, notify: impl Fn(AudioNotification) + Send + Sync + 'static) -> Self {
        let inner = Arc::new(Inner {
            sender: Mutex::new(None),
            config: Mutex::new(config),
            sounds: Mutex::new(HashMap::new()),
            telemetry: Arc::new(Telemetry::default()),
            status: Mutex::new((EngineStatus::default(), Vec::new())),
            devices: Mutex::new(Vec::new()),
            voices: Mutex::new(HashMap::new()),
            shutdown: AtomicBool::new(false),
            notify: Arc::new(notify),
        });
        let sup_inner = inner.clone();
        let handle = std::thread::Builder::new()
            .name("voxforge-audio".into())
            .spawn(move || supervisor(sup_inner))
            .expect("spawn audio supervisor");
        Self { inner, supervisor: Mutex::new(Some(handle)) }
    }

    fn send(&self, cmd: EngineCommand) -> bool {
        match self.inner.sender.lock().as_ref() {
            Some(tx) => tx.send(cmd).is_ok(),
            None => false,
        }
    }

    pub fn telemetry(&self) -> Arc<Telemetry> {
        self.inner.telemetry.clone()
    }

    pub fn config(&self) -> EngineConfig {
        self.inner.config.lock().clone()
    }

    pub fn status(&self) -> (EngineStatus, Vec<String>) {
        self.inner.status.lock().clone()
    }

    pub fn devices(&self) -> Vec<AudioDevice> {
        self.inner.devices.lock().clone()
    }

    pub fn voices(&self) -> HashMap<i64, VoiceState> {
        self.inner.voices.lock().clone()
    }

    /// Mutates the configuration and pushes it to the engine.
    pub fn update_config(&self, f: impl FnOnce(&mut EngineConfig)) -> EngineConfig {
        let cfg = {
            let mut c = self.inner.config.lock();
            f(&mut c);
            c.clone()
        };
        self.send(EngineCommand::SetConfig(Box::new(cfg.clone())));
        cfg
    }

    pub fn load_sound(&self, id: i64, data: SoundHandle) {
        self.inner.sounds.lock().insert(id, data.clone());
        self.send(EngineCommand::LoadSound(id, data));
    }

    pub fn unload_sound(&self, id: i64) {
        self.inner.sounds.lock().remove(&id);
        self.send(EngineCommand::UnloadSound(id));
    }

    pub fn is_loaded(&self, id: i64) -> bool {
        self.inner.sounds.lock().contains_key(&id)
    }

    pub fn play(&self, id: i64, gain: f32, looped: bool) -> bool {
        self.send(EngineCommand::Play { id, gain, looped })
    }

    pub fn stop(&self, id: i64) {
        self.send(EngineCommand::Stop(id));
    }

    pub fn stop_all(&self) {
        self.send(EngineCommand::StopAll);
    }

    pub fn toggle_pause(&self, id: i64) {
        self.send(EngineCommand::TogglePause(id));
    }

    pub fn set_voice_gain(&self, id: i64, gain: f32) {
        self.send(EngineCommand::SetVoiceGain(id, gain));
    }

    pub fn set_voice_loop(&self, id: i64, looped: bool) {
        self.send(EngineCommand::SetVoiceLoop(id, looped));
    }

    /// Stops the engine and waits (bounded) for PipeWire resources to be
    /// released, so the virtual microphone disappears cleanly.
    pub fn shutdown(&self) {
        self.inner.shutdown.store(true, Ordering::SeqCst);
        self.send(EngineCommand::Shutdown);
        if let Some(handle) = self.supervisor.lock().take() {
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !handle.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

fn set_status(inner: &Inner, f: impl FnOnce(&mut EngineStatus)) {
    let snapshot = {
        let mut s = inner.status.lock();
        f(&mut s.0);
        s.clone()
    };
    (inner.notify)(AudioNotification::Status(snapshot.0, snapshot.1));
}

fn supervisor(inner: Arc<Inner>) {
    pipewire::init();

    // Engine -> app event forwarder (lives for the whole process).
    let (ev_tx, ev_rx) = crossbeam_channel::bounded::<EngineEvent>(256);
    let fwd_inner = inner.clone();
    std::thread::Builder::new()
        .name("voxforge-events".into())
        .spawn(move || {
            for ev in ev_rx.iter() {
                match ev {
                    EngineEvent::Status(status, consumers) => {
                        *fwd_inner.status.lock() = (status.clone(), consumers.clone());
                        (fwd_inner.notify)(AudioNotification::Status(status, consumers));
                    }
                    EngineEvent::Devices(list) => {
                        *fwd_inner.devices.lock() = list.clone();
                        (fwd_inner.notify)(AudioNotification::Devices(list));
                    }
                }
            }
        })
        .expect("spawn event forwarder");

    let mut backoff = Duration::from_millis(500);
    while !inner.shutdown.load(Ordering::SeqCst) {
        let (tx, rx) = pipewire::channel::channel::<EngineCommand>();
        *inner.sender.lock() = Some(tx);

        let (core_tx, core_rx) = crossbeam_channel::bounded::<CoreEvent>(1024);
        let core_inner = inner.clone();
        let core_fwd = std::thread::Builder::new()
            .name("voxforge-voices".into())
            .spawn(move || {
                for ev in core_rx.iter() {
                    match ev {
                        CoreEvent::Voice(id, state) => {
                            {
                                let mut v = core_inner.voices.lock();
                                match state {
                                    Some(s) => {
                                        v.insert(id, s);
                                    }
                                    None => {
                                        v.remove(&id);
                                    }
                                }
                            }
                            (core_inner.notify)(AudioNotification::Voice(id, state));
                        }
                        CoreEvent::MissingSound(id) => (core_inner.notify)(AudioNotification::Error(format!(
                            "El sonido {id} no está cargado en el motor de audio."
                        ))),
                        CoreEvent::VoiceLimit(_) => (core_inner.notify)(AudioNotification::Error(
                            "Límite de sonidos simultáneos alcanzado (32). Detén alguno.".into(),
                        )),
                    }
                }
            })
            .expect("spawn voice forwarder");

        set_status(&inner, |s| {
            s.state = EngineState::Starting;
        });

        let config = inner.config.lock().clone();
        let sounds: Vec<(i64, SoundHandle)> =
            inner.sounds.lock().iter().map(|(k, v)| (*k, v.clone())).collect();
        let core = EngineCore::new(inner.telemetry.clone(), core_tx);
        let started = std::time::Instant::now();
        let result = pw_engine::run(config, sounds, rx, ev_tx.clone(), core);
        *inner.sender.lock() = None;
        let _ = core_fwd.join();

        // Any voice that was playing is gone with the old graph.
        let ended: Vec<i64> = inner.voices.lock().drain().map(|(k, _)| k).collect();
        for id in ended {
            (inner.notify)(AudioNotification::Voice(id, None));
        }

        match result {
            Ok(()) => break,
            Err(e) => {
                if inner.shutdown.load(Ordering::SeqCst) {
                    break;
                }
                log::warn!("audio engine stopped: {e}; retrying in {backoff:?}");
                set_status(&inner, |s| {
                    s.state = EngineState::Reconnecting;
                    s.last_error = Some(e.clone());
                    s.virtual_mic_consumers = 0;
                });
                std::thread::sleep(backoff);
                // Reset back-off after a long healthy run.
                backoff = if started.elapsed() > Duration::from_secs(30) {
                    Duration::from_millis(500)
                } else {
                    (backoff * 2).min(Duration::from_secs(5))
                };
            }
        }
    }
    set_status(&inner, |s| s.state = EngineState::Stopped);
}
