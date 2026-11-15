import clsx from "clsx";
import {
  Activity,
  AlertTriangle,
  ArrowRight,
  AudioWaveform,
  CheckCircle2,
  Headphones,
  Mic,
  MicOff,
  Radio,
  SlidersVertical,
  SquareStack,
  Volume2,
  VolumeX,
  XCircle,
} from "lucide-react";
import { ActivityLed, DbReadout, LevelScope, VuMeter } from "../components/meters";
import { SoundIcon } from "../components/icons";
import { OutputDevicePicker } from "../components/OutputDevicePicker";
import { Badge, Button, Card, CardHeader, Select } from "../components/ui";
import { useInputClipping, useSoundTrigger } from "../hooks/useAudio";
import { api } from "../lib/api";
import { deviceLabel, overallHealth, streamLabel } from "../lib/format";
import { useApp } from "../lib/store";

export default function Dashboard() {
  const config = useApp((s) => s.config)!;
  const status = useApp((s) => s.status);
  const devices = useApp((s) => s.devices);
  const sounds = useApp((s) => s.sounds);
  const voices = useApp((s) => s.voices);
  const profiles = useApp((s) => s.profiles);
  const activeProfileId = useApp((s) => s.activeProfileId);
  const setPage = useApp((s) => s.setPage);
  const run = useApp((s) => s.run);
  const setConfig = useApp((s) => s.setConfig);
  const trigger = useSoundTrigger();
  const clipping = useInputClipping();

  const st = status?.status;
  const consumers = status?.consumers ?? [];
  const verdict = overallHealth(st, config.virtualMicEnabled);
  const quick = [...sounds].sort((a, b) => Number(b.favorite) - Number(a.favorite)).slice(0, 8);

  const HealthIcon = verdict.health === "ok" ? CheckCircle2 : verdict.health === "warn" ? AlertTriangle : XCircle;

  return (
    <div className="space-y-5">
      {/* Health hero */}
      <Card className="relative overflow-hidden">
        <div
          className={clsx(
            "pointer-events-none absolute inset-0 opacity-60",
            verdict.health === "ok" && "bg-[radial-gradient(circle_at_0%_0%,rgb(139_92_246/0.18),transparent_45%)]",
            verdict.health === "warn" && "bg-[radial-gradient(circle_at_0%_0%,rgb(251_191_36/0.12),transparent_45%)]",
            verdict.health === "bad" && "bg-[radial-gradient(circle_at_0%_0%,rgb(248_113_113/0.14),transparent_45%)]",
          )}
        />
        <div className="relative flex flex-wrap items-center gap-6 p-6">
          <div
            className={clsx(
              "grid size-14 place-items-center rounded-2xl",
              verdict.health === "ok" && "bg-ok/10 text-ok",
              verdict.health === "warn" && "bg-warn/10 text-warn",
              verdict.health === "bad" && "bg-bad/10 text-bad",
            )}
          >
            <HealthIcon size={28} />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-[11px] font-semibold tracking-[0.2em] text-faint uppercase">Estado de VOXFORGE</div>
            <h1 className="mt-1 text-xl font-semibold tracking-tight">{verdict.title}</h1>
            <p className="mt-1 max-w-2xl text-sm text-muted">{verdict.detail}</p>
          </div>
          <div className="flex flex-wrap gap-2">
            <Badge tone={st?.state === "running" ? "ok" : st?.state === "reconnecting" ? "bad" : "warn"}>
              Motor {st?.state === "running" ? "activo" : st?.state === "reconnecting" ? "reconectando" : "iniciando"}
            </Badge>
            <Badge tone={!config.virtualMicEnabled ? "neutral" : st?.virtualMic === "error" ? "bad" : "violet"} pulse={consumers.length > 0}>
              Mic. virtual: {config.virtualMicEnabled ? streamLabel(st?.virtualMic ?? "connecting") : "apagado"}
            </Badge>
            {consumers.length > 0 && <Badge tone="cyan">En uso por {consumers.join(", ")}</Badge>}
          </div>
        </div>
      </Card>

      {clipping && (
        <div className="flex items-start gap-3 rounded-xl border border-warn/30 bg-warn/[0.06] px-4 py-3 text-sm">
          <AlertTriangle size={18} className="mt-0.5 shrink-0 text-warn" />
          <div>
            <div className="font-medium text-warn">Tu micrófono está saturando</div>
            <div className="mt-0.5 text-xs text-muted">
              La señal llega a VOXFORGE al máximo (0 dBFS) y se distorsiona antes de procesarse. Baja la ganancia o el
              «boost» de entrada del micrófono en la configuración de sonido del sistema (p. ej. pavucontrol o alsamixer).
            </div>
          </div>
        </div>
      )}

      <div className="grid gap-5 xl:grid-cols-[1fr_340px]">
        {/* Real-time visualisation */}
        <Card>
          <CardHeader
            icon={<AudioWaveform size={16} />}
            title="Actividad en tiempo real"
            subtitle="Voz procesada y salida del micrófono virtual (últimos 8 s)"
            right={
              <div className="flex items-center gap-4 text-[11px] text-muted">
                <span className="flex items-center gap-1.5">
                  <span className="h-0.5 w-3 rounded bg-violet-soft" /> Voz
                </span>
                <span className="flex items-center gap-1.5">
                  <span className="h-0.5 w-3 rounded bg-cyan" /> Salida
                </span>
              </div>
            }
          />
          <div className="flex gap-4 px-5 pb-5">
            <div className="h-56 min-w-0 flex-1 overflow-hidden rounded-xl border border-line bg-black/20">
              <LevelScope />
            </div>
            <div className="flex flex-col items-center gap-2">
              <div className="flex h-48 gap-1">
                <VuMeter pick={(m) => m.output[0]} className="h-full" />
                <VuMeter pick={(m) => m.output[1]} className="h-full" />
              </div>
              <div className="text-center text-[10px] text-faint">
                <DbReadout pick={(m) => Math.max(m.output[0], m.output[1])} className="block text-xs text-fg" />
                dBFS
              </div>
            </div>
          </div>
        </Card>

        {/* Side status cards */}
        <div className="space-y-5">
          <Card>
            <CardHeader icon={<Mic size={16} />} title="Micrófono físico" right={<ActivityLed pick={(m) => m.micRaw} />} />
            <div className="space-y-3 px-5 pb-5">
              <div className="truncate text-sm font-medium">
                {st?.inputMissing ? (
                  <span className="text-warn">Desconectado: {deviceLabel(devices, config.inputDevice)}</span>
                ) : (
                  deviceLabel(devices, st?.activeInput ?? config.inputDevice)
                )}
              </div>
              <div className="space-y-2">
                <MeterRow label="Entrada" pick={(m) => m.micRaw} />
                <MeterRow label="Procesada" pick={(m) => m.micProcessed} />
              </div>
              <div className="flex flex-wrap gap-1.5 pt-1">
                <ProcChip on={config.denoise.enabled} label="Ruido" />
                <ProcChip on={config.gate.enabled} label="Gate" />
                <ProcChip on={config.compressor.enabled} label="Compresor" />
              </div>
            </div>
          </Card>

          <Card>
            <CardHeader icon={<Headphones size={16} />} title="Dispositivo de salida" subtitle="Dónde escuchas el soundboard" />
            <div className="px-5 pb-5">
              <OutputDevicePicker compact />
            </div>
          </Card>

          <Card>
            <CardHeader icon={<Activity size={16} />} title="Perfil activo" />
            <div className="px-5 pb-5">
              <Select
                label="Perfil activo"
                value={String(activeProfileId ?? "")}
                onChange={(v) => run(api.activateProfile(Number(v)))}
                options={profiles.map((p) => ({ value: String(p.id), label: p.name + (p.isDefault ? " (predeterminado)" : "") }))}
              />
            </div>
          </Card>
        </div>
      </div>

      <div className="grid gap-5 xl:grid-cols-[1fr_340px]">
        {/* Quick soundboard */}
        <Card>
          <CardHeader
            icon={<SquareStack size={16} />}
            title="Acceso rápido · Soundboard"
            subtitle="Favoritos primero"
            right={
              <Button size="sm" variant="ghost" onClick={() => setPage("soundboard")}>
                Abrir <ArrowRight size={14} />
              </Button>
            }
          />
          <div className="px-5 pb-5">
            {quick.length === 0 ? (
              <p className="py-6 text-center text-sm text-muted">
                Aún no tienes sonidos.{" "}
                <button className="text-violet-soft hover:underline" onClick={() => setPage("soundboard")}>
                  Importa tus primeros sonidos
                </button>
                .
              </p>
            ) : (
              <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
                {quick.map((s) => {
                  const v = voices[s.id];
                  return (
                    <button
                      key={s.id}
                      onClick={() => trigger(s)}
                      className={clsx(
                        "flex h-14 items-center gap-3 rounded-xl border px-3 text-left transition-[border-color,box-shadow,background] duration-150",
                        v === "playing" ? "border-violet/50 bg-violet/10 shadow-glow" : "border-line bg-surface-2 hover:border-white/15",
                      )}
                    >
                      <span className="grid size-8 shrink-0 place-items-center rounded-lg" style={{ background: `${s.color}22`, color: s.color }}>
                        <SoundIcon name={s.icon} size={16} />
                      </span>
                      <span className="truncate text-xs font-medium">{s.name}</span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </Card>

        {/* Quick mixer */}
        <Card>
          <CardHeader
            icon={<SlidersVertical size={16} />}
            title="Acceso rápido · Mixer"
            right={
              <Button size="sm" variant="ghost" onClick={() => setPage("mixer")}>
                Abrir <ArrowRight size={14} />
              </Button>
            }
          />
          <div className="space-y-2 px-5 pb-5">
            <QuickMute
              label="Micrófono"
              muted={config.mixer.mic.muted}
              icon={config.mixer.mic.muted ? <MicOff size={15} /> : <Mic size={15} />}
              onToggle={() => run(api.setChannel("mic", { ...config.mixer.mic, muted: !config.mixer.mic.muted }).then(setConfig))}
            />
            <QuickMute
              label="Soundboard"
              muted={config.mixer.soundboard.muted}
              icon={config.mixer.soundboard.muted ? <VolumeX size={15} /> : <Volume2 size={15} />}
              onToggle={() =>
                run(api.setChannel("soundboard", { ...config.mixer.soundboard, muted: !config.mixer.soundboard.muted }).then(setConfig))
              }
            />
            <QuickMute
              label="Monitorización"
              muted={!config.monitor.enabled}
              icon={<Radio size={15} />}
              onToggle={() => run(api.setMonitor({ ...config.monitor, enabled: !config.monitor.enabled }).then(setConfig))}
              mutedText="Apagada"
              onText="Activa"
            />
            <Button className="mt-2 w-full" variant="secondary" onClick={() => run(api.stopAll())}>
              Detener todos los sonidos
            </Button>
          </div>
        </Card>
      </div>
    </div>
  );
}

function MeterRow({ label, pick }: { label: string; pick: (m: import("../lib/types").MeterSnapshot) => number }) {
  return (
    <div className="flex items-center gap-3">
      <span className="w-16 text-[11px] text-muted">{label}</span>
      <VuMeter pick={pick} orientation="horizontal" className="flex-1" thickness={6} />
      <DbReadout pick={pick} className="w-10 text-right text-[11px] text-muted" />
    </div>
  );
}

function ProcChip({ on, label }: { on: boolean; label: string }) {
  return (
    <span
      className={clsx(
        "rounded-md border px-2 py-0.5 text-[11px]",
        on ? "border-violet/30 bg-violet/10 text-violet-soft" : "border-line text-faint line-through",
      )}
    >
      {label}
    </span>
  );
}

function QuickMute({
  label,
  muted,
  icon,
  onToggle,
  mutedText = "Silenciado",
  onText = "Activo",
}: {
  label: string;
  muted: boolean;
  icon: React.ReactNode;
  onToggle: () => void;
  mutedText?: string;
  onText?: string;
}) {
  return (
    <button
      type="button"
      onClick={onToggle}
      className="flex h-11 w-full items-center gap-3 rounded-lg border border-line bg-surface-2 px-3 text-left hover:border-white/15"
    >
      <span className={muted ? "text-bad" : "text-violet-soft"}>{icon}</span>
      <span className="flex-1 text-[13px]">{label}</span>
      <span className={clsx("text-[11px] font-medium", muted ? "text-bad" : "text-ok")}>{muted ? mutedText : onText}</span>
    </button>
  );
}
