import clsx from "clsx";
import {
  AlertTriangle,
  CheckCircle2,
  Info,
  LayoutDashboard,
  Mic,
  Power,
  Settings,
  SlidersVertical,
  SquareStack,
  UserRound,
  X,
  XCircle,
} from "lucide-react";
import logo from "../assets/logo.svg";
import { api } from "../lib/api";
import { deviceLabel, streamLabel } from "../lib/format";
import { useApp, type Page } from "../lib/store";
import { ActivityLed } from "./meters";
import { Toggle } from "./ui";

const NAV: { id: Page; label: string; icon: typeof Mic }[] = [
  { id: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { id: "soundboard", label: "Soundboard", icon: SquareStack },
  { id: "mixer", label: "Audio Mixer", icon: SlidersVertical },
  { id: "microphone", label: "Microphone", icon: Mic },
  { id: "profiles", label: "Profiles", icon: UserRound },
  { id: "settings", label: "Settings", icon: Settings },
];

export function Sidebar() {
  const page = useApp((s) => s.page);
  const setPage = useApp((s) => s.setPage);
  const config = useApp((s) => s.config);
  const status = useApp((s) => s.status?.status);
  const consumers = useApp((s) => s.status?.consumers ?? []);
  const run = useApp((s) => s.run);
  const profiles = useApp((s) => s.profiles);
  const activeProfileId = useApp((s) => s.activeProfileId);
  const profile = profiles.find((p) => p.id === activeProfileId);

  const vmOn = !!config?.virtualMicEnabled;
  const vmLive = vmOn && (status?.virtualMic === "running" || status?.virtualMic === "ready");

  return (
    <aside className="flex w-[232px] shrink-0 flex-col border-r border-line bg-surface/60">
      <div className="flex items-center gap-3 px-5 pt-5 pb-6">
        <img src={logo} alt="" className="size-9" />
        <div>
          <div className="text-[15px] font-bold tracking-[0.18em]">VOXFORGE</div>
          <div className="text-[10px] tracking-wider text-faint uppercase">Audio control center</div>
        </div>
      </div>

      <nav className="flex flex-col gap-0.5 px-3" aria-label="Secciones">
        {NAV.map(({ id, label, icon: Icon }) => {
          const active = page === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => setPage(id)}
              aria-current={active ? "page" : undefined}
              className={clsx(
                "group relative flex h-10 items-center gap-3 rounded-lg px-3 text-[13px] font-medium transition-colors",
                active ? "bg-surface-3 text-fg" : "text-muted hover:bg-surface-2 hover:text-fg",
              )}
            >
              {active && <span className="absolute top-2 bottom-2 left-0 w-[3px] rounded-r-full bg-gradient-to-b from-violet to-cyan" />}
              <Icon size={17} className={active ? "text-violet-soft" : "text-faint group-hover:text-muted"} />
              {label}
            </button>
          );
        })}
      </nav>

      <div className="mt-auto space-y-3 p-3">
        {profile && (
          <button
            type="button"
            onClick={() => setPage("profiles")}
            className="flex w-full items-center justify-between rounded-lg border border-line px-3 py-2 text-left hover:bg-surface-2"
          >
            <span className="text-[11px] text-faint">Perfil</span>
            <span className="truncate pl-2 text-xs font-medium">{profile.name}</span>
          </button>
        )}
        <div
          className={clsx(
            "rounded-xl border p-3.5 transition-[border-color,box-shadow] duration-300",
            vmLive ? "border-violet/40 bg-violet/[0.06] shadow-glow" : "border-line bg-surface-2",
          )}
        >
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Power size={14} className={vmLive ? "text-violet-soft" : "text-faint"} />
              <span className="text-xs font-semibold">Micrófono virtual</span>
            </div>
            <Toggle
              label="Activar o desactivar el micrófono virtual"
              checked={vmOn}
              onChange={(v) => run(api.setVirtualMic(v).then((c) => useApp.getState().setConfig(c)))}
            />
          </div>
          <div className="mt-2.5 flex items-center gap-2 text-[11px] text-muted">
            <ActivityLed pick={(m) => Math.max(m.output[0], m.output[1])} threshold={0.003} />
            {vmOn ? streamLabel(status?.virtualMic ?? "connecting") : "Desactivado"}
            {vmOn && consumers.length > 0 && (
              <span className="ml-auto truncate text-cyan" title={consumers.join(", ")}>
                {consumers.length === 1 ? consumers[0] : `${consumers.length} apps`}
              </span>
            )}
          </div>
        </div>
      </div>
    </aside>
  );
}

export function StatusBar() {
  const status = useApp((s) => s.status?.status);
  const devices = useApp((s) => s.devices);
  const config = useApp((s) => s.config);
  const engineTone =
    status?.state === "running" ? "bg-ok" : status?.state === "reconnecting" || status?.state === "stopped" ? "bg-bad" : "bg-warn";
  const engineText =
    status?.state === "running" ? "Motor activo" : status?.state === "reconnecting" ? "Reconectando con PipeWire…" : status?.state === "stopped" ? "Motor detenido" : "Iniciando…";
  return (
    <footer className="flex h-8 shrink-0 items-center gap-5 border-t border-line bg-surface/70 px-4 text-[11px] text-muted">
      <span className="flex items-center gap-1.5">
        <span className={clsx("size-1.5 rounded-full", engineTone)} />
        {engineText}
      </span>
      <span className="flex items-center gap-1.5 truncate">
        <Mic size={12} className="text-faint" />
        {status?.inputMissing ? (
          <span className="text-warn">Micrófono desconectado</span>
        ) : (
          deviceLabel(devices, status?.activeInput ?? config?.inputDevice, "—")
        )}
        <ActivityLed pick={(m) => m.micRaw} threshold={0.01} className="ml-1" />
      </span>
      <span className="ml-auto font-mono tabular">
        {(status?.sampleRate ?? 48000) / 1000} kHz · {status?.bufferFrames ?? config?.bufferFrames ?? 512} smp ·{" "}
        {(((status?.bufferFrames ?? 512) / (status?.sampleRate ?? 48000)) * 1000).toFixed(1)} ms
      </span>
      {status?.pipewireVersion && <span className="text-faint">PipeWire {status.pipewireVersion}</span>}
    </footer>
  );
}

export function Toasts() {
  const toasts = useApp((s) => s.toasts);
  const dismiss = useApp((s) => s.dismissToast);
  return (
    <div className="pointer-events-none fixed right-5 bottom-12 z-[60] flex w-80 flex-col gap-2">
      {toasts.map((t) => {
        const Icon = t.kind === "error" ? XCircle : t.kind === "success" ? CheckCircle2 : t.kind === "warning" ? AlertTriangle : Info;
        return (
          <div
            key={t.id}
            role="status"
            className="vf-card pointer-events-auto flex gap-3 p-3.5 animate-fade-in"
          >
            <Icon
              size={17}
              className={clsx(
                "mt-0.5 shrink-0",
                t.kind === "error" ? "text-bad" : t.kind === "success" ? "text-ok" : t.kind === "warning" ? "text-warn" : "text-cyan",
              )}
            />
            <div className="min-w-0 flex-1">
              <div className="text-[13px] font-medium">{t.title}</div>
              {t.message && <div className="mt-0.5 text-xs leading-relaxed break-words text-muted">{t.message}</div>}
            </div>
            <button type="button" aria-label="Cerrar" onClick={() => dismiss(t.id)} className="self-start text-faint hover:text-fg">
              <X size={14} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
