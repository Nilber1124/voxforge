// Mirrors of the Rust types (serde camelCase). Keep in sync with
// src-tauri/src/audio/types.rs, persistence/models.rs and state.rs.

export interface DenoiseParams {
  enabled: boolean;
  intensity: number;
}

export interface GateParams {
  enabled: boolean;
  thresholdDb: number;
  attackMs: number;
  holdMs: number;
  releaseMs: number;
}

export interface CompressorParams {
  enabled: boolean;
  thresholdDb: number;
  ratio: number;
  attackMs: number;
  releaseMs: number;
  makeupDb: number;
}

export interface ChannelParams {
  volume: number;
  muted: boolean;
}

export type ChannelId = "mic" | "soundboard" | "monitor" | "output";

export interface MixerParams {
  mic: ChannelParams;
  soundboard: ChannelParams;
  monitor: ChannelParams;
  output: ChannelParams;
}

export interface MonitorParams {
  enabled: boolean;
  device: string | null;
  includeMic: boolean;
  includeSoundboard: boolean;
}

export interface EngineConfig {
  inputDevice: string | null;
  virtualMicEnabled: boolean;
  denoise: DenoiseParams;
  gate: GateParams;
  compressor: CompressorParams;
  mixer: MixerParams;
  monitor: MonitorParams;
  bufferFrames: number;
}

export type DeviceKind = "input" | "output";

export interface AudioDevice {
  id: number;
  name: string;
  description: string;
  kind: DeviceKind;
  isDefault: boolean;
}

export type StreamStatus = "off" | "connecting" | "ready" | "running" | "error";
export type EngineState = "starting" | "running" | "reconnecting" | "stopped";

export interface EngineStatus {
  state: EngineState;
  pipewireVersion: string | null;
  capture: StreamStatus;
  virtualMic: StreamStatus;
  monitor: StreamStatus;
  activeInput: string | null;
  inputMissing: boolean;
  virtualMicNodeId: number | null;
  virtualMicConsumers: number;
  sampleRate: number;
  bufferFrames: number;
  lastError: string | null;
}

export interface StatusPayload {
  status: EngineStatus;
  consumers: string[];
}

export type VoiceState = "playing" | "paused";

export interface MeterSnapshot {
  micRaw: number;
  micProcessed: number;
  micChannel: number;
  soundboard: [number, number];
  output: [number, number];
  monitor: [number, number];
  gateGain: number;
  gateEnvelopeDb: number;
  compReductionDb: number;
  voiceActivity: number;
  limiterHits: number;
  underruns: number;
  callbacks: number;
}

export interface Sound {
  id: number;
  name: string;
  fileName: string;
  originalName: string;
  durationMs: number;
  icon: string;
  color: string;
  volume: number;
  looped: boolean;
  favorite: boolean;
  categoryId: number | null;
  createdAt: number;
}

export interface SoundPatch {
  name?: string;
  icon?: string;
  color?: string;
  volume?: number;
  looped?: boolean;
  favorite?: boolean;
  categoryId?: number | null;
}

export interface Category {
  id: number;
  name: string;
  color: string;
  position: number;
}

export interface Board {
  id: number;
  name: string;
  icon: string;
  position: number;
  soundIds: number[];
}

export type HotkeyAction =
  | { type: "playSound"; soundId: number }
  | { type: "stopAll" }
  | { type: "toggleMicMute" }
  | { type: "toggleVirtualMic" }
  | { type: "switchProfile"; profileId: number };

export interface HotkeyBinding {
  id: string;
  accelerator: string;
  action: HotkeyAction;
}

export interface BoundShortcut {
  bindingId: string;
  trigger: string;
}

export interface HotkeyStatus {
  available: boolean;
  pending: boolean;
  backend: string;
  bound: BoundShortcut[];
  error: string | null;
}

export interface ProfileData {
  engine: EngineConfig;
  boardId: number | null;
  hotkeys: HotkeyBinding[];
}

export interface Profile {
  id: number;
  name: string;
  icon: string;
  isDefault: boolean;
  data: ProfileData;
  createdAt: number;
  updatedAt: number;
}

export interface AppSettings {
  libraryDir: string;
  minimizeToTray: boolean;
  closeToTray: boolean;
  startMinimized: boolean;
  autostart: boolean;
  notifications: boolean;
  theme: string;
  activeProfileId: number | null;
}

export interface AppInfo {
  version: string;
  dataDir: string;
  dbPath: string;
  virtualMicNode: string;
  virtualMicDescription: string;
  sessionType: string;
  desktop: string;
  startPage: string | null;
}

export interface LibraryUsage {
  bytes: number;
  files: number;
  sounds: number;
}

export interface Bootstrap {
  config: EngineConfig;
  status: StatusPayload;
  devices: AudioDevice[];
  sounds: Sound[];
  categories: Category[];
  boards: Board[];
  profiles: Profile[];
  activeProfileId: number;
  boardId: number | null;
  hotkeys: HotkeyBinding[];
  hotkeyStatus: HotkeyStatus;
  settings: AppSettings;
  voices: Record<string, VoiceState>;
  soundErrors: Record<string, string>;
  loadingSounds: number[];
  info: AppInfo;
  library: LibraryUsage;
}

export interface ImportResult {
  imported: Sound[];
  errors: { file: string; message: string }[];
  boards: Board[];
}

export interface AppErrorPayload {
  kind: "invalid" | "notFound" | "conflict" | "storage" | "internal";
  message: string;
}
