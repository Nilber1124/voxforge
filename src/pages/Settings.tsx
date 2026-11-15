import clsx from "clsx";
import { AlertTriangle, AppWindow, AudioLines, CheckCircle2, FolderOpen, HardDrive, Info, Keyboard, Loader2, Power, Trash2 } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { useState, type ReactNode } from "react";
import { HotkeyRecorder, prettyAccelerator } from "../components/controls";
import { Badge, Button, Card, CardHeader, PageHeader, Select, SettingRow, Toggle } from "../components/ui";
import { api } from "../lib/api";
import { bytes } from "../lib/format";
import { useApp } from "../lib/store";
import type { AppSettings, HotkeyAction, HotkeyBinding } from "../lib/types";

type Tab = "audio" | "hotkeys" | "app" | "storage" | "about";

const TABS: { id: Tab; label: string; icon: ReactNode }[] = [
  { id: "audio", label: "Audio", icon: <AudioLines size={15} /> },
  { id: "hotkeys", label: "Atajos", icon: <Keyboard size={15} /> },
  { id: "app", label: "Aplicación", icon: <AppWindow size={15} /> },
  { id: "storage", label: "Almacenamiento", icon: <HardDrive size={15} /> },
  { id: "about", label: "Acerca de", icon: <Info size={15} /> },
];

export default function Settings() {
  const [tab, setTab] = useState<Tab>("audio");
  return (
    <div>
      <PageHeader title="Settings" subtitle="Configuración de audio, atajos globales, comportamiento de la aplicación y almacenamiento." />
      <div className="grid gap-6 lg:grid-cols-[200px_1fr]">
        <nav className="flex flex-row gap-1 lg:flex-col" aria-label="Secciones de ajustes">
          {TABS.map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={clsx(
                "flex h-9 items-center gap-2.5 rounded-lg px-3 text-[13px] font-medium transition-colors",
                tab === t.id ? "bg-surface-3 text-fg" : "text-muted hover:bg-surface-2 hover:text-fg",
              )}
            >
              <span className={tab === t.id ? "text-violet-soft" : "text-faint"}>{t.icon}</span>
              {t.label}
            </button>
          ))}
        </nav>
        <div className="min-w-0 max-w-3xl">
          {tab === "audio" && <AudioSettings />}
          {tab === "hotkeys" && <HotkeySettings />}
          {tab === "app" && <AppSettingsPanel />}
          {tab === "storage" && <StorageSettings />}
          {tab === "about" && <About />}
        </div>
      </div>
    </div>
  );
}

function Panel({ title, subtitle, children }: { title: string; subtitle?: string; children: ReactNode }) {
  return (
    <Card className="mb-5">
      <CardHeader title={title} subtitle={subtitle} />
      <div className="divide-y divide-line px-5 pb-2">{children}</div>
    </Card>
  );
}

