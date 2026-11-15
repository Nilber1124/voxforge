//! PipeWire integration. Runs on its own thread with a PipeWire main loop.
//!
//! Nodes created by VOXFORGE (all as the current user, no config files):
//!
//! | node.name               | media.class            | role                               |
//! |-------------------------|------------------------|------------------------------------|
//! | `voxforge.capture`      | Stream/Input/Audio     | reads the physical microphone      |
//! | `voxforge.virtual_mic`  | Audio/Source/Virtual   | **the virtual microphone** apps see|
//! | `voxforge.monitor`      | Stream/Output/Audio    | local monitoring to a sink         |
//!
//! The virtual microphone is a `pw_stream` in the *output* direction whose
//! `media.class` is `Audio/Source/Virtual` (same mechanism as
//! `pw-loopback --playback-props media.class=Audio/Source`). PipeWire then
//! publishes it as a regular source: it shows up in `pactl list sources`,
//! pavucontrol, Discord, OBS, browsers, etc. It exists only while VOXFORGE
//! runs and is removed automatically when the process exits.
//!
//! All stream callbacks run on this loop thread (no `RT_PROCESS`), so the
//! shared `EngineCore` can live in an `Rc<RefCell<_>>` without locks. The
//! callbacks never allocate, never block and never touch the disk.
//!
//! A reconciliation pass (on every command and on a 100 ms timer) compares
//! the desired configuration with the live graph and creates / destroys
//! streams accordingly. This single code path handles user changes, device
//! hot-plug, device removal and default-device changes.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::Sender;
use pipewire as pw;
use pw::metadata::Metadata;
use pw::spa;
use pw::spa::pod::Pod;
use pw::stream::{StreamFlags, StreamListener, StreamRc, StreamState};
use pw::types::ObjectType;

use super::core::{EngineCore, MAX_FRAMES};
use super::types::{
    AudioDevice, DeviceKind, EngineConfig, EngineState, EngineStatus, SoundHandle, StreamStatus,
};
use super::{EngineCommand, EngineEvent};

pub const VIRTUAL_MIC_NODE: &str = "voxforge.virtual_mic";
pub const VIRTUAL_MIC_DESCRIPTION: &str = "VOXFORGE Virtual Microphone";
const CAPTURE_NODE: &str = "voxforge.capture";
const MONITOR_NODE: &str = "voxforge.monitor";
const OWN_PREFIX: &str = "voxforge.";
const RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clock {
    Virtual,
    Monitor,
    Capture,
}

#[derive(Debug, Clone)]
struct NodeInfo {
    name: String,
    description: String,
    media_class: String,
    app_name: Option<String>,
}

#[derive(Default)]
struct Graph {
    nodes: BTreeMap<u32, NodeInfo>,
    /// link id -> (output node, input node)
    links: HashMap<u32, (u32, u32)>,
    default_source: Option<String>,
    default_sink: Option<String>,
}

impl Graph {
    fn find_by_name(&self, name: &str) -> Option<(u32, &NodeInfo)> {
        self.nodes.iter().find(|(_, n)| n.name == name).map(|(id, n)| (*id, n))
    }

    fn is_physical_source(n: &NodeInfo) -> bool {
        (n.media_class == "Audio/Source" || n.media_class == "Audio/Source/Virtual")
            && !n.name.starts_with(OWN_PREFIX)
    }

    fn is_sink(n: &NodeInfo) -> bool {
        n.media_class == "Audio/Sink" && !n.name.starts_with(OWN_PREFIX)
    }

