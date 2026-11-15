import type { AudioDevice, EngineStatus, StreamStatus } from "./types";

export const SWATCHES = ["#8b5cf6", "#a78bfa", "#6366f1", "#60a5fa", "#22d3ee", "#2dd4bf", "#34d399", "#fbbf24", "#fb923c", "#f472b6", "#f87171", "#94a3b8"];

export const pct = (v: number) => `${Math.round(v * 100)} %`;
export const db = (v: number) => `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`;
export const ms = (v: number) => (v >= 1000 ? `${(v / 1000).toFixed(2)} s` : `${v < 10 ? v.toFixed(1) : Math.round(v)} ms`);
export const ratio = (v: number) => `${v.toFixed(1)} : 1`;

export function duration(msTotal: number) {
  const s = Math.round(msTotal / 1000);
  if (s < 60) return `${(msTotal / 1000).toFixed(1)} s`;
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export function bytes(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(1)} KB`;
  if (n < 1024 ** 3) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  return `${(n / 1024 ** 3).toFixed(2)} GB`;
}

export function deviceLabel(devices: AudioDevice[], name: string | null | undefined, fallback = "Predeterminado del sistema") {
  if (!name) return fallback;
  return devices.find((d) => d.name === name)?.description ?? name;
}

export function streamLabel(s: StreamStatus): string {
  return { off: "Apagado", connecting: "Conectando…", ready: "Listo", running: "Activo", error: "Error" }[s];
}

export type Health = "ok" | "warn" | "bad";

/** Single global health verdict shown on the dashboard. */
export function overallHealth(st: EngineStatus | undefined, virtualEnabled: boolean): { health: Health; title: string; detail: string } {
  if (!st || st.state === "starting") return { health: "warn", title: "Iniciando motor de audio…", detail: "Conectando con PipeWire." };
  if (st.state === "reconnecting")
    return { health: "bad", title: "PipeWire no responde", detail: "VOXFORGE reintentará automáticamente. Comprueba que el servicio pipewire está activo (systemctl --user status pipewire)." };
  if (st.state === "stopped") return { health: "bad", title: "Motor detenido", detail: "Reinicia VOXFORGE." };
  if (st.inputMissing)
    return { health: "warn", title: "Micrófono no disponible", detail: "El micrófono seleccionado está desconectado. Conéctalo o elige otro en la sección Micrófono." };
  if (st.capture === "error" || st.virtualMic === "error")
    return { health: "bad", title: "Error de audio", detail: st.lastError ?? "Revisa la configuración de dispositivos." };
  if (!virtualEnabled) return { health: "warn", title: "Micrófono virtual desactivado", detail: "Las demás aplicaciones no reciben tu audio. Actívalo para transmitir." };
  return { health: "ok", title: "Todo funcionando", detail: "Tu voz procesada y el soundboard se transmiten por el micrófono virtual." };
}
