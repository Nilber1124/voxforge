// Application state mirrored from the backend. The Rust side is the source
// of truth; this store is updated from command results and backend events.

import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { api, errorMessage } from "./api";
import { meterBus } from "./meters";
import type {
  AppInfo,
  AppSettings,
  AudioDevice,
  Board,
  Category,
  EngineConfig,
  HotkeyBinding,
  HotkeyStatus,
  LibraryUsage,
  MeterSnapshot,
  Profile,
  Sound,
  StatusPayload,
  VoiceState,
} from "./types";

export type Page = "dashboard" | "soundboard" | "mixer" | "microphone" | "profiles" | "settings";

export interface Toast {
  id: number;
  kind: "info" | "success" | "error" | "warning";
  title: string;
  message?: string;
}

interface AppStore {
  ready: boolean;
  fatal: string | null;
  page: Page;
  config: EngineConfig | null;
  status: StatusPayload | null;
  devices: AudioDevice[];
  sounds: Sound[];
  categories: Category[];
  boards: Board[];
  activeBoardId: number | null;
  profiles: Profile[];
  activeProfileId: number | null;
  hotkeys: HotkeyBinding[];
  hotkeyStatus: HotkeyStatus | null;
  settings: AppSettings | null;
  voices: Record<number, VoiceState>;
  soundErrors: Record<number, string>;
  loadingSounds: Set<number>;
  info: AppInfo | null;
  library: LibraryUsage | null;
  toasts: Toast[];

  setPage: (p: Page) => void;
  setConfig: (c: EngineConfig) => void;
  setSounds: (s: Sound[]) => void;
  upsertSound: (s: Sound) => void;
  setBoards: (b: Board[]) => void;
  setActiveBoard: (id: number | null) => void;
  setCategories: (c: Category[]) => void;
  setProfiles: (p: Profile[]) => void;
  setHotkeys: (h: HotkeyBinding[]) => void;
  setSettings: (s: AppSettings) => void;
  setLibrary: (l: LibraryUsage) => void;
  toast: (t: Omit<Toast, "id">) => void;
  dismissToast: (id: number) => void;
  /** Runs an API call and reports failures as a toast. */
  run: <T>(p: Promise<T>, errorTitle?: string) => Promise<T | undefined>;
}

let toastSeq = 1;

export const useApp = create<AppStore>((set, get) => ({
  ready: false,
  fatal: null,
  page: "dashboard",
  config: null,
  status: null,
  devices: [],
  sounds: [],
  categories: [],
  boards: [],
  activeBoardId: null,
  profiles: [],
  activeProfileId: null,
  hotkeys: [],
  hotkeyStatus: null,
  settings: null,
  voices: {},
  soundErrors: {},
  loadingSounds: new Set(),
  info: null,
  library: null,
  toasts: [],

  setPage: (page) => set({ page }),
  setConfig: (config) => set({ config }),
  setSounds: (sounds) => set({ sounds }),
  upsertSound: (s) =>
    set((st) => {
      const idx = st.sounds.findIndex((x) => x.id === s.id);
      if (idx < 0) return { sounds: [...st.sounds, s] };
      const sounds = st.sounds.slice();
      sounds[idx] = s;
      return { sounds };
    }),
  setBoards: (boards) => set({ boards }),
  setActiveBoard: (activeBoardId) => {
    set({ activeBoardId });
    void api.setActiveBoard(activeBoardId).catch(() => undefined);
  },
  setCategories: (categories) => set({ categories }),
  setProfiles: (profiles) => set({ profiles }),
  setHotkeys: (hotkeys) => set({ hotkeys }),
  setSettings: (settings) => set({ settings }),
  setLibrary: (library) => set({ library }),
  toast: (t) => {
    const id = toastSeq++;
    set((st) => ({ toasts: [...st.toasts.slice(-3), { ...t, id }] }));
    window.setTimeout(() => get().dismissToast(id), t.kind === "error" ? 7000 : 3500);
  },
  dismissToast: (id) => set((st) => ({ toasts: st.toasts.filter((t) => t.id !== id) })),
  run: async (p, errorTitle = "No se pudo completar la acción") => {
    try {
      return await p;
    } catch (e) {
      get().toast({ kind: "error", title: errorTitle, message: errorMessage(e) });
      return undefined;
    }
  },
}));