    fn devices(&self) -> Vec<AudioDevice> {
        let mut out: Vec<AudioDevice> = self
            .nodes
            .iter()
            .filter_map(|(id, n)| {
                let kind = if Self::is_physical_source(n) {
                    DeviceKind::Input
                } else if Self::is_sink(n) {
                    DeviceKind::Output
                } else {
                    return None;
                };
                let is_default = match kind {
                    DeviceKind::Input => self.default_source.as_deref() == Some(&n.name),
                    DeviceKind::Output => self.default_sink.as_deref() == Some(&n.name),
                };
                Some(AudioDevice {
                    id: *id,
                    name: n.name.clone(),
                    description: n.description.clone(),
                    kind,
                    is_default,
                })
            })
            .collect();
        out.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.description.cmp(&b.description)));
        out
    }

    /// Input node to capture from, never one of our own nodes (prevents a
    /// virtual-mic -> capture feedback loop even if the user made the
    /// VOXFORGE mic the system default).
    fn resolve_input(&self, wanted: Option<&str>) -> Result<String, InputProblem> {
        if let Some(name) = wanted {
            return match self.find_by_name(name) {
                Some((_, n)) if Self::is_physical_source(n) => Ok(name.to_string()),
                _ => Err(InputProblem::Missing),
            };
        }
        if let Some(def) = self.default_source.as_deref() {
            if let Some((_, n)) = self.find_by_name(def) {
                if Self::is_physical_source(n) {
                    return Ok(def.to_string());
                }
            }
        }
        self.nodes
            .values()
            .find(|n| Self::is_physical_source(n) && n.media_class == "Audio/Source")
            .map(|n| n.name.clone())
            .ok_or(InputProblem::NoDevices)
    }

    fn consumers_of(&self, node_id: u32) -> Vec<u32> {
        let set: HashSet<u32> =
            self.links.values().filter(|(o, _)| *o == node_id).map(|(_, i)| *i).collect();
        set.into_iter().collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputProblem {
    Missing,
    NoDevices,
}

/// Status cells written by stream callbacks (Cell = no borrow conflicts).
struct StreamFlagsCells {
    capture: Cell<StreamStatus>,
    virtual_mic: Cell<StreamStatus>,
    monitor: Cell<StreamStatus>,
    last_error: RefCell<Option<String>>,
}

struct LiveStream {
    stream: StreamRc,
    _listener: StreamListener<()>,
    /// What this stream was created for (target node name, or "default").
    key: String,
}

#[derive(Default)]
struct Streams {
    capture: Option<LiveStream>,
    virtual_mic: Option<LiveStream>,
    monitor: Option<LiveStream>,
    quantum: u32,
}

struct Ctx {
    core: pw::core::CoreRc,
    engine: Rc<RefCell<EngineCore>>,
    clock: Rc<Cell<Clock>>,
    cells: Rc<StreamFlagsCells>,
    graph: Rc<RefCell<Graph>>,
    graph_dirty: Rc<Cell<bool>>,
    streams: RefCell<Streams>,
    cfg: RefCell<EngineConfig>,
    events: Sender<EngineEvent>,
    last_status: RefCell<Option<EngineStatus>>,
    input_problem: Cell<Option<InputProblem>>,
    pw_version: RefCell<Option<String>>,
}

/// Runs the engine until shutdown (`Ok`) or until PipeWire goes away (`Err`).
pub fn run(
    config: EngineConfig,
    sounds: Vec<(i64, SoundHandle)>,
    commands: pw::channel::Receiver<EngineCommand>,
    events: Sender<EngineEvent>,
    engine: EngineCore,
) -> Result<(), String> {
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|e| format!("main loop: {e}"))?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(|e| format!("context: {e}"))?;
    let core = context
        .connect_rc(Some(pw::properties::properties! {
            "application.name" => "VOXFORGE",
            "application.id" => "dev.voxforge.VoxForge",
        }))
        .map_err(|e| format!("No se pudo conectar con PipeWire: {e}"))?;

    let engine = Rc::new(RefCell::new(engine));
    {
        let mut e = engine.borrow_mut();
        for (id, data) in sounds {
            e.load_sound(id, data);
        }
    }

    let disconnected = Rc::new(Cell::new(false));
    let ctx = Rc::new(Ctx {
        core: core.clone(),
        engine,
        clock: Rc::new(Cell::new(Clock::Capture)),
        cells: Rc::new(StreamFlagsCells {
            capture: Cell::new(StreamStatus::Off),
            virtual_mic: Cell::new(StreamStatus::Off),
            monitor: Cell::new(StreamStatus::Off),
            last_error: RefCell::new(None),
        }),
        graph: Rc::new(RefCell::new(Graph::default())),
        graph_dirty: Rc::new(Cell::new(true)),
        streams: RefCell::new(Streams { quantum: config.buffer_frames, ..Default::default() }),
        cfg: RefCell::new(config.clone()),
        events,
        last_status: RefCell::new(None),
        input_problem: Cell::new(None),
        pw_version: RefCell::new(None),
    });
    apply_dsp(&ctx, &config);

    // --- core errors: PipeWire restart / socket closed => leave the loop.
    let ml_weak = mainloop.downgrade();
    let disc = disconnected.clone();
    let ctx_info = ctx.clone();
    let _core_listener = core
        .add_listener_local()
        .info(move |info| {
            *ctx_info.pw_version.borrow_mut() = Some(info.version().to_string());
        })
        .error(move |id, _seq, res, message| {
            log::warn!("pipewire core error id={id} res={res}: {message}");
            if id == pw::core::PW_ID_CORE {
                disc.set(true);
                if let Some(ml) = ml_weak.upgrade() {
                    ml.quit();
                }
            }
        })
        .register();

    // --- registry: devices, links, default metadata.
    let registry = core.get_registry_rc().map_err(|e| format!("registry: {e}"))?;
    let registry_weak = registry.downgrade();
    let metadata_holder: Rc<RefCell<Vec<(Metadata, pw::metadata::MetadataListener)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let g_add = ctx.graph.clone();
    let dirty_add = ctx.graph_dirty.clone();
    let meta_holder = metadata_holder.clone();
    let g_meta = ctx.graph.clone();
    let dirty_meta = ctx.graph_dirty.clone();
    let g_rm = ctx.graph.clone();
    let dirty_rm = ctx.graph_dirty.clone();
    let _registry_listener = registry
        .add_listener_local()
        .global(move |obj| {
            let Some(props) = obj.props else { return };
            match obj.type_ {
                ObjectType::Node => {
                    let media_class = props.get("media.class").unwrap_or_default().to_string();
                    let name = props.get("node.name").unwrap_or_default().to_string();
                    let description = props
                        .get("node.description")
                        .or_else(|| props.get("node.nick"))
                        .unwrap_or(&name)
                        .to_string();
                    let app_name = props.get("application.name").map(str::to_string);
                    g_add.borrow_mut().nodes.insert(obj.id, NodeInfo { name, description, media_class, app_name });
                    dirty_add.set(true);
                }
                ObjectType::Link => {
                    let out = props.get("link.output.node").and_then(|v| v.parse().ok());
                    let inp = props.get("link.input.node").and_then(|v| v.parse().ok());
                    if let (Some(o), Some(i)) = (out, inp) {
                        g_add.borrow_mut().links.insert(obj.id, (o, i));
                        dirty_add.set(true);
                    }
                }
                ObjectType::Metadata if props.get("metadata.name") == Some("default") => {
                    let Some(reg) = registry_weak.upgrade() else { return };
                    let Ok(meta) = reg.bind::<Metadata, _>(obj) else { return };
                    let g = g_meta.clone();
                    let dirty = dirty_meta.clone();
                    let listener = meta
                        .add_listener_local()
                        .property(move |_subject, key, _type, value| {
                            let parse = |v: Option<&str>| -> Option<String> {
                                let v = v?;
                                let json: serde_json::Value = serde_json::from_str(v).ok()?;
                                json.get("name")?.as_str().map(str::to_string)
                            };
                            match key {
                                Some("default.audio.source") => {
                                    g.borrow_mut().default_source = parse(value);
                                    dirty.set(true);
                                }
                                Some("default.audio.sink") => {
                                    g.borrow_mut().default_sink = parse(value);
                                    dirty.set(true);
                                }
                                None => {
                                    let mut gr = g.borrow_mut();
                                    gr.default_sink = None;
                                    gr.default_source = None;
                                    dirty.set(true);
                                }
                                _ => {}
                            }
                            0
                        })
                        .register();
                    meta_holder.borrow_mut().push((meta, listener));
                }
                _ => {}
            }
        })
        .global_remove(move |id| {
            let mut g = g_rm.borrow_mut();
            if g.nodes.remove(&id).is_some() || g.links.remove(&id).is_some() {
                dirty_rm.set(true);
            }
        })
        .register();

    // --- commands from the application.
    let ml_cmd = mainloop.downgrade();
    let ctx_cmd = ctx.clone();
    let _receiver = commands.attach(mainloop.loop_(), move |cmd| {
        handle_command(&ctx_cmd, cmd, &ml_cmd);
    });

    // --- periodic reconciliation & status.
    let ctx_timer = ctx.clone();
    let timer = mainloop.loop_().add_timer(move |_| {
        reconcile(&ctx_timer);
        publish(&ctx_timer);
    });
    timer
        .update_timer(Some(Duration::from_millis(50)), Some(Duration::from_millis(100)))
        .into_result()
        .map_err(|e| format!("timer: {e}"))?;

    mainloop.run();

    // Tear down streams explicitly before the core goes away.
    {
        let mut s = ctx.streams.borrow_mut();
        s.capture = None;
        s.virtual_mic = None;
        s.monitor = None;
    }
    if disconnected.get() {
        Err("Conexión con PipeWire perdida".into())
    } else {
        Ok(())
    }
}