function AudioSettings() {
  const config = useApp((s) => s.config)!;
  const devices = useApp((s) => s.devices);
  const status = useApp((s) => s.status?.status);
  const run = useApp((s) => s.run);
  const setConfig = useApp((s) => s.setConfig);
  const inputs = devices.filter((d) => d.kind === "input");
  const outputs = devices.filter((d) => d.kind === "output");
  return (
    <>
      <Panel title="Dispositivos">
        <SettingRow title="Dispositivo de entrada" description="Micrófono físico que procesa VOXFORGE.">
          <Select
            className="w-72"
            label="Dispositivo de entrada"
            value={config.inputDevice ?? ""}
            onChange={(v) => run(api.setInputDevice(v || null).then(setConfig))}
            options={[{ value: "", label: "Predeterminado del sistema" }, ...inputs.map((d) => ({ value: d.name, label: d.description }))]}
          />
        </SettingRow>
        <SettingRow title="Dispositivo de monitorización" description="Donde escuchas el soundboard (y tu voz si lo activas).">
          <Select
            className="w-72"
            label="Dispositivo de monitorización"
            value={config.monitor.device ?? ""}
            onChange={(v) => run(api.setMonitor({ ...config.monitor, device: v || null }).then(setConfig))}
            options={[{ value: "", label: "Salida predeterminada" }, ...outputs.map((d) => ({ value: d.name, label: d.description }))]}
          />
        </SettingRow>
      </Panel>
      <Panel title="Rendimiento y latencia">
        <SettingRow
          title="Frecuencia de muestreo"
          description="Fija en 48 kHz: es la frecuencia nativa de PipeWire y la que requiere la reducción de ruido (RNNoise). PipeWire convierte automáticamente si tu dispositivo usa otra."
        >
          <Badge tone="neutral">48 000 Hz</Badge>
        </SettingRow>
        <SettingRow
          title="Tamaño de buffer"
          description="Menor = menos latencia, pero más CPU y riesgo de cortes. 512 es un buen equilibrio; usa 256 o 128 si tu equipo lo soporta."
        >
          <Select
            className="w-56"
            label="Tamaño de buffer"
            value={String(config.bufferFrames)}
            onChange={(v) => run(api.setBufferSize(Number(v)).then(setConfig))}
            options={[128, 256, 512, 1024, 2048].map((f) => ({ value: String(f), label: `${f} muestras · ${((f / 48000) * 1000).toFixed(1)} ms` }))}
          />
        </SettingRow>
        <SettingRow
          title="Latencia estimada del micrófono virtual"
          description="Buffer de captura + buffer de salida + 10 ms del procesado de ruido. Las aplicaciones pueden añadir su propio buffer."
        >
          <span className="font-mono text-sm tabular">≈ {((2 * config.bufferFrames) / 48 + 10).toFixed(0)} ms</span>
        </SettingRow>
        <SettingRow title="Estado del motor" description={status?.lastError ?? "Sin errores recientes."}>
          <Badge tone={status?.state === "running" ? "ok" : "warn"}>{status?.state === "running" ? "Activo" : status?.state ?? "—"}</Badge>
        </SettingRow>
      </Panel>
    </>
  );
}

const GLOBAL_ACTIONS: { action: HotkeyAction; title: string; description: string }[] = [
  { action: { type: "toggleMicMute" }, title: "Silenciar micrófono", description: "Activa o silencia tu voz en el micrófono virtual." },
  { action: { type: "toggleVirtualMic" }, title: "Micrófono virtual", description: "Activa o desactiva el dispositivo virtual." },
  { action: { type: "stopAll" }, title: "Detener sonidos", description: "Detiene todos los sonidos en reproducción." },
];

const sameAction = (a: HotkeyAction, b: HotkeyAction) => JSON.stringify(a) === JSON.stringify(b);

