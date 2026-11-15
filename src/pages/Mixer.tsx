import clsx from "clsx";
import { ArrowRight, Headphones, Mic, MicOff, Radio, Settings2, ShieldCheck, SquareStack, Volume2, VolumeX, AlertTriangle } from "lucide-react";
import type { ReactNode } from "react";
import { Fader } from "../components/controls";
import { OutputDevicePicker } from "../components/OutputDevicePicker";
import { ActivityLed, DbReadout, VuMeter } from "../components/meters";
import { Badge, Card, CardHeader, PageHeader, Toggle, useDebouncedCallback, useLiveValue } from "../components/ui";
import { api } from "../lib/api";
import { pct, streamLabel } from "../lib/format";
import { useApp } from "../lib/store";
import type { ChannelId, ChannelParams, MeterSnapshot } from "../lib/types";

export default function Mixer() {
  const config = useApp((s) => s.config)!;
  const status = useApp((s) => s.status?.status);
  const setPage = useApp((s) => s.setPage);
  const run = useApp((s) => s.run);
  const setConfig = useApp((s) => s.setConfig);

  return (
    <div>
      <PageHeader
        title="Audio Mixer"
        subtitle="Controla por separado tu voz, el soundboard, lo que escuchas tú (monitorización) y lo que reciben las demás aplicaciones (salida virtual)."
      />

      <div className="grid gap-5 xl:grid-cols-[auto_1fr]">
        <Card className="p-5">
          <div className="flex gap-3">
            <Strip
              id="mic"
              name="Micrófono"
              icon={<Mic size={16} />}
              mutedIcon={<MicOff size={16} />}
              params={config.mixer.mic}
              meters={[(m) => m.micChannel]}
              activity={(m) => m.micChannel}
              onSettings={() => setPage("microphone")}
              settingsLabel="Procesamiento del micrófono"
              note={status?.inputMissing ? "Desconectado" : undefined}
            />
            <Strip
              id="soundboard"
              name="Soundboard"
              icon={<SquareStack size={16} />}
              mutedIcon={<VolumeX size={16} />}
              params={config.mixer.soundboard}
              meters={[(m) => m.soundboard[0], (m) => m.soundboard[1]]}
              activity={(m) => Math.max(m.soundboard[0], m.soundboard[1])}
              onSettings={() => setPage("soundboard")}
              settingsLabel="Abrir soundboard"
            />
            <div className="mx-1 w-px self-stretch bg-line" />
            <Strip
              id="monitor"
              name="Monitorización"
              icon={<Headphones size={16} />}
              mutedIcon={<VolumeX size={16} />}
              params={config.mixer.monitor}
              meters={[(m) => m.monitor[0], (m) => m.monitor[1]]}
              activity={(m) => Math.max(m.monitor[0], m.monitor[1])}
              note={config.monitor.enabled ? undefined : "Apagada"}
              accent="cyan"
            />
            <Strip
              id="output"
              name="Salida virtual"
              icon={<Radio size={16} />}
              mutedIcon={<VolumeX size={16} />}
              params={config.mixer.output}
              meters={[(m) => m.output[0], (m) => m.output[1]]}
              activity={(m) => Math.max(m.output[0], m.output[1])}
              note={config.virtualMicEnabled ? undefined : "Mic. virtual apagado"}
              accent="cyan"
            />
          </div>
        </Card>

        <div className="space-y-5">
          <Card>
            <CardHeader
              icon={<Headphones size={16} />}
              title="Dispositivo de salida"
              subtitle="Dónde escuchas tú el soundboard (y tu voz si lo activas)"
            />
            <div className="space-y-4 px-5 pb-5">
              <OutputDevicePicker />
              <div className="text-xs font-medium text-muted">Qué quieres escuchar</div>
              <div className="grid grid-cols-2 gap-3">
                <SourceToggle
                  label="Soundboard"
                  description="Oír los sonidos"
                  checked={config.monitor.includeSoundboard}
                  onChange={(v) => run(api.setMonitor({ ...config.monitor, includeSoundboard: v }).then(setConfig))}
                />
                <SourceToggle
                  label="Mi voz"
                  description="Oírte procesado"
                  checked={config.monitor.includeMic}
                  onChange={(v) => run(api.setMonitor({ ...config.monitor, includeMic: v }).then(setConfig))}
                />
              </div>
              {config.monitor.includeMic && (
                <div className="flex gap-2.5 rounded-lg border border-warn/25 bg-warn/[0.05] p-3 text-xs leading-relaxed text-muted">
                  <AlertTriangle size={15} className="mt-0.5 shrink-0 text-warn" />
                  Usa auriculares al escuchar tu propia voz: con altavoces el micrófono vuelve a captarla y se produce
                  realimentación acústica.
                </div>
              )}
              <div className="flex items-center gap-2 text-xs text-muted">
                <Badge tone={status?.monitor === "running" ? "cyan" : status?.monitor === "error" ? "bad" : "neutral"}>
                  {config.monitor.enabled ? streamLabel(status?.monitor ?? "connecting") : "Apagada"}
                </Badge>
              </div>
            </div>
          </Card>

          <Card>
            <CardHeader icon={<ShieldCheck size={16} />} title="Ruta de señal" subtitle="Cómo se mezcla el audio dentro de VOXFORGE" />
            <div className="space-y-3 px-5 pb-5 text-xs">
              <Route items={["Micrófono", "Reducción de ruido", "Noise Gate", "Compresor", "Fader mic."]} />
              <Route items={["Soundboard", "Volumen por sonido", "Fader soundboard"]} />
              <div className="flex flex-wrap items-center gap-2 pt-1">
                <Node strong>Mezcla</Node>
                <ArrowRight size={13} className="text-faint" />
                <Node>Fader salida</Node>
                <ArrowRight size={13} className="text-faint" />
                <Node>Limitador</Node>
                <ArrowRight size={13} className="text-faint" />
                <Node accent>VOXFORGE Virtual Microphone</Node>
              </div>
              <p className="pt-1 leading-relaxed text-faint">
                La monitorización es una mezcla independiente que va a tus auriculares y nunca vuelve al micrófono
                virtual, así que no puede generar bucles dentro de VOXFORGE.
              </p>
            </div>
          </Card>
        </div>
      </div>
    </div>
  );
}