fn apply_dsp(ctx: &Ctx, cfg: &EngineConfig) {
    let mut e = ctx.engine.borrow_mut();
    e.set_denoise(&cfg.denoise);
    e.set_gate(&cfg.gate);
    e.set_compressor(&cfg.compressor);
    e.set_mixer(&cfg.mixer);
    e.set_monitor(&cfg.monitor);
    e.set_quantum(cfg.buffer_frames as usize);
}

fn handle_command(ctx: &Rc<Ctx>, cmd: EngineCommand, ml: &pw::main_loop::MainLoopWeak) {
    match cmd {
        EngineCommand::SetConfig(cfg) => {
            apply_dsp(ctx, &cfg);
            *ctx.cfg.borrow_mut() = *cfg;
            reconcile(ctx);
            publish(ctx);
        }
        EngineCommand::LoadSound(id, data) => ctx.engine.borrow_mut().load_sound(id, data),
        EngineCommand::UnloadSound(id) => ctx.engine.borrow_mut().unload_sound(id),
        EngineCommand::Play { id, gain, looped } => ctx.engine.borrow_mut().play(id, gain, looped),
        EngineCommand::Stop(id) => ctx.engine.borrow_mut().stop(id),
        EngineCommand::StopAll => ctx.engine.borrow_mut().stop_all(),
        EngineCommand::TogglePause(id) => ctx.engine.borrow_mut().toggle_pause(id),
        EngineCommand::SetVoiceGain(id, g) => ctx.engine.borrow_mut().set_voice_gain(id, g),
        EngineCommand::SetVoiceLoop(id, l) => ctx.engine.borrow_mut().set_voice_loop(id, l),
        EngineCommand::Shutdown => {
            if let Some(ml) = ml.upgrade() {
                ml.quit();
            }
        }
    }
}