function HotkeySettings() {
  const hotkeys = useApp((s) => s.hotkeys);
  const status = useApp((s) => s.hotkeyStatus);
  const profiles = useApp((s) => s.profiles);
  const sounds = useApp((s) => s.sounds);
  const info = useApp((s) => s.info);
  const run = useApp((s) => s.run);
  const [conflicts, setConflicts] = useState<Record<string, string>>({});

  const setFor = async (action: HotkeyAction, acc: string | null) => {
    const key = JSON.stringify(action);
    setConflicts((c) => ({ ...c, [key]: "" }));
    const existing = hotkeys.find((h) => sameAction(h.action, action));
    let next: HotkeyBinding[] = hotkeys.filter((h) => h !== existing);
    if (acc) {
      const normalized = await run(api.validateAccelerator(acc), "Atajo no válido");
      if (!normalized) return;
      if (next.some((h) => h.accelerator.toUpperCase() === normalized.toUpperCase())) {
        setConflicts((c) => ({ ...c, [key]: `${prettyAccelerator(normalized)} ya está asignado a otra acción.` }));
        return;
      }
      next = [...next, { id: existing?.id ?? crypto.randomUUID(), accelerator: normalized, action }];
    }
    const saved = await run(api.setHotkeys(next), "No se pudo guardar el atajo");
    if (saved) useApp.getState().setHotkeys(saved);
  };

  const row = (action: HotkeyAction, title: string, description: string) => {
    const key = JSON.stringify(action);
    const b = hotkeys.find((h) => sameAction(h.action, action));
    const bound = status?.bound.find((x) => x.bindingId === b?.id);
    return (
      <div key={key} className="grid grid-cols-[1fr_260px] items-center gap-6 py-3.5">
        <div>
          <div className="text-[13px] font-medium">{title}</div>
          <div className="mt-0.5 text-xs text-muted">
            {description}
            {bound?.trigger && <span className="ml-1 text-cyan">· Sistema: {bound.trigger}</span>}
          </div>
        </div>
        <HotkeyRecorder value={b?.accelerator ?? null} onChange={(acc) => setFor(action, acc)} conflict={conflicts[key] || null} />
      </div>
    );
  };

  const soundBindings = hotkeys.filter((h) => h.action.type === "playSound");

  return (
    <>
      <Card className="mb-5 p-5">
        <div className="flex items-start gap-3">
          {status?.pending ? (
            <Loader2 size={18} className="mt-0.5 animate-spin text-cyan" />
          ) : status?.error ? (
            <AlertTriangle size={18} className="mt-0.5 text-warn" />
          ) : (
            <CheckCircle2 size={18} className={clsx("mt-0.5", status?.available ? "text-ok" : "text-faint")} />
          )}
          <div className="text-xs leading-relaxed text-muted">
            <div className="text-[13px] font-medium text-fg">
              {status?.pending
                ? "Registrando atajos en el escritorio…"
                : status?.error
                  ? "Los atajos globales no están disponibles"
                  : status?.available
                    ? `${status.bound.length} atajo(s) global(es) activos`
                    : "Sin atajos asignados"}
            </div>
            {status?.error ? (
              <p className="mt-1">{status.error}</p>
            ) : (
              <p className="mt-1">
                En {info?.sessionType === "wayland" ? "Wayland" : "tu sesión"} ({info?.desktop}) los atajos globales se registran mediante el
                portal del escritorio (XDG GlobalShortcuts). La primera vez tu escritorio puede pedir confirmación y puedes
                cambiarlos también en sus ajustes del sistema. Funcionan con VOXFORGE minimizado o en la bandeja. Los atajos
                se guardan en el perfil activo.
              </p>
            )}
          </div>
        </div>
      </Card>
      <Panel title="Acciones globales">
        {GLOBAL_ACTIONS.map((a) => row(a.action, a.title, a.description))}
      </Panel>
      <Panel title="Cambiar de perfil">
        {profiles.map((p) => row({ type: "switchProfile", profileId: p.id }, `Perfil «${p.name}»`, "Activa este perfil al instante."))}
      </Panel>
      <Panel title="Sonidos" subtitle="Asigna atajos a sonidos desde Soundboard → ajustes del sonido.">
        {soundBindings.length === 0 && <p className="py-3 text-xs text-muted">Ningún sonido tiene atajo todavía.</p>}
        {soundBindings.map((b) => {
          const a = b.action;
          const s = a.type === "playSound" ? sounds.find((x) => x.id === a.soundId) : undefined;
          return (
            <div key={b.id} className="flex items-center justify-between py-3">
              <span className="text-[13px]">{s?.name ?? "Sonido eliminado"}</span>
              <span className="font-mono text-xs text-muted">{prettyAccelerator(b.accelerator)}</span>
            </div>
          );
        })}
      </Panel>
    </>
  );
}