function Strip({
  id,
  name,
  icon,
  mutedIcon,
  params,
  meters,
  activity,
  onSettings,
  settingsLabel,
  note,
  accent = "violet",
}: {
  id: ChannelId;
  name: string;
  icon: ReactNode;
  mutedIcon: ReactNode;
  params: ChannelParams;
  meters: ((m: MeterSnapshot) => number)[];
  activity: (m: MeterSnapshot) => number;
  onSettings?: () => void;
  settingsLabel?: string;
  note?: string;
  accent?: "violet" | "cyan";
}) {
  const run = useApp((s) => s.run);
  const setConfig = useApp((s) => s.setConfig);
  const [volume, setVolume] = useLiveValue(params.volume);
  const send = useDebouncedCallback((v: number) => void run(api.setChannel(id, { ...params, volume: v }).then(setConfig)), 25);

  return (
    <div className="flex w-[118px] flex-col items-center rounded-xl border border-line bg-surface-2/60 px-2 pt-3 pb-3">
      <div className={clsx("mb-1 grid size-9 place-items-center rounded-lg", params.muted ? "bg-bad/10 text-bad" : accent === "violet" ? "bg-violet/12 text-violet-soft" : "bg-cyan/10 text-cyan")}>
        {params.muted ? mutedIcon : icon}
      </div>
      <div className="text-center text-[12px] font-semibold">{name}</div>
      <div className="mt-1 flex h-4 items-center gap-1.5 text-[10px] text-faint">
        <ActivityLed pick={activity} threshold={0.005} />
        {note ?? "señal"}
      </div>

      <div className="mt-3 flex items-stretch gap-2.5" style={{ height: 240 }}>
        <div className="flex gap-1 py-2">
          {meters.map((p, i) => (
            <VuMeter key={i} pick={p} className="h-full" thickness={6} />
          ))}
        </div>
        <Fader
          label={`Volumen ${name}`}
          value={volume}
          height={240}
          onChange={(v) => {
            setVolume(v);
            send(v);
          }}
        />
      </div>

      <div className="mt-2 font-mono text-[12px] tabular">{pct(volume)}</div>
      <DbReadout pick={activity} className="text-[10px] text-faint" />

      <div className="mt-3 flex w-full gap-1.5">
        <button
          type="button"
          aria-pressed={params.muted}
          onClick={() => run(api.setChannel(id, { volume, muted: !params.muted }).then(setConfig))}
          className={clsx(
            "h-8 flex-1 rounded-lg border text-[11px] font-bold tracking-wider transition-colors",
            params.muted ? "border-bad/50 bg-bad/20 text-bad" : "border-line-strong bg-surface-3 text-muted hover:text-fg",
          )}
        >
          MUTE
        </button>
        {onSettings && (
          <button
            type="button"
            title={settingsLabel}
            aria-label={settingsLabel}
            onClick={onSettings}
            className="grid h-8 w-8 place-items-center rounded-lg border border-line-strong bg-surface-3 text-muted hover:text-fg"
          >
            <Settings2 size={13} />
          </button>
        )}
      </div>
    </div>
  );
}

function SourceToggle({ label, description, checked, onChange }: { label: string; description: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className={clsx("flex items-center justify-between rounded-lg border px-3 py-2.5", checked ? "border-cyan/30 bg-cyan/[0.05]" : "border-line")}>
      <div>
        <div className="text-[13px] font-medium">{label}</div>
        <div className="text-[11px] text-muted">{description}</div>
      </div>
      <Toggle label={label} checked={checked} onChange={onChange} accent="cyan" />
    </div>
  );
}

function Route({ items }: { items: string[] }) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      {items.map((it, i) => (
        <span key={it} className="flex items-center gap-2">
          <Node strong={i === 0}>{it}</Node>
          {i < items.length - 1 && <ArrowRight size={13} className="text-faint" />}
        </span>
      ))}
      <ArrowRight size={13} className="text-faint" />
      <Volume2 size={13} className="text-faint" />
    </div>
  );
}

function Node({ children, strong, accent }: { children: ReactNode; strong?: boolean; accent?: boolean }) {
  return (
    <span
      className={clsx(
        "rounded-md border px-2 py-1",
        accent ? "border-violet/40 bg-violet/10 text-violet-soft" : strong ? "border-line-strong bg-surface-3 text-fg" : "border-line text-muted",
      )}
    >
      {children}
    </span>
  );
}