/// Brings the live streams in line with the configuration and the graph.
fn reconcile(ctx: &Rc<Ctx>) {
    let cfg = ctx.cfg.borrow().clone();
    let mut streams = ctx.streams.borrow_mut();

    // Buffer size change => rebuild everything with the new latency.
    if streams.quantum != cfg.buffer_frames {
        streams.capture = None;
        streams.virtual_mic = None;
        streams.monitor = None;
        streams.quantum = cfg.buffer_frames;
        ctx.cells.capture.set(StreamStatus::Off);
        ctx.cells.virtual_mic.set(StreamStatus::Off);
        ctx.cells.monitor.set(StreamStatus::Off);
    }
    let quantum = streams.quantum;

    // --- capture
    let wanted_input = ctx.graph.borrow().resolve_input(cfg.input_device.as_deref());
    match wanted_input {
        Ok(target) => {
            ctx.input_problem.set(None);
            let needs_new = streams.capture.as_ref().map(|s| s.key != target).unwrap_or(true)
                || ctx.cells.capture.get() == StreamStatus::Error;
            if needs_new {
                streams.capture = None;
                match create_capture(ctx, &target, quantum) {
                    Ok(s) => streams.capture = Some(s),
                    Err(e) => set_error(ctx, &ctx.cells.capture, format!("Captura: {e}")),
                }
            }
        }
        Err(problem) => {
            ctx.input_problem.set(Some(problem));
            if streams.capture.is_some() {
                streams.capture = None;
            }
            ctx.cells.capture.set(StreamStatus::Off);
        }
    }

    // --- virtual microphone
    if cfg.virtual_mic_enabled {
        let broken = ctx.cells.virtual_mic.get() == StreamStatus::Error;
        if streams.virtual_mic.is_none() || broken {
            streams.virtual_mic = None;
            match create_virtual_mic(ctx, quantum) {
                Ok(s) => streams.virtual_mic = Some(s),
                Err(e) => set_error(ctx, &ctx.cells.virtual_mic, format!("Micrófono virtual: {e}")),
            }
        }
    } else if streams.virtual_mic.is_some() {
        streams.virtual_mic = None;
        ctx.cells.virtual_mic.set(StreamStatus::Off);
    }

    // --- monitor
    if cfg.monitor.enabled {
        let key = {
            let g = ctx.graph.borrow();
            match cfg.monitor.device.as_deref() {
                Some(name) if g.find_by_name(name).map(|(_, n)| Graph::is_sink(n)).unwrap_or(false) => {
                    name.to_string()
                }
                _ => "default".to_string(),
            }
        };
        let needs_new = streams.monitor.as_ref().map(|s| s.key != key).unwrap_or(true)
            || ctx.cells.monitor.get() == StreamStatus::Error;
        if needs_new {
            streams.monitor = None;
            match create_monitor(ctx, &key, quantum) {
                Ok(s) => streams.monitor = Some(s),
                Err(e) => set_error(ctx, &ctx.cells.monitor, format!("Monitorización: {e}")),
            }
        }
    } else if streams.monitor.is_some() {
        streams.monitor = None;
        ctx.cells.monitor.set(StreamStatus::Off);
    }

    if streams.capture.is_none() {
        ctx.cells.capture.set(StreamStatus::Off);
    }

    // Clock selection: the virtual mic drives rendering when present
    // (scheduled even without consumers thanks to node.always-process), then
    // the monitor, then the capture stream itself.
    let clock = if streams.virtual_mic.is_some() {
        Clock::Virtual
    } else if streams.monitor.is_some() {
        Clock::Monitor
    } else {
        Clock::Capture
    };
    ctx.clock.set(clock);
    let mut e = ctx.engine.borrow_mut();
    e.set_monitor_active(streams.monitor.is_some());
    e.set_capture_active(streams.capture.is_some());
}