function AppSettingsPanel() {
  const settings = useApp((s) => s.settings)!;
  const run = useApp((s) => s.run);
  const update = async (patch: Partial<AppSettings>) => {
    const next = { ...settings, ...patch };
    useApp.getState().setSettings(next);
    const saved = await run(api.saveSettings(next));
    useApp.getState().setSettings(saved ?? settings);
  };
  return (
    <>
      <Panel title="Inicio y bandeja">
        <SettingRow title="Iniciar con la sesión" description="Arranca VOXFORGE al iniciar sesión (archivo .desktop en ~/.config/autostart).">
          <Toggle label="Inicio automático" checked={settings.autostart} onChange={(autostart) => update({ autostart })} />
        </SettingRow>
        <SettingRow title="Iniciar minimizado" description="Arranca solo en la bandeja, con el micrófono virtual listo.">
          <Toggle label="Iniciar minimizado" checked={settings.startMinimized} onChange={(startMinimized) => update({ startMinimized })} />
        </SettingRow>
        <SettingRow title="Minimizar a la bandeja" description="Al minimizar, la ventana se oculta y queda el icono de la bandeja.">
          <Toggle label="Minimizar a la bandeja" checked={settings.minimizeToTray} onChange={(minimizeToTray) => update({ minimizeToTray })} />
        </SettingRow>
        <SettingRow title="Cerrar a la bandeja" description="Cerrar la ventana no detiene el audio. Usa «Salir» en la bandeja para cerrar del todo.">
          <Toggle label="Cerrar a la bandeja" checked={settings.closeToTray} onChange={(closeToTray) => update({ closeToTray })} />
        </SettingRow>
      </Panel>
      <Panel title="Apariencia y avisos">
        <SettingRow title="Tema visual" description="Grafito equilibrado o Medianoche con negros puros (ideal para pantallas OLED).">
          <Select
            className="w-48"
            label="Tema"
            value={settings.theme}
            onChange={(theme) => update({ theme })}
            options={[
              { value: "graphite", label: "Grafito" },
              { value: "midnight", label: "Medianoche" },
            ]}
          />
        </SettingRow>
        <SettingRow title="Notificaciones del escritorio" description="Avisos cuando la ventana está oculta: pérdida de PipeWire, cambios de perfil por atajo.">
          <Toggle label="Notificaciones" checked={settings.notifications} onChange={(notifications) => update({ notifications })} />
        </SettingRow>
      </Panel>
      <Card className="p-5">
        <div className="flex items-center justify-between">
          <div>
            <div className="text-[13px] font-medium">Salir de VOXFORGE</div>
            <div className="text-xs text-muted">Detiene el audio y elimina el micrófono virtual.</div>
          </div>
          <Button variant="danger" icon={<Power size={14} />} onClick={() => api.quit()}>
            Salir
          </Button>
        </div>
      </Card>
    </>
  );
}

