import clsx from "clsx";
import { AlertTriangle, DoorClosed, DoorOpen, Gauge, Mic, Sparkles } from "lucide-react";
import { useEffect, useRef } from "react";
import { DbReadout, VuMeter } from "../components/meters";
import { Badge, Card, CardHeader, Field, PageHeader, Select, Slider, Toggle, useDebouncedCallback, useLiveValue } from "../components/ui";
import { useInputClipping } from "../hooks/useAudio";
import { api } from "../lib/api";
import { dbToPos, meterBus, toDb } from "../lib/meters";
import { db, ms, pct, ratio } from "../lib/format";
import { useApp } from "../lib/store";
import type { CompressorParams, EngineConfig, GateParams } from "../lib/types";

/** Local editable copy of a processor's params, sent (debounced) to the engine. */
function useParams<T>(external: T, send: (v: T) => Promise<EngineConfig>): [T, (patch: Partial<T>) => void] {
  const run = useApp((s) => s.run);
  const setConfig = useApp((s) => s.setConfig);
  const [value, setValue] = useLiveValue(external);
  const push = useDebouncedCallback((v: T) => void run(send(v).then(setConfig)), 30);
  return [
    value,
    (patch) => {
      const next = { ...value, ...patch };
      setValue(next);
      push(next);
    },
  ];
}

export default function Microphone() {
  const config = useApp((s) => s.config)!;
  const status = useApp((s) => s.status?.status);
  const devices = useApp((s) => s.devices);
  const run = useApp((s) => s.run);
  const setConfig = useApp((s) => s.setConfig);
  const clipping = useInputClipping();
  const inputs = devices.filter((d) => d.kind === "input");
  const selectedMissing = config.inputDevice && !inputs.some((d) => d.name === config.inputDevice);

  return (
    <div>
      <PageHeader
        title="Microphone"
        subtitle="Elige tu micrófono y mejora la calidad de la señal. El procesamiento solo limpia y equilibra tu voz; no la transforma."
      />

      <Card className="mb-5">
        <CardHeader
          icon={<Mic size={16} />}
          title="Dispositivo de entrada"
          subtitle="Los micrófonos conectados o desconectados se detectan automáticamente"
          right={
            status?.inputMissing ? (
              <Badge tone="warn">Desconectado</Badge>
            ) : status?.capture === "running" ? (
              <Badge tone="ok">Capturando</Badge>
            ) : (
              <Badge tone="neutral">{status?.capture === "error" ? "Error" : "Esperando"}</Badge>
            )
          }
        />
        <div className="grid gap-6 px-5 pb-5 lg:grid-cols-[minmax(260px,420px)_1fr]">
          <div className="space-y-3">
            <Select
              label="Micrófono"
              value={config.inputDevice ?? ""}
              onChange={(v) => run(api.setInputDevice(v || null).then(setConfig))}
              options={[
                { value: "", label: "Predeterminado del sistema" },
                ...inputs.map((d) => ({ value: d.name, label: d.description + (d.isDefault ? " · predeterminado" : "") })),
                ...(selectedMissing ? [{ value: config.inputDevice!, label: "Micrófono desconectado", disabled: true }] : []),
              ]}
            />
            {status?.inputMissing && (
              <p className="flex gap-2 text-xs leading-relaxed text-warn">
                <AlertTriangle size={14} className="mt-0.5 shrink-0" />
                El micrófono elegido no está conectado. VOXFORGE lo reanudará automáticamente al volver a conectarlo,
                o puedes elegir otro.
              </p>
            )}
            {inputs.length === 0 && <p className="text-xs text-muted">No se detecta ningún micrófono en PipeWire.</p>}
          </div>
          <div className="space-y-3">
            <LevelRow label="Entrada" pick={(m) => m.micRaw} />
            <LevelRow label="Tras procesar" pick={(m) => m.micProcessed} />
            {clipping && (
              <p className="flex gap-2 text-xs text-warn">
                <AlertTriangle size={14} className="mt-0.5 shrink-0" />
                Saturación en la entrada: baja la ganancia del micrófono en el sistema (pavucontrol / alsamixer).
              </p>
            )}
          </div>
        </div>
      </Card>

      <div className="grid gap-5 xl:grid-cols-3">
        <NoiseReductionCard />
        <GateCard />
        <CompressorCard />
      </div>
    </div>
  );
}