fn set_error(ctx: &Ctx, cell: &Cell<StreamStatus>, msg: String) {
    log::error!("{msg}");
    cell.set(StreamStatus::Error);
    *ctx.cells.last_error.borrow_mut() = Some(msg);
}

/// Sends device list and status to the application when they changed.
fn publish(ctx: &Rc<Ctx>) {
    if ctx.graph_dirty.replace(false) {
        let devices = ctx.graph.borrow().devices();
        let _ = ctx.events.try_send(EngineEvent::Devices(devices));
    }

    let streams = ctx.streams.borrow();
    let graph = ctx.graph.borrow();
    let virtual_id = streams.virtual_mic.as_ref().map(|s| s.stream.node_id()).filter(|id| *id != u32::MAX);
    let consumers: Vec<String> = virtual_id
        .map(|id| {
            graph
                .consumers_of(id)
                .into_iter()
                .filter_map(|n| graph.nodes.get(&n))
                .map(|n| n.app_name.clone().unwrap_or_else(|| n.description.clone()))
                .collect()
        })
        .unwrap_or_default();

    let cells = &ctx.cells;
    let status = EngineStatus {
        state: EngineState::Running,
        pipewire_version: ctx.pw_version.borrow().clone(),
        capture: cells.capture.get(),
        virtual_mic: cells.virtual_mic.get(),
        monitor: cells.monitor.get(),
        active_input: streams.capture.as_ref().map(|s| s.key.clone()),
        input_missing: ctx.input_problem.get().is_some(),
        virtual_mic_node_id: virtual_id,
        virtual_mic_consumers: consumers.len() as u32,
        sample_rate: RATE,
        buffer_frames: streams.quantum,
        last_error: cells.last_error.borrow().clone(),
    };
    drop(streams);
    drop(graph);
    let changed = ctx.last_status.borrow().as_ref() != Some(&status);
    if changed {
        *ctx.last_status.borrow_mut() = Some(status.clone());
        let _ = ctx.events.try_send(EngineEvent::Status(status, consumers));
    }
}