function StorageSettings() {
  const settings = useApp((s) => s.settings)!;
  const library = useApp((s) => s.library);
  const info = useApp((s) => s.info);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const [busy, setBusy] = useState(false);

  const refresh = async () => {
    const l = await run(api.libraryUsage());
    if (l) useApp.getState().setLibrary(l);
  };
  const move = async () => {
    const dir = await open({ directory: true, title: "Nueva ubicación de la biblioteca" });
    if (!dir || Array.isArray(dir)) return;
    setBusy(true);
    const s = await run(api.moveLibrary(dir), "No se pudo mover la biblioteca");
    setBusy(false);
    if (s) {
      useApp.getState().setSettings(s);
      toast({ kind: "success", title: "Biblioteca movida", message: s.libraryDir });
      await refresh();
    }
  };
  const clean = async () => {
    const n = await run(api.cleanLibrary());
    if (n !== undefined) {
      toast({ kind: "info", title: n ? `${n} archivo(s) huérfano(s) eliminados` : "No había archivos huérfanos" });
      await refresh();
    }
  };

  return (
    <>
      <Panel title="Biblioteca de sonidos">
        <SettingRow title="Ubicación" description={settings.libraryDir}>
          <div className="flex gap-2">
            <Button size="sm" icon={<FolderOpen size={13} />} onClick={() => run(api.openFolder("library"))}>
              Abrir
            </Button>
            <Button size="sm" disabled={busy} icon={busy ? <Loader2 size={13} className="animate-spin" /> : undefined} onClick={move}>
              Cambiar…
            </Button>
          </div>
        </SettingRow>
        <SettingRow title="Uso" description="Los sonidos importados se copian aquí; puedes borrar los originales.">
          <span className="font-mono text-sm tabular">
            {library ? `${library.sounds} sonidos · ${bytes(library.bytes)}` : "—"}
          </span>
        </SettingRow>
        <SettingRow title="Limpiar archivos huérfanos" description="Borra archivos de audio de la carpeta que ningún sonido utiliza.">
          <Button size="sm" variant="secondary" icon={<Trash2 size={13} />} onClick={clean}>
            Limpiar
          </Button>
        </SettingRow>
      </Panel>
      <Panel title="Persistencia">
        <SettingRow title="Base de datos" description={info?.dbPath}>
          <Button size="sm" icon={<FolderOpen size={13} />} onClick={() => run(api.openFolder("data"))}>
            Abrir carpeta
          </Button>
        </SettingRow>
        <SettingRow
          title="Guardado automático"
          description="Los cambios de audio se guardan en el perfil activo unos 400 ms después de modificarlos. Los ajustes de la aplicación, al instante."
        >
          <Badge tone="ok">Activo</Badge>
        </SettingRow>
      </Panel>
    </>
  );
}

function About() {
  const info = useApp((s) => s.info);
  const status = useApp((s) => s.status?.status);
  const deps: [string, string][] = [
    ["Tauri 2", "Aplicación de escritorio"],
    ["React 19 · TypeScript · Tailwind CSS 4", "Interfaz"],
    ["pipewire-rs", "Captura, micrófono virtual y monitorización"],
    ["nnnoiseless (RNNoise)", "Reducción de ruido"],
    ["symphonia · rubato", "Decodificación MP3/WAV/OGG/FLAC y remuestreo"],
    ["rusqlite (SQLite)", "Perfiles, biblioteca y ajustes"],
    ["zbus", "Portal de atajos globales y notificaciones"],
    ["ksni", "Icono de bandeja (StatusNotifierItem)"],
  ];
  return (
    <>
      <Card className="mb-5 p-6">
        <div className="text-[11px] tracking-[0.2em] text-faint uppercase">VOXFORGE</div>
        <div className="mt-1 text-xl font-semibold">Versión {info?.version}</div>
        <p className="mt-2 max-w-xl text-sm leading-relaxed text-muted">
          Centro de control de audio en tiempo real para Linux: mezcla tu micrófono procesado con un soundboard y lo
          publica como micrófono virtual de PipeWire. VOXFORGE no modifica la identidad de tu voz: el procesado solo
          mejora la calidad de la señal.
        </p>
      </Card>
      <Panel title="Sistema">
        <SettingRow title="Micrófono virtual" description={`Nodo PipeWire: ${info?.virtualMicNode}`}>
          <span className="text-xs text-muted">{info?.virtualMicDescription}</span>
        </SettingRow>
        <SettingRow title="PipeWire">
          <span className="font-mono text-xs">{status?.pipewireVersion ?? "—"}</span>
        </SettingRow>
        <SettingRow title="Sesión">
          <span className="text-xs text-muted">
            {info?.sessionType} · {info?.desktop}
          </span>
        </SettingRow>
      </Panel>
      <Panel title="Dependencias principales">
        {deps.map(([n, d]) => (
          <SettingRow key={n} title={n}>
            <span className="text-xs text-muted">{d}</span>
          </SettingRow>
        ))}
      </Panel>
    </>
  );
}
