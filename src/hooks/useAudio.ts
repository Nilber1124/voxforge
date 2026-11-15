import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { meterBus } from "../lib/meters";
import { useApp } from "../lib/store";
import type { Sound } from "../lib/types";

/** Detects sustained input clipping (raw mic peak at full scale). */
export function useInputClipping(): boolean {
  const [clipping, setClipping] = useState(false);
  useEffect(() => {
    let hits = 0;
    let quiet = 0;
    return meterBus.subscribe((m) => {
      if (m.micRaw >= 0.995) {
        hits++;
        quiet = 0;
      } else {
        quiet++;
      }
      if (hits > 15) setClipping(true);
      if (quiet > 90) {
        hits = 0;
        setClipping(false);
      }
    });
  }, []);
  return clipping;
}

/** Plays / stops a sound with error reporting. */
export function useSoundTrigger() {
  const run = useApp((s) => s.run);
  return (s: Sound) => run(api.triggerSound(s.id), `No se pudo reproducir «${s.name}»`);
}