// ------------------------------------------------------------------ streams

fn format_pod(channels: u32) -> Vec<u8> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(RATE);
    info.set_channels(channels);
    let mut position = [0; spa::param::audio::MAX_CHANNELS];
    if channels == 1 {
        position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    } else {
        position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
        position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    }
    info.set_position(position);
    pw::spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &pw::spa::pod::Value::Object(pw::spa::pod::Object {
            type_: spa::sys::SPA_TYPE_OBJECT_Format,
            id: spa::sys::SPA_PARAM_EnumFormat,
            properties: info.into(),
        }),
    )
    .expect("serialising a static audio format cannot fail")
    .0
    .into_inner()
}

fn map_state(state: &StreamState) -> StreamStatus {
    match state {
        StreamState::Error(_) => StreamStatus::Error,
        StreamState::Unconnected => StreamStatus::Connecting,
        StreamState::Connecting => StreamStatus::Connecting,
        StreamState::Paused => StreamStatus::Ready,
        StreamState::Streaming => StreamStatus::Running,
    }
}

fn state_listener(
    cells: Rc<StreamFlagsCells>,
    which: fn(&StreamFlagsCells) -> &Cell<StreamStatus>,
    label: &'static str,
) -> impl FnMut(&pw::stream::Stream, &mut (), StreamState, StreamState) + 'static {
    move |_, _, _old, new| {
        let status = map_state(&new);
        if let StreamState::Error(msg) = &new {
            *cells.last_error.borrow_mut() = Some(format!("{label}: {msg}"));
        }
        which(&cells).set(status);
    }
}

/// Reinterprets a mapped buffer as f32 samples. PipeWire buffers are
/// page-aligned, so the aligned middle part is the whole buffer in practice.
fn as_f32_mut(bytes: &mut [u8]) -> &mut [f32] {
    // SAFETY: f32 has no invalid bit patterns; align_to guarantees alignment.
    let (pre, mid, _) = unsafe { bytes.align_to_mut::<f32>() };
    if pre.is_empty() {
        mid
    } else {
        &mut []
    }
}