function LevelRow({ label, pick }: { label: string; pick: (m: import("../lib/types").MeterSnapshot) => number }) {
  return (
    <div className="flex items-center gap-3">
      <span className="w-24 text-xs text-muted">{label}</span>
      <VuMeter pick={pick} orientation="horizontal" className="flex-1" thickness={8} />
      <DbReadout pick={pick} className="w-12 text-right text-xs" />
    </div>
  );
}

function ProcessorCard({
  icon,
  title,
  subtitle,
  enabled,
  onToggle,
  order,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  subtitle: string;
  enabled: boolean;
  onToggle: (v: boolean) => void;
  order: number;
  children: React.ReactNode;
}) {
  return (
    <Card className={clsx("transition-[border-color] duration-200", enabled && "border-violet/25")}>
      <CardHeader
        icon={icon}
        title={`${order}. ${title}`}
        subtitle={subtitle}
        right={<Toggle label={`Activar ${title}`} checked={enabled} onChange={onToggle} />}
      />
      <div className={clsx("space-y-4 px-5 pb-5 transition-opacity", !enabled && "opacity-55")}>{children}</div>
    </Card>
  );
}

function NoiseReductionCard() {
  const config = useApp((s) => s.config)!;
  const [p, set] = useParams(config.denoise, api.setDenoise);
  const vad = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let raf = 0;
    const tick = () => {
      if (vad.current) {
        const v = meterBus.latest && !meterBus.stale() ? meterBus.latest.voiceActivity : 0;
        vad.current.style.width = `${Math.round(v * 100)}%`;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);

  return (
    <ProcessorCard
      order={1}
      icon={<Sparkles size={16} />}
      title="Noise Reduction"
      subtitle="Elimina ruido de fondo: ventiladores, teclado, ambiente"
      enabled={p.enabled}
      onToggle={(enabled) => set({ enabled })}
    >
      <Slider
        label="Intensidad"
        value={p.intensity}
        min={0}
        max={1}
        step={0.01}
        format={pct}
        disabled={!p.enabled}
        onChange={(intensity) => set({ intensity })}
        help="Mezcla entre la señal original y la limpia. 100 % = máxima supresión. Usa RNNoise, una red neuronal entrenada para separar voz de ruido. Añade 10 ms de latencia."
      />
      <Field label="Detección de voz (RNNoise)">
        <div className="h-2 overflow-hidden rounded-full bg-white/[0.05]">
          <div ref={vad} className="h-full rounded-full bg-gradient-to-r from-violet to-cyan transition-[width] duration-75" style={{ width: 0 }} />
        </div>
        <p className="text-[11px] text-faint">Probabilidad de que lo que entra sea voz. Habla y debería subir.</p>
      </Field>
    </ProcessorCard>
  );
}

function GateCard() {
  const config = useApp((s) => s.config)!;
  const [p, set] = useParams<GateParams>(config.gate, api.setGate);
  const envBar = useRef<HTMLDivElement>(null);
  const led = useRef<HTMLDivElement>(null);
  const ledText = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    let raf = 0;
    const tick = () => {
      const m = meterBus.latest && !meterBus.stale() ? meterBus.latest : null;
      const env = m ? m.gateEnvelopeDb : -120;
      const open = m ? m.gateGain > 0.5 : false;
      if (envBar.current) envBar.current.style.width = `${dbToPos(env, -80) * 100}%`;
      if (led.current) led.current.dataset.open = open ? "1" : "0";
      if (ledText.current) ledText.current.textContent = open ? "Abierta: pasa tu voz" : "Cerrada: silencio";
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);

  return (
    <ProcessorCard
      order={2}
      icon={<DoorOpen size={16} />}
      title="Noise Gate"
      subtitle="Silencia el micrófono cuando no hablas"
      enabled={p.enabled}
      onToggle={(enabled) => set({ enabled })}
    >
      {/* Visualisation: level vs threshold */}
      <div className="rounded-xl border border-line bg-black/20 p-3">
        <div className="mb-2 flex items-center justify-between text-[11px]">
          <div ref={led} data-open="0" className="group flex items-center gap-2 text-muted data-[open=1]:text-ok">
            <span className="grid size-5 place-items-center rounded-md bg-white/5 group-data-[open=1]:bg-ok/15">
              <DoorClosed size={12} className="group-data-[open=1]:hidden" />
              <DoorOpen size={12} className="hidden group-data-[open=1]:block" />
            </span>
            <span ref={ledText}>Cerrada</span>
          </div>
          <span className="font-mono text-faint">umbral {db(p.thresholdDb)}</span>
        </div>
        <div className="relative h-3 overflow-hidden rounded-full bg-white/[0.05]">
          <div ref={envBar} className="absolute inset-y-0 left-0 rounded-full bg-gradient-to-r from-violet to-cyan" style={{ width: 0 }} />
          <div className="absolute inset-y-[-2px] w-0.5 bg-warn" style={{ left: `${dbToPos(p.thresholdDb, -80) * 100}%` }} />
        </div>
        <p className="mt-2 text-[11px] leading-relaxed text-faint">
          Si la barra supera la línea amarilla, la puerta se abre. Ajusta el umbral para que se abra al hablar y se
          cierre en silencio.
        </p>
      </div>
      <Slider label="Threshold (umbral)" value={p.thresholdDb} min={-80} max={-10} step={0.5} format={db} disabled={!p.enabled} onChange={(thresholdDb) => set({ thresholdDb })} help="Nivel a partir del cual se considera que hablas." />
      <div className="space-y-4">
        <Slider label="Attack" value={p.attackMs} min={0.1} max={50} step={0.1} format={ms} disabled={!p.enabled} onChange={(attackMs) => set({ attackMs })} help="Tiempo de apertura. Corto = no se pierde el inicio de las palabras." />
        <Slider label="Hold" value={p.holdMs} min={0} max={1000} step={5} format={ms} disabled={!p.enabled} onChange={(holdMs) => set({ holdMs })} help="Tiempo que permanece abierta tras dejar de hablar; evita cortes entre palabras." />
        <Slider label="Release" value={p.releaseMs} min={5} max={1500} step={5} format={ms} disabled={!p.enabled} onChange={(releaseMs) => set({ releaseMs })} help="Duración del cierre suave." />
      </div>
    </ProcessorCard>
  );
}

/** Same static curve as the Rust compressor (soft knee 6 dB). */
function reduction(level: number, threshold: number, r: number) {
  const knee = 6;
  const over = level - threshold;
  const slope = 1 - 1 / r;
  if (2 * over < -knee) return 0;
  if (2 * Math.abs(over) <= knee) {
    const x = over + knee / 2;
    return (slope * x * x) / (2 * knee);
  }
  return slope * over;
}

function CompressorCard() {
  const config = useApp((s) => s.config)!;
  const [p, set] = useParams<CompressorParams>(config.compressor, api.setCompressor);
  const grBar = useRef<HTMLDivElement>(null);
  const grText = useRef<HTMLSpanElement>(null);
  const dot = useRef<SVGCircleElement>(null);
  const pRef = useRef(p);
  pRef.current = p;

  const size = 150;
  const minDb = -60;
  const toXY = (inDb: number, outDb: number) => [((inDb - minDb) / -minDb) * size, size - ((outDb - minDb) / -minDb) * size] as const;
  const path = Array.from({ length: 61 }, (_, i) => {
    const inDb = minDb + i;
    const out = inDb - reduction(inDb, p.thresholdDb, p.ratio) + p.makeupDb;
    const [x, y] = toXY(inDb, Math.min(0, out));
    return `${i ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`;
  }).join(" ");

  useEffect(() => {
    let raf = 0;
    let smoothGr = 0;
    let last = 0;
    const tick = (t: number) => {
      const m = meterBus.latest && !meterBus.stale() ? meterBus.latest : null;
      const gr = m ? m.compReductionDb : 0;
      smoothGr = gr > smoothGr ? gr : smoothGr * 0.9 + gr * 0.1;
      if (grBar.current) grBar.current.style.height = `${Math.min(1, smoothGr / 24) * 100}%`;
      if (grText.current && t - last > 120) {
        grText.current.textContent = smoothGr < 0.05 ? "0.0" : `-${smoothGr.toFixed(1)}`;
        last = t;
      }
      if (dot.current && m) {
        const inDb = Math.max(minDb, toDb(m.micRaw));
        const pp = pRef.current;
        const out = inDb - reduction(inDb, pp.thresholdDb, pp.ratio) + pp.makeupDb;
        const [x, y] = toXY(inDb, Math.min(0, out));
        dot.current.setAttribute("cx", String(x));
        dot.current.setAttribute("cy", String(y));
        dot.current.style.opacity = inDb > minDb + 1 ? "1" : "0";
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const [tx, ty] = toXY(p.thresholdDb, p.thresholdDb);

  return (
    <ProcessorCard
      order={3}
      icon={<Gauge size={16} />}
      title="Compressor"
      subtitle="Equilibra el volumen: suaviza los picos y realza lo bajo"
      enabled={p.enabled}
      onToggle={(enabled) => set({ enabled })}
    >
      <div className="flex gap-4 rounded-xl border border-line bg-black/20 p-3">
        <svg viewBox={`-4 -4 ${size + 8} ${size + 8}`} className="h-[150px] w-[150px] shrink-0" aria-label="Curva de compresión">
          {[0.25, 0.5, 0.75].map((f) => (
            <g key={f} stroke="rgba(255,255,255,0.05)">
              <line x1={f * size} y1={0} x2={f * size} y2={size} />
              <line x1={0} y1={f * size} x2={size} y2={f * size} />
            </g>
          ))}
          <line x1={0} y1={size} x2={size} y2={0} stroke="rgba(255,255,255,0.12)" strokeDasharray="3 3" />
          <line x1={tx} y1={0} x2={tx} y2={size} stroke="rgba(251,191,36,0.4)" strokeDasharray="2 3" />
          <path d={path} fill="none" stroke="url(#vf-comp)" strokeWidth={2.2} />
          <defs>
            <linearGradient id="vf-comp" x1="0" x2="1">
              <stop offset="0" stopColor="#8b5cf6" />
              <stop offset="1" stopColor="#22d3ee" />
            </linearGradient>
          </defs>
          <circle ref={dot} r={4} fill="#fff" style={{ opacity: 0 }} />
          <circle cx={tx} cy={ty} r={2.5} fill="#fbbf24" />
        </svg>
        <div className="flex flex-1 flex-col items-center">
          <div className="text-[10px] tracking-wider text-faint uppercase">Reducción</div>
          <div className="relative my-2 w-3 flex-1 overflow-hidden rounded-full bg-white/[0.05]">
            <div ref={grBar} className="absolute inset-x-0 top-0 rounded-full bg-gradient-to-b from-warn to-bad" style={{ height: 0 }} />
          </div>
          <div className="font-mono text-xs tabular">
            <span ref={grText}>0.0</span> dB
          </div>
        </div>
      </div>
      <Slider label="Threshold" value={p.thresholdDb} min={-60} max={0} step={0.5} format={db} disabled={!p.enabled} onChange={(thresholdDb) => set({ thresholdDb })} help="Por encima de este nivel empieza a reducirse el volumen." />
      <Slider label="Ratio" value={p.ratio} min={1} max={20} step={0.1} format={ratio} disabled={!p.enabled} onChange={(r) => set({ ratio: r })} help="Cuánto se reduce lo que supera el umbral. 3:1 es natural para voz; 8:1 o más actúa casi como limitador." />
      <div className="grid grid-cols-2 gap-3">
        <Slider label="Attack" value={p.attackMs} min={0.1} max={100} step={0.1} format={ms} disabled={!p.enabled} onChange={(attackMs) => set({ attackMs })} help="Rapidez con la que reacciona a un pico." />
        <Slider label="Release" value={p.releaseMs} min={5} max={1000} step={5} format={ms} disabled={!p.enabled} onChange={(releaseMs) => set({ releaseMs })} help="Rapidez con la que vuelve a la normalidad." />
      </div>
      <Slider label="Makeup Gain" value={p.makeupDb} min={0} max={24} step={0.5} format={db} disabled={!p.enabled} onChange={(makeupDb) => set({ makeupDb })} help="Ganancia añadida tras comprimir para recuperar volumen." />
    </ProcessorCard>
  );
}

