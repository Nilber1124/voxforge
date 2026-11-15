// Meter data path. Snapshots arrive ~30 times per second from the backend;
// pushing them through React state would re-render whole pages. Instead the
// latest snapshot lives here and meter components read it inside their own
// requestAnimationFrame loop and mutate DOM styles directly.

import type { MeterSnapshot } from "./types";

type Listener = (m: MeterSnapshot) => void;

const HISTORY = 240; // ~8 s at 30 fps

class MeterBus {
  latest: MeterSnapshot | null = null;
  /** Rolling history of processed mic and output peaks for the scope. */
  micHistory = new Float32Array(HISTORY);
  outHistory = new Float32Array(HISTORY);
  head = 0;
  lastUpdate = 0;
  private listeners = new Set<Listener>();

  push(m: MeterSnapshot) {
    this.latest = m;
    this.lastUpdate = performance.now();
    this.micHistory[this.head] = m.micProcessed;
    this.outHistory[this.head] = Math.max(m.output[0], m.output[1]);
    this.head = (this.head + 1) % HISTORY;
    this.listeners.forEach((l) => l(m));
  }

  subscribe(l: Listener) {
    this.listeners.add(l);
    return () => {
      this.listeners.delete(l);
    };
  }

  /** True when no data arrived recently (engine down or window hidden). */
  stale() {
    return performance.now() - this.lastUpdate > 500;
  }
}

export const meterBus = new MeterBus();
export const HISTORY_LEN = HISTORY;

/** Linear amplitude -> dBFS. */
export function toDb(lin: number): number {
  return lin <= 1e-6 ? -120 : 20 * Math.log10(lin);
}

/** Maps dBFS to a 0..1 meter position (range -60..+3 dB, slightly log-shaped). */
export function dbToPos(db: number, floor = -60): number {
  if (db <= floor) return 0;
  const p = (db - floor) / (3 - floor);
  return Math.min(1, Math.max(0, Math.pow(p, 1.25)));
}

export function linToPos(lin: number): number {
  return dbToPos(toDb(lin));
}