fn create_capture(ctx: &Rc<Ctx>, target: &str, quantum: u32) -> Result<LiveStream, pw::Error> {
    let props = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Communication",
        *pw::keys::NODE_NAME => CAPTURE_NODE,
        *pw::keys::NODE_DESCRIPTION => "VOXFORGE · captura de micrófono",
        *pw::keys::APP_NAME => "VOXFORGE",
        *pw::keys::TARGET_OBJECT => target,
        // Never fall back to another source (could be our own virtual mic).
        *pw::keys::NODE_DONT_RECONNECT => "true",
        *pw::keys::NODE_LATENCY => format!("{quantum}/{RATE}"),
        "audio.channels" => "1",
        "audio.position" => "MONO",
    };
    let stream = StreamRc::new(ctx.core.clone(), "voxforge-capture", props)?;
    let engine = ctx.engine.clone();
    let clock = ctx.clock.clone();
    let listener = stream
        .add_local_listener_with_user_data(())
        .state_changed(state_listener(ctx.cells.clone(), |c| &c.capture, "Captura"))
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            let datas = buffer.datas_mut();
            let Some(data) = datas.first_mut() else { return };
            let offset = data.chunk().offset() as usize;
            let size = data.chunk().size() as usize;
            let Some(bytes) = data.data() else { return };
            let end = (offset + size).min(bytes.len());
            if offset >= end {
                return;
            }
            let samples = as_f32_mut(&mut bytes[offset..end]);
            let Ok(mut eng) = engine.try_borrow_mut() else { return };
            eng.process_capture(samples);
            if clock.get() == Clock::Capture {
                // Nothing else drives the graph: advance soundboard & meters.
                let _ = eng.render(samples.len());
            }
        })
        .register()?;
    let pod_bytes = format_pod(1);
    let mut params = [Pod::from_bytes(&pod_bytes).expect("valid pod")];
    stream.connect(
        spa::utils::Direction::Input,
        None,
        StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    ctx.cells.capture.set(StreamStatus::Connecting);
    log::info!("capture stream created for {target}");
    Ok(LiveStream { stream, _listener: listener, key: target.to_string() })
}

fn create_virtual_mic(ctx: &Rc<Ctx>, quantum: u32) -> Result<LiveStream, pw::Error> {
    let props = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        // "Audio/Source/Virtual" is NOT given ports by WirePlumber 0.5.x
        // (verified on PipeWire 1.6.11 / WP 0.5.19), so we publish a regular
        // source flagged as virtual.
        *pw::keys::MEDIA_CLASS => "Audio/Source",
        *pw::keys::NODE_VIRTUAL => "true",
        *pw::keys::MEDIA_ROLE => "Communication",
        *pw::keys::NODE_NAME => VIRTUAL_MIC_NODE,
        *pw::keys::NODE_DESCRIPTION => VIRTUAL_MIC_DESCRIPTION,
        *pw::keys::NODE_NICK => "VOXFORGE",
        *pw::keys::APP_NAME => "VOXFORGE",
        *pw::keys::NODE_LATENCY => format!("{quantum}/{RATE}"),
        // Keep being scheduled with no consumer so the soundboard, meters and
        // monitoring keep running when no application uses the mic.
        *pw::keys::NODE_ALWAYS_PROCESS => "true",
        "node.want-driver" => "true",
        "device.icon-name" => "audio-input-microphone",
        "audio.channels" => "2",
        "audio.position" => "FL,FR",
    };
    let stream = StreamRc::new(ctx.core.clone(), "voxforge-virtual-mic", props)?;
    let engine = ctx.engine.clone();
    let clock = ctx.clock.clone();
    let listener = stream
        .add_local_listener_with_user_data(())
        .state_changed(state_listener(ctx.cells.clone(), |c| &c.virtual_mic, "Micrófono virtual"))
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            let requested = buffer.requested() as usize;
            let datas = buffer.datas_mut();
            let Some(data) = datas.first_mut() else { return };
            let stride = 2 * std::mem::size_of::<f32>();
            let written = {
                let Some(bytes) = data.data() else { return };
                let out = as_f32_mut(bytes);
                let capacity = (out.len() / 2).min(MAX_FRAMES);
                let frames = if requested > 0 { requested.min(capacity) } else { capacity.min(1024) };
                match engine.try_borrow_mut() {
                    Ok(mut eng) => {
                        if clock.get() == Clock::Virtual {
                            let (mix, _) = eng.render(frames);
                            out[..frames * 2].copy_from_slice(mix);
                            eng.queue_monitor(frames);
                        } else {
                            out[..frames * 2].fill(0.0);
                        }
                    }
                    Err(_) => out[..frames * 2].fill(0.0),
                }
                frames
            };
            let chunk = data.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = stride as i32;
            *chunk.size_mut() = (written * stride) as u32;
        })
        .register()?;
    let pod_bytes = format_pod(2);
    let mut params = [Pod::from_bytes(&pod_bytes).expect("valid pod")];
    stream.connect(
        spa::utils::Direction::Output,
        None,
        StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    ctx.cells.virtual_mic.set(StreamStatus::Connecting);
    log::info!("virtual microphone published as {VIRTUAL_MIC_NODE}");
    Ok(LiveStream { stream, _listener: listener, key: VIRTUAL_MIC_NODE.into() })
}