function toNumKeys<T>(rec: Record<string, T>): Record<number, T> {
  const out: Record<number, T> = {};
  for (const [k, v] of Object.entries(rec)) out[Number(k)] = v;
  return out;
}

/** Loads the initial state and subscribes to backend events. */
export async function initApp(): Promise<() => void> {
  const unlisten: (() => void)[] = [];
  try {
    await subscribeAll(unlisten);
  } catch (e) {
    useApp.setState({ fatal: `No se pudieron registrar los eventos: ${errorMessage(e)}` });
    return () => unlisten.forEach((u) => u());
  }
  try {
    const b = await api.bootstrap();
    applyBootstrap(b);
  } catch (e) {
    useApp.setState({ fatal: errorMessage(e) });
  }
  return () => unlisten.forEach((u) => u());
}

async function subscribeAll(unlisten: (() => void)[]) {
  const on = async <T>(name: string, cb: (payload: T) => void) => {
    unlisten.push(await listen<T>(name, (e) => cb(e.payload)));
  };

  await on<MeterSnapshot>("vf://meters", (m) => meterBus.push(m));
  await on<StatusPayload>("vf://status", (status) => useApp.setState({ status }));
  await on<AudioDevice[]>("vf://devices", (devices) => useApp.setState({ devices }));
  await on<EngineConfig>("vf://config", (config) => useApp.setState({ config }));
  await on<HotkeyStatus>("vf://hotkeys", (hotkeyStatus) => useApp.setState({ hotkeyStatus }));
  await on<{ soundId: number; state: VoiceState | null }>("vf://voice", ({ soundId, state }) =>
    useApp.setState((st) => {
      const voices = { ...st.voices };
      if (state) voices[soundId] = state;
      else delete voices[soundId];
      return { voices };
    }),
  );
  await on<{ soundId: number; error: string | null }>("vf://sound-load", ({ soundId, error }) =>
    useApp.setState((st) => {
      const loadingSounds = new Set(st.loadingSounds);
      loadingSounds.delete(soundId);
      const soundErrors = { ...st.soundErrors };
      if (error) soundErrors[soundId] = error;
      else delete soundErrors[soundId];
      return { loadingSounds, soundErrors };
    }),
  );
  await on<Profile>("vf://profile", (p) =>
    useApp.setState((st) => ({
      activeProfileId: p.id,
      config: p.data.engine,
      hotkeys: p.data.hotkeys,
      activeBoardId: p.data.boardId ?? st.boards[0]?.id ?? null,
      profiles: st.profiles.map((x) => (x.id === p.id ? p : x)),
    })),
  );
  await on<string>("vf://error", (message) =>
    useApp.getState().toast({ kind: "error", title: "Audio", message }),
  );

}

function applyBootstrap(b: import("./types").Bootstrap) {
  {
    useApp.setState({
      ready: true,
      config: b.config,
      status: b.status,
      devices: b.devices,
      sounds: b.sounds,
      categories: b.categories,
      boards: b.boards,
      activeBoardId: b.boardId ?? b.boards[0]?.id ?? null,
      profiles: b.profiles,
      activeProfileId: b.activeProfileId,
      hotkeys: b.hotkeys,
      hotkeyStatus: b.hotkeyStatus,
      settings: b.settings,
      voices: toNumKeys(b.voices),
      soundErrors: toNumKeys(b.soundErrors),
      loadingSounds: new Set(b.loadingSounds),
      info: b.info,
      library: b.library,
      page: (["dashboard", "soundboard", "mixer", "microphone", "profiles", "settings"] as const).find((p) => p === b.info.startPage) ?? "dashboard",
    });
  }
}
