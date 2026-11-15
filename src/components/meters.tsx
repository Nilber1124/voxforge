// Real-time meters driven by requestAnimationFrame from the meter bus.
// They never trigger React re-renders: styles are mutated directly.

import clsx from "clsx";
import { useEffect, useRef } from "react";
import { HISTORY_LEN, linToPos, meterBus, toDb } from "../lib/meters";
import type { MeterSnapshot } from "../lib/types";

type Pick = (m: MeterSnapshot) => number;

const DECAY_PER_FRAME = 0.035; // smooth fall-off
const PEAK_HOLD_MS = 1200;

/** Calls `draw` every animation frame with the smoothed meter position. */
function useMeterLoop(pick: Pick, draw: (pos: number, peakPos: number, raw: number) => void) {
  const pickRef = useRef(pick);
  pickRef.current = pick;
  const drawRef = useRef(draw);
  drawRef.current = draw;
  useEffect(() => {
    let raf = 0;
    let level = 0;
    let peak = 0;
    let peakAt = 0;
    const tick = (t: number) => {
      const m = meterBus.latest;
      const raw = m && !meterBus.stale() ? pickRef.current(m) : 0;
      const target = linToPos(raw);
      level = target > level ? target : Math.max(target, level - DECAY_PER_FRAME);
      if (level >= peak || t - peakAt > PEAK_HOLD_MS) {
        peak = level;
        peakAt = t;
      }
      drawRef.current(level, peak, raw);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);
}

const GRADIENT = "linear-gradient(to top, #8b5cf6 0%, #7c83f7 55%, #22d3ee 82%, #fbbf24 93%, #f87171 100%)";

export function VuMeter({
  pick,
  orientation = "vertical",
  className,
  thickness = 8,
}: {
  pick: Pick;
  orientation?: "vertical" | "horizontal";
  className?: string;
  thickness?: number;
}) {
  const bar = useRef<HTMLDivElement>(null);
  const peak = useRef<HTMLDivElement>(null);
  const vertical = orientation === "vertical";
  useMeterLoop(pick, (pos, peakPos) => {
    if (bar.current) bar.current.style.clipPath = vertical ? `inset(${(1 - pos) * 100}% 0 0 0)` : `inset(0 ${(1 - pos) * 100}% 0 0)`;
    if (peak.current) {
      peak.current.style[vertical ? "bottom" : "left"] = `calc(${peakPos * 100}% - 1px)`;
      peak.current.style.opacity = peakPos > 0.01 ? "1" : "0";
    }
  });
  return (
    <div
      className={clsx("relative overflow-hidden rounded-full bg-white/[0.05]", className)}
      style={vertical ? { width: thickness } : { height: thickness }}
    >
      <div
        ref={bar}
        className="absolute inset-0 rounded-full"
        style={{ background: vertical ? GRADIENT : GRADIENT.replace("to top", "to right"), clipPath: "inset(100% 0 0 0)" }}
      />
      <div
        ref={peak}
        className={clsx("absolute bg-white/80", vertical ? "inset-x-0 h-[2px]" : "inset-y-0 w-[2px]")}
        style={{ opacity: 0 }}
      />
    </div>
  );
}

/** Stereo pair of vertical meters. */
export function StereoMeter({ pickL, pickR, className }: { pickL: Pick; pickR: Pick; className?: string }) {
  return (
    <div className={clsx("flex gap-1", className)}>
      <VuMeter pick={pickL} className="h-full" thickness={7} />
      <VuMeter pick={pickR} className="h-full" thickness={7} />
    </div>
  );
}

/** dBFS numeric readout updated ~10 times per second. */
export function DbReadout({ pick, className }: { pick: Pick; className?: string }) {
  const el = useRef<HTMLSpanElement>(null);
  const last = useRef(0);
  const hold = useRef(-120);
  useMeterLoop(pick, (_pos, _peak, raw) => {
    const db = toDb(raw);
    hold.current = Math.max(db, hold.current);
    const now = performance.now();
    if (now - last.current > 120 && el.current) {
      const v = hold.current;
      el.current.textContent = v <= -90 ? "-∞" : v.toFixed(1);
      hold.current = -120;
      last.current = now;
    }
  });
  return (
    <span ref={el} className={clsx("font-mono tabular", className)}>
      -∞
    </span>
  );
}

/** Small LED that lights when the signal exceeds a threshold. */
export function ActivityLed({ pick, threshold = 0.01, className }: { pick: Pick; threshold?: number; className?: string }) {
  const el = useRef<HTMLSpanElement>(null);
  useMeterLoop(pick, (_p, _pk, raw) => {
    if (el.current) el.current.dataset.on = raw > threshold ? "1" : "0";
  });
  return (
    <span
      ref={el}
      data-on="0"
      className={clsx(
        "inline-block size-2 rounded-full bg-white/15 transition-[background,box-shadow] duration-100 data-[on=1]:bg-ok data-[on=1]:shadow-[0_0_8px_rgb(52_211_153/0.8)]",
        className,
      )}
    />
  );
}

/**
 * Scrolling level history (processed mic + output) drawn on a canvas.
 * Uses real meter history; flat when no audio arrives.
 */
export function LevelScope({ className }: { className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let raf = 0;
    const draw = () => {
      const c = canvas.current;
      if (c) {
        const dpr = window.devicePixelRatio || 1;
        const w = c.clientWidth;
        const h = c.clientHeight;
        if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) {
          c.width = Math.round(w * dpr);
          c.height = Math.round(h * dpr);
        }
        const ctx = c.getContext("2d");
        if (ctx) {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, w, h);
          // grid lines at -12/-24/-36/-48 dB
          ctx.strokeStyle = "rgba(255,255,255,0.05)";
          ctx.lineWidth = 1;
          for (const db of [-12, -24, -36, -48]) {
            const y = h - linToPos(10 ** (db / 20)) * h;
            ctx.beginPath();
            ctx.moveTo(0, y + 0.5);
            ctx.lineTo(w, y + 0.5);
            ctx.stroke();
          }
          const series = (data: Float32Array, stroke: string, fill: string | null) => {
            const n = HISTORY_LEN;
            const step = w / (n - 1);
            ctx.beginPath();
            for (let i = 0; i < n; i++) {
              const v = data[(meterBus.head + i) % n] ?? 0;
              const x = i * step;
              const y = h - linToPos(v) * (h - 4) - 2;
              if (i === 0) ctx.moveTo(x, y);
              else ctx.lineTo(x, y);
            }
            ctx.strokeStyle = stroke;
            ctx.lineWidth = 1.5;
            ctx.stroke();
            if (fill) {
              ctx.lineTo(w, h);
              ctx.lineTo(0, h);
              ctx.closePath();
              const g = ctx.createLinearGradient(0, 0, 0, h);
              g.addColorStop(0, fill);
              g.addColorStop(1, "rgba(139,92,246,0)");
              ctx.fillStyle = g;
              ctx.fill();
            }
          };
          series(meterBus.outHistory, "rgba(34,211,238,0.85)", null);
          series(meterBus.micHistory, "rgba(167,139,250,1)", "rgba(139,92,246,0.28)");
        }
      }
      raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(raf);
  }, []);
  return <canvas ref={canvas} className={clsx("block h-full w-full", className)} />;
}
