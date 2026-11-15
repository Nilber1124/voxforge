//! Data types shared between the audio engine, persistence and the UI.
//! All of them are serialised in camelCase for the TypeScript side.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::dsp::compressor::CompressorSettings;
use crate::dsp::gate::GateSettings;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DenoiseParams {
    pub enabled: bool,
    /// 0..1
    pub intensity: f32,
}

impl Default for DenoiseParams {
    fn default() -> Self {
        Self { enabled: true, intensity: 0.85 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GateParams {
    pub enabled: bool,
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub hold_ms: f32,
    pub release_ms: f32,
}

impl Default for GateParams {
    fn default() -> Self {
        Self { enabled: true, threshold_db: -48.0, attack_ms: 2.0, hold_ms: 180.0, release_ms: 150.0 }
    }
}

impl From<&GateParams> for GateSettings {
    fn from(p: &GateParams) -> Self {
        GateSettings {
            enabled: p.enabled,
            threshold_db: p.threshold_db,
            attack_ms: p.attack_ms,
            hold_ms: p.hold_ms,
            release_ms: p.release_ms,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CompressorParams {
    pub enabled: bool,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
}

impl Default for CompressorParams {
    fn default() -> Self {
        Self { enabled: true, threshold_db: -20.0, ratio: 3.0, attack_ms: 5.0, release_ms: 120.0, makeup_db: 4.0 }
    }
}

impl From<&CompressorParams> for CompressorSettings {
    fn from(p: &CompressorParams) -> Self {
        CompressorSettings {
            enabled: p.enabled,
            threshold_db: p.threshold_db,
            ratio: p.ratio,
            attack_ms: p.attack_ms,
            release_ms: p.release_ms,
            makeup_db: p.makeup_db,
        }
    }
}

/// One mixer strip. `volume` is linear 0..=1.5 (UI shows percent).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ChannelParams {
    pub volume: f32,
    pub muted: bool,
}

impl Default for ChannelParams {
    fn default() -> Self {
        Self { volume: 1.0, muted: false }
    }
}

impl ChannelParams {
    pub fn effective_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            self.volume.clamp(0.0, 1.5)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MixerParams {
    pub mic: ChannelParams,
    pub soundboard: ChannelParams,
    pub monitor: ChannelParams,
    pub output: ChannelParams,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MonitorParams {
    pub enabled: bool,
    /// PipeWire `node.name` of the sink, `None` = system default output.
    pub device: Option<String>,
    /// Hear your own (processed) voice. Off by default: most people find it
    /// distracting and it is the main source of acoustic feedback on speakers.
    pub include_mic: bool,
    pub include_soundboard: bool,
}

impl Default for MonitorParams {
    fn default() -> Self {
        Self { enabled: true, device: None, include_mic: false, include_soundboard: true }
    }
}

/// Everything the engine needs to (re)build its graph.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct EngineConfig {
    /// PipeWire `node.name` of the physical microphone, `None` = system default.
    pub input_device: Option<String>,
    pub virtual_mic_enabled: bool,
    pub denoise: DenoiseParams,
    pub gate: GateParams,
    pub compressor: CompressorParams,
    pub mixer: MixerParams,
    pub monitor: MonitorParams,
    /// Requested quantum in frames (buffer size). Latency = quantum / 48000.
    pub buffer_frames: u32,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            input_device: None,
            virtual_mic_enabled: true,
            denoise: DenoiseParams::default(),
            gate: GateParams::default(),
            compressor: CompressorParams::default(),
            mixer: MixerParams::default(),
            monitor: MonitorParams::default(),
            buffer_frames: 512,
        }
    }
}

pub const ALLOWED_BUFFER_FRAMES: [u32; 5] = [128, 256, 512, 1024, 2048];

/// Decoded sound, interleaved stereo f32 at the engine rate.
#[derive(Debug)]
pub struct SoundData {
    pub samples: Vec<f32>,
}

impl SoundData {
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }
}

pub type SoundHandle = Arc<SoundData>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    Input,
    Output,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: u32,
    /// Stable identifier (`node.name`), used for persistence.
    pub name: String,
    pub description: String,
    pub kind: DeviceKind,
    pub is_default: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StreamStatus {
    /// Not requested by the configuration.
    Off,
    Connecting,
    /// Created and negotiated, waiting for data / consumers.
    Ready,
    /// Data is flowing.
    Running,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EngineState {
    Starting,
    Running,
    /// PipeWire unreachable, retrying.
    Reconnecting,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub state: EngineState,
    pub pipewire_version: Option<String>,
    pub capture: StreamStatus,
    pub virtual_mic: StreamStatus,
    pub monitor: StreamStatus,
    /// `node.name` actually used for capture (resolved default).
    pub active_input: Option<String>,
    pub input_missing: bool,
    pub virtual_mic_node_id: Option<u32>,
    /// Number of applications currently reading from the virtual microphone.
    pub virtual_mic_consumers: u32,
    pub sample_rate: u32,
    pub buffer_frames: u32,
    pub last_error: Option<String>,
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self {
            state: EngineState::Starting,
            pipewire_version: None,
            capture: StreamStatus::Off,
            virtual_mic: StreamStatus::Off,
            monitor: StreamStatus::Off,
            active_input: None,
            input_missing: false,
            virtual_mic_node_id: None,
            virtual_mic_consumers: 0,
            sample_rate: 48_000,
            buffer_frames: 512,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum VoiceState {
    Playing,
    Paused,
}
