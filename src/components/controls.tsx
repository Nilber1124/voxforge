// Audio-specific controls: vertical fader, hotkey recorder, icon & color pickers.

import clsx from "clsx";
import { Keyboard } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { SOUND_ICONS, SoundIcon } from "./icons";
import { SWATCHES } from "../lib/format";

/** Vertical fader 0..max (linear gain). Double-click resets to unity. */
export function Fader({
  value,
  max = 1.5,
  onChange,
  label,
  disabled,
  height = 220,
}: {
  value: number;
  max?: number;
  onChange: (v: number) => void;
  label: string;
  disabled?: boolean;
  height?: number;
}) {
  const track = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);
  const pos = Math.min(1, Math.max(0, value / max));
  const unity = 1 / max;

  const fromEvent = (clientY: number) => {
    const r = track.current?.getBoundingClientRect();
    if (!r) return value;
    const p = 1 - (clientY - r.top) / r.height;
    let v = Math.min(1, Math.max(0, p)) * max;
    if (Math.abs(v - 1) < 0.03) v = 1; // gentle snap at 0 dB
    return Math.round(v * 100) / 100;
  };

  return (
    <div
      role="slider"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={Math.round(max * 100)}
      aria-valuenow={Math.round(value * 100)}
      aria-valuetext={`${Math.round(value * 100)} %`}
      tabIndex={disabled ? -1 : 0}
      onKeyDown={(e) => {
        if (disabled) return;
        const step = e.shiftKey ? 0.1 : 0.02;
        if (e.key === "ArrowUp" || e.key === "ArrowRight") onChange(Math.min(max, +(value + step).toFixed(2)));
        if (e.key === "ArrowDown" || e.key === "ArrowLeft") onChange(Math.max(0, +(value - step).toFixed(2)));
        if (e.key === "Home") onChange(0);
        if (e.key === "End") onChange(max);
      }}
      onDoubleClick={() => !disabled && onChange(1)}
      className={clsx("relative w-10 touch-none select-none", disabled ? "opacity-40" : "cursor-ns-resize")}
      style={{ height }}
      onPointerDown={(e) => {
        if (disabled) return;
        dragging.current = true;
        (e.target as HTMLElement).setPointerCapture(e.pointerId);
        onChange(fromEvent(e.clientY));
      }}
      onPointerMove={(e) => dragging.current && onChange(fromEvent(e.clientY))}
      onPointerUp={() => (dragging.current = false)}
    >
      <div ref={track} className="absolute inset-y-2 left-1/2 w-1.5 -translate-x-1/2 rounded-full bg-white/[0.06]">
        <div
          className="absolute inset-x-0 bottom-0 rounded-full bg-gradient-to-t from-violet to-cyan"
          style={{ height: `${pos * 100}%` }}
        />
        {/* 0 dB mark */}
        <div className="absolute -left-2 -right-2 h-px bg-white/25" style={{ bottom: `${unity * 100}%` }} />
      </div>
      <div
        className="pointer-events-none absolute left-1/2 h-4 w-8 -translate-x-1/2 rounded-md border border-white/20 bg-gradient-to-b from-[#3a3a48] to-[#24242e] shadow-[0_4px_10px_rgb(0_0_0/0.5)]"
        style={{ bottom: `calc(${pos} * (100% - 16px - 16px) + 8px)` }}
      >
        <div className="mx-auto mt-[7px] h-px w-5 bg-white/60" />
      </div>
    </div>
  );
}

const KEY_NAMES: Record<string, string> = {
  " ": "space",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Escape: "Escape",
  Enter: "Return",
  Backspace: "BackSpace",
  Tab: "Tab",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "Page_Up",
  PageDown: "Page_Down",
};

/** Converts a keyboard event into XDG shortcut syntax, or null for lone modifiers. */
export function eventToAccelerator(e: KeyboardEvent): string | null {
  if (["Control", "Shift", "Alt", "Meta", "OS", "AltGraph"].includes(e.key)) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("CTRL");
  if (e.altKey) mods.push("ALT");
  if (e.shiftKey) mods.push("SHIFT");
  if (e.metaKey) mods.push("LOGO");
  let key: string;
  if (e.code.startsWith("Numpad")) key = "KP_" + e.code.slice(6);
  else if (e.code.startsWith("Key")) key = e.code.slice(3).toLowerCase();
  else if (e.code.startsWith("Digit")) key = e.code.slice(5);
  else if (/^F\d{1,2}$/.test(e.key)) key = e.key;
  else key = KEY_NAMES[e.key] ?? e.key;
  return [...mods, key].join("+");
}

export function prettyAccelerator(acc: string): string {
  return acc
    .split("+")
    .map((p) => ({ CTRL: "Ctrl", ALT: "Alt", SHIFT: "Shift", LOGO: "Super" })[p] ?? (p.length === 1 ? p.toUpperCase() : p))
    .join(" + ");
}

/** Click, then press a key combination. Esc cancels, Backspace clears. */
export function HotkeyRecorder({
  value,
  onChange,
  conflict,
}: {
  value: string | null;
  onChange: (acc: string | null) => void;
  conflict?: string | null;
}) {
  const [recording, setRecording] = useState(false);
  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setRecording(false);
      if (e.key === "Backspace" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
        onChange(null);
        return setRecording(false);
      }
      const acc = eventToAccelerator(e);
      if (acc) {
        onChange(acc);
        setRecording(false);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording, onChange]);

  return (
    <div>
      <button
        type="button"
        onClick={() => setRecording((r) => !r)}
        className={clsx(
          "flex h-9 w-full items-center gap-2 rounded-lg border px-3 text-left text-[13px] transition-colors",
          recording
            ? "border-violet/60 bg-violet/10 text-violet-soft shadow-glow"
            : conflict
              ? "border-warn/40 bg-warn/5"
              : "border-line-strong bg-surface-2 hover:border-white/20",
        )}
      >
        <Keyboard size={14} className="text-faint" />
        {recording ? (
          <span className="animate-pulse-soft">Pulsa la combinación… (Esc cancela, ⌫ borra)</span>
        ) : value ? (
          <span className="font-mono text-xs">{prettyAccelerator(value)}</span>
        ) : (
          <span className="text-faint">Sin atajo — clic para asignar</span>
        )}
      </button>
      {conflict && <p className="mt-1.5 text-[11px] text-warn">{conflict}</p>}
    </div>
  );
}

export function IconPicker({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <div className="grid grid-cols-10 gap-1.5">
      {Object.keys(SOUND_ICONS).map((name) => (
        <button
          key={name}
          type="button"
          title={name}
          aria-label={`Icono ${name}`}
          onClick={() => onChange(name)}
          className={clsx(
            "grid aspect-square place-items-center rounded-lg border transition-colors",
            value === name ? "border-violet/60 bg-violet/15 text-violet-soft" : "border-line text-muted hover:bg-surface-3",
          )}
        >
          <SoundIcon name={name} size={15} />
        </button>
      ))}
    </div>
  );
}

export function ColorPicker({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <div className="flex flex-wrap gap-2">
      {SWATCHES.map((c) => (
        <button
          key={c}
          type="button"
          aria-label={`Color ${c}`}
          onClick={() => onChange(c)}
          className={clsx(
            "size-7 rounded-full border-2 transition-transform hover:scale-110",
            value === c ? "border-white" : "border-transparent",
          )}
          style={{ background: c }}
        />
      ))}
    </div>
  );
}
