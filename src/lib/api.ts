// Typed wrappers around the Tauri commands. The frontend never processes
// audio: every call here only sends intent to the Rust backend.

import { invoke } from "@tauri-apps/api/core";
import type {
  AppErrorPayload,
  AppSettings,
  Board,
  Bootstrap,
  Category,
  ChannelId,
  ChannelParams,
  CompressorParams,
  DenoiseParams,
  EngineConfig,
  GateParams,
  HotkeyBinding,
  HotkeyStatus,
  ImportResult,
  LibraryUsage,
  MonitorParams,
  Profile,
  Sound,
  SoundPatch,
} from "./types";

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as AppErrorPayload).message);
  return "Error desconocido";
}

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

export const api = {
  bootstrap: () => call<Bootstrap>("get_bootstrap"),

  // audio
  setInputDevice: (name: string | null) => call<EngineConfig>("set_input_device", { name }),
  setVirtualMic: (enabled: boolean) => call<EngineConfig>("set_virtual_mic", { enabled }),
  setDenoise: (params: DenoiseParams) => call<EngineConfig>("set_denoise", { params }),
  setGate: (params: GateParams) => call<EngineConfig>("set_gate", { params }),
  setCompressor: (params: CompressorParams) => call<EngineConfig>("set_compressor", { params }),
  setChannel: (channel: ChannelId, params: ChannelParams) => call<EngineConfig>("set_channel", { channel, params }),
  setMonitor: (params: MonitorParams) => call<EngineConfig>("set_monitor", { params }),
  setBufferSize: (frames: number) => call<EngineConfig>("set_buffer_size", { frames }),

  // soundboard
  importSounds: (paths: string[], boardId: number | null, categoryId: number | null) =>
    call<ImportResult>("import_sounds", { paths, boardId, categoryId }),
  updateSound: (id: number, patch: SoundPatch) => call<Sound>("update_sound", { id, patch }),
  deleteSound: (id: number) => call<void>("delete_sound", { id }),
  triggerSound: (id: number) => call<boolean>("trigger_sound", { id }),
  stopSound: (id: number) => call<void>("stop_sound", { id }),
  pauseSound: (id: number) => call<void>("pause_sound", { id }),
  stopAll: () => call<void>("stop_all_sounds"),
  createCategory: (name: string, color: string) => call<Category>("create_category", { name, color }),
  updateCategory: (id: number, name: string, color: string) => call<void>("update_category", { id, name, color }),
  deleteCategory: (id: number) => call<void>("delete_category", { id }),
  createBoard: (name: string, icon: string) => call<Board>("create_board", { name, icon }),
  updateBoard: (id: number, name: string, icon: string) => call<void>("update_board", { id, name, icon }),
  deleteBoard: (id: number) => call<Board[]>("delete_board", { id }),
  setBoardSounds: (boardId: number, soundIds: number[]) => call<Board[]>("set_board_sounds", { boardId, soundIds }),
  addSoundsToBoard: (boardId: number, soundIds: number[]) => call<Board[]>("add_sounds_to_board", { boardId, soundIds }),
  removeSoundFromBoard: (boardId: number, soundId: number) =>
    call<Board[]>("remove_sound_from_board", { boardId, soundId }),
  setActiveBoard: (boardId: number | null) => call<void>("set_active_board", { boardId }),

  // profiles & hotkeys
  listProfiles: () => call<Profile[]>("list_profiles"),
  activateProfile: (id: number) => call<Profile>("activate_profile", { id }),
  createProfile: (name: string, icon: string, copyFrom: number | null) =>
    call<Profile>("create_profile", { name, icon, copyFrom }),
  renameProfile: (id: number, name: string, icon: string) => call<void>("rename_profile", { id, name, icon }),
  deleteProfile: (id: number) => call<void>("delete_profile", { id }),
  setDefaultProfile: (id: number) => call<void>("set_default_profile", { id }),
  setHotkeys: (bindings: HotkeyBinding[]) => call<HotkeyBinding[]>("set_hotkeys", { bindings }),
  hotkeyStatus: () => call<HotkeyStatus>("get_hotkey_status"),
  validateAccelerator: (accelerator: string) => call<string>("validate_accelerator", { accelerator }),

  // settings
  saveSettings: (settings: AppSettings) => call<AppSettings>("save_settings", { settings }),
  moveLibrary: (dir: string) => call<AppSettings>("move_library", { dir }),
  cleanLibrary: () => call<number>("clean_library"),
  libraryUsage: () => call<LibraryUsage>("library_usage"),
  openFolder: (which: "library" | "data") => call<void>("open_folder", { which }),
  quit: () => call<void>("quit_app"),
};
