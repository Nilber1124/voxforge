// Visual picker for the output device where the user listens (monitoring).
// The virtual microphone is not affected by this choice.

import clsx from "clsx";
import { Check, Headphones, MonitorSpeaker, Speaker, Unplug } from "lucide-react";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import type { AudioDevice } from "../lib/types";
import { ActivityLed } from "./meters";
import { Toggle } from "./ui";

function deviceIcon(d: AudioDevice | null) {
  const n = `${d?.name ?? ""} ${d?.description ?? ""}`.toLowerCase();
  if (/usb|headset|headphone|auricular|bluez|bluetooth|k66/.test(n)) return Headphones;
  if (/hdmi|displayport/.test(n)) return MonitorSpeaker;
  return Speaker;
}

export function OutputDevicePicker({ compact = false }: { compact?: boolean }) {
  const config = useApp((s) => s.config)!;
  const devices = useApp((s) => s.devices);
  const status = useApp((s) => s.status?.status);
  const run = useApp((s) => s.run);
  const setConfig = useApp((s) => s.setConfig);
  const outputs = devices.filter((d) => d.kind === "output");
  const selected = config.monitor.device;
  const missing = selected !== null && !outputs.some((d) => d.name === selected);
  const systemDefault = outputs.find((d) => d.isDefault);

  const choose = (name: string | null) =>
    run(api.setMonitor({ ...config.monitor, device: name, enabled: true }).then(setConfig), "No se pudo cambiar la salida");

  const Option = ({
    name,
    title,
    subtitle,
    device,
  }: {
    name: string | null;
    title: string;
    subtitle: string;
    device: AudioDevice | null;
  }) => {
    const active = selected === name && config.monitor.enabled;
    const Icon = deviceIcon(device);
    return (
      <button
        type="button"
        role="radio"
        aria-checked={active}
        onClick={() => choose(name)}
        className={clsx(
          "flex w-full items-center gap-3 rounded-xl border px-3 text-left transition-[border-color,background,box-shadow] duration-150",
          compact ? "h-12" : "h-14",
          active ? "border-cyan/50 bg-cyan/[0.07] shadow-glow-cyan" : "border-line bg-surface-2 hover:border-white/15",
        )}
      >
        <span className={clsx("grid size-8 shrink-0 place-items-center rounded-lg", active ? "bg-cyan/15 text-cyan" : "bg-surface-3 text-muted")}>
          <Icon size={16} />
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[13px] font-medium">{title}</span>
          <span className="block truncate text-[11px] text-muted">{subtitle}</span>
        </span>
        {active && (
          <span className="flex items-center gap-2">
            <ActivityLed pick={(m) => Math.max(m.monitor[0], m.monitor[1])} threshold={0.003} />
            <Check size={15} className="text-cyan" />
          </span>
        )}
      </button>
    );
  };

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between rounded-xl border border-line px-3 py-2.5">
        <div>
          <div className="text-[13px] font-medium">Escuchar en este equipo</div>
          <div className="text-[11px] text-muted">
            {config.monitor.enabled
              ? status?.monitor === "error"
                ? "Error en la salida: elige otro dispositivo"
                : "Oyes el soundboard" + (config.monitor.includeMic ? " y tu voz" : "")
              : "Apagado: no oyes nada localmente"}
          </div>
        </div>
        <Toggle
          label="Activar salida de monitorización"
          accent="cyan"
          checked={config.monitor.enabled}
          onChange={(enabled) => run(api.setMonitor({ ...config.monitor, enabled }).then(setConfig))}
        />
      </div>

      <div role="radiogroup" aria-label="Dispositivo de salida" className="space-y-2">
        <Option
          name={null}
          title="Predeterminado del sistema"
          subtitle={systemDefault ? `Ahora: ${systemDefault.description} · sigue al sistema` : "Sigue la salida del sistema"}
          device={systemDefault ?? null}
        />
        {outputs.map((d) => (
          <Option key={d.name} name={d.name} title={d.description} subtitle={d.isDefault ? "Salida predeterminada del sistema" : "Dispositivo de salida"} device={d} />
        ))}
        {missing && (
          <div className="flex items-center gap-3 rounded-xl border border-warn/30 bg-warn/[0.05] px-3 py-2.5 text-xs text-warn">
            <Unplug size={15} className="shrink-0" />
            El dispositivo elegido está desconectado; mientras tanto suena por la salida predeterminada. Volverá a él
            automáticamente al reconectarlo.
          </div>
        )}
        {outputs.length === 0 && <p className="text-xs text-muted">PipeWire no informa de ningún dispositivo de salida.</p>}
      </div>
      {!compact && (
        <p className="pt-1 text-[11px] leading-relaxed text-faint">
          Esto solo cambia dónde escuchas tú. Lo que reciben Discord, OBS o los juegos sale siempre por «VOXFORGE Virtual
          Microphone».
        </p>
      )}
    </div>
  );
}