fn create_monitor(ctx: &Rc<Ctx>, key: &str, quantum: u32) -> Result<LiveStream, pw::Error> {
    let mut props = pw::properties::properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Playback",
        *pw::keys::MEDIA_ROLE => "Game",
        *pw::keys::NODE_NAME => MONITOR_NODE,
        *pw::keys::NODE_DESCRIPTION => "VOXFORGE · monitorización",
        *pw::keys::APP_NAME => "VOXFORGE",
        *pw::keys::NODE_LATENCY => format!("{quantum}/{RATE}"),
        "audio.channels" => "2",
        "audio.position" => "FL,FR",
    };
    if key != "default" {
        props.insert(*pw::keys::TARGET_OBJECT, key);
    }
    let stream = StreamRc::new(ctx.core.clone(), "voxforge-monitor", props)?;
    let engine = ctx.engine.clone();
    let clock = ctx.clock.clone();
    let listener = stream
        .add_local_listener_with_user_data(())
        .state_changed(state_listener(ctx.cells.clone(), |c| &c.monitor, "Monitorización"))
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            let requested = buffer.requested() as usize;
            let datas = buffer.datas_mut();
            let Some(data) = datas.first_mut() else { return };
            let stride = 2 * std::mem::size_of::<f32>();
            let written = {
                let Some(bytes) = data.data() else { return };
                let out = as_f32_mut(bytes);
                let capacity = (out.len() / 2).min(MAX_FRAMES);
                let frames = if requested > 0 { requested.min(capacity) } else { capacity.min(1024) };
                match engine.try_borrow_mut() {
                    Ok(mut eng) => {
                        if clock.get() == Clock::Monitor {
                            let (_, mon) = eng.render(frames);
                            out[..frames * 2].copy_from_slice(mon);
                        } else {
                            eng.pull_monitor(&mut out[..frames * 2]);
                        }
                    }
                    Err(_) => out[..frames * 2].fill(0.0),
                }
                frames
            };
            let chunk = data.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = stride as i32;
            *chunk.size_mut() = (written * stride) as u32;
        })
        .register()?;
    let pod_bytes = format_pod(2);
    let mut params = [Pod::from_bytes(&pod_bytes).expect("valid pod")];
    stream.connect(
        spa::utils::Direction::Output,
        None,
        StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    ctx.cells.monitor.set(StreamStatus::Connecting);
    log::info!("monitor stream created ({key})");
    Ok(LiveStream { stream, _listener: listener, key: key.to_string() })
}

#[allow(dead_code)]
fn _assert_send(_: Arc<()>) {}
