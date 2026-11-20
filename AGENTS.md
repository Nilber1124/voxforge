# AGENTS.md — Contexto completo de VOXFORGE para agentes de código

> Documento de traspaso. Léelo entero antes de tocar código.
> Idioma de trabajo con el usuario: **español**. Textos de la UI en español
> (los nombres de sección del menú lateral se mantienen en inglés: Dashboard,
> Soundboard, Audio Mixer, Microphone, Profiles, Settings).

## 1. Qué es y dónde está

**VOXFORGE** es una app de escritorio Linux (Tauri 2 + Rust + React) inspirada en
las funciones de soundboard y mezcla de Voicemod, con identidad visual propia.
Mezcla el micrófono físico procesado con un soundboard y lo publica como
**micrófono virtual real de PipeWire** para Discord, OBS, juegos, etc.

| Qué | Dónde |
|---|---|
| Repositorio (fuente de verdad) | https://github.com/Nilber1124/voxforge (privado, rama `main`) |
| Copia de trabajo recomendada | clonar en `~/Documentos/Proyectos/voxforge` (`gh repo clone Nilber1124/voxforge`) |
| App instalada (usuario, sin sudo) | `~/.local/bin/voxforge` |
| Entrada de menú KDE | `~/.local/share/applications/dev.voxforge.VoxForge.desktop` |
| Iconos instalados | `~/.local/share/icons/hicolor/{scalable,128x128,512x512}/apps/voxforge.*` |
| Datos del usuario (BD + sonidos) | `~/.local/share/voxforge/` (`voxforge.db`, `sounds/`) — respeta `XDG_DATA_HOME` |
| Autostart (si se activa en la app) | `~/.config/autostart/` (plugin tauri-autostart) |

La primera versión se desarrolló en una carpeta temporal de una sesión de
Claude Code que **se borra**; no la uses. Trabaja siempre sobre un clon del repo.

## 2. Requisitos del producto (resumen del encargo original)

Funciones: soundboard, micrófono virtual, mezclador, procesado del micrófono,
perfiles, atajos globales, gestión de dispositivos.

**Restricción absoluta: NO hay cambiador de voz.** Nada de pitch, formantes,
cambio de género/personaje, IA de voz ni clonación. El procesado solo mejora la
señal (Noise Reduction, Noise Gate, Compressor).

Reglas del encargo que siguen vigentes:
- Nada simulado: cada botón hace algo real, cada medidor usa datos reales; si
  algo no está implementado, se indica en la UI.
- El frontend nunca procesa audio; Rust hace todo lo crítico.
- Hilo de audio: sin bloqueos, sin asignaciones, sin disco; cambios de
  parámetros suavizados (sin clicks).
- No tocar configuración global de PipeWire/WirePlumber, no pedir root, validar
  archivos importados, liberar recursos al salir, evitar instancias duplicadas.
- No afirmar que algo funciona sin haberlo probado. Desarrollo por fases, compilar
  y probar tras cada cambio.
- Estética: Dark Tech + Gaming Premium + Audio Studio; negro/grafito, acentos
  violeta `#8b5cf6` y cian `#22d3ee`, sin neón exagerado.

**Commits: sin línea `Co-Authored-By`** (petición explícita del usuario).

## 3. Entorno de la máquina del usuario

- CachyOS (Arch), KDE Plasma en **Wayland**, shell **fish** (los comandos con
  `&&`/heredocs de bash no siempre funcionan tal cual en fish).
- PipeWire 1.6.11, WirePlumber 0.5.19, Rust 1.100, Node 24, npm 11.
- `clippy` no está instalado en el toolchain.
- Dispositivos: auricular USB **K66** (entrada + salida, suele ser el
  predeterminado) y audio integrado del portátil (Built-in, ALC256).
- El micrófono integrado satura (pico 0 dBFS medido con `pw-record`); por eso
  existe el aviso de saturación en la UI.

## 4. Comandos

```bash
npm install
npx tauri dev                          # desarrollo
npx tauri build --no-bundle            # binario release: src-tauri/target/release/voxforge
npx tauri build --bundles deb rpm      # paquetes
cd packaging/arch && makepkg -si       # paquete Arch (requiere sudo)

cd src-tauri
cargo test --lib                       # 34 tests unitarios
cargo run --release --example e2e_pipeline   # E2E real contra PipeWire (cerrar la app antes)
cargo run --release --example engine_probe -- 8

# actualizar la instalación de usuario tras compilar
install -Dm755 src-tauri/target/release/voxforge ~/.local/bin/voxforge
```

- `VOXFORGE_START_PAGE=mixer voxforge` abre directamente una sección (útil para
  capturas de QA). Valores: dashboard, soundboard, mixer, microphone, profiles, settings.
- `XDG_DATA_HOME=/ruta/temporal voxforge` para probar con datos aislados sin
  tocar la biblioteca real del usuario.
- Capturas en KDE Wayland: `spectacle -b -n -a -o archivo.png` (ventana activa).
- **Cuidado**: `pkill -f target/release/voxforge` mata también la shell que lo
  ejecuta; usa `pkill -x voxforge`.
- Antes de `e2e_pipeline`, cierra la app: si no, hay dos nodos
  `voxforge.virtual_mic` y `pw-record --target` elige uno al azar.

## 5. Estructura

```
src/                         React 19 + TS + Tailwind 4 (Vite)
  App.tsx, main.tsx, styles.css (tokens de diseño, temas graphite/midnight)
  lib/  api.ts (invoke tipado) · store.ts (zustand + eventos) · meters.ts (bus de medidores)
        types.ts (espejo de tipos Rust) · format.ts
  components/ ui.tsx (primitivas) · meters.tsx (VU, scope, LED; rAF sin re-render)
              controls.tsx (Fader, HotkeyRecorder, Icon/ColorPicker) · layout.tsx (Sidebar,
              StatusBar, Toasts) · icons.tsx · OutputDevicePicker.tsx
  pages/ Dashboard · Soundboard · Mixer · Microphone · Profiles · Settings
  hooks/useAudio.ts (aviso de saturación, trigger de sonidos)
src-tauri/src/
  lib.rs            arranque Tauri, plugins, eventos de ventana, comandos registrados
  state.rs          AppState: orquesta motor ↔ SQLite ↔ perfiles ↔ atajos ↔ bandeja
  commands/         capa IPC fina (audio, soundboard, profiles, settings)
  audio/mod.rs      AudioEngine: fachada + supervisor con reconexión (back-off)
  audio/pw_engine.rs  hilo PipeWire: streams, registro, metadata, reconciliación
  audio/core.rs     EngineCore: DSP + voces + mezcla (sin PipeWire, testeable)
  audio/{voices,fifo,telemetry,types}.rs
  dsp/              denoise (RNNoise/nnnoiseless) · gate · compressor · limiter · util
  soundboard/       decoder (symphonia + rubato → 48 kHz estéreo) · biblioteca
  persistence/      SQLite (rusqlite, bundled) + modelos
  hotkeys.rs        portal XDG GlobalShortcuts vía zbus
  tray.rs           bandeja StatusNotifierItem (ksni 0.2), logo incrustado
src-tauri/examples/ e2e_pipeline.rs · engine_probe.rs
docs/ARCHITECTURE.md  decisiones técnicas detalladas (léelo)
packaging/          PKGBUILD + .desktop (app-id dev.voxforge.VoxForge)
```

## 6. Decisiones técnicas y trampas ya resueltas (no las reintroduzcas)

1. **Micrófono virtual = `pw_stream` OUTPUT con `media.class=Audio/Source` +
   `node.virtual=true`**, nombre `voxforge.virtual_mic`, descripción
   «VOXFORGE Virtual Microphone». `Audio/Source/Virtual` **no funciona** con
   WirePlumber 0.5.19: el nodo no recibe puertos («wrong ports»), verificado
   incluso con `pw-loopback`.
2. `node.always-process=true` en el micrófono virtual: se planifica sin
   consumidores, así soundboard/medidores/monitor funcionan siempre.
3. Todos los streams corren en el bucle principal de PipeWire (sin
   `RT_PROCESS`) y comparten `EngineCore` vía `Rc<RefCell>`. Un único stream es el
   **reloj**: micrófono virtual > monitor > captura. La captura escribe en una FIFO
   fija; el reloj consume y corrige deriva. Pasar a `RT_PROCESS` es la mejora
   pendiente más importante (requiere estructuras Send lock-free).
4. La captura usa `target.object` explícito + `node.dont-reconnect=true` y
   **nunca** apunta a nodos `voxforge.*` → imposible realimentar el micrófono
   virtual aunque sea el predeterminado del sistema.
5. Reconciliación (cada comando + cada 100 ms) crea/destruye streams según
   config y grafo: cubre hot-plug, desconexión (UI «Micrófono desconectado»,
   el virtual sigue vivo), reconexión automática y cambio de salida.
6. La mezcla de monitorización es independiente y nunca vuelve al micrófono virtual.
7. Todo a 48 kHz (RNNoise lo exige). Los sonidos se decodifican/remuestrean al
   importar, nunca durante la reproducción.
8. **Deadlock ya corregido**: en Rust, un `MutexGuard` temporal dentro de un
   literal de struct vive hasta el final de la sentencia. `bootstrap()` hacía
   `settings: self.settings.lock().clone()` y luego `self.library_usage()` (que
   bloquea el mismo mutex) → la UI se quedaba en el spinner. Toma cada lock en su
   propia sentencia `let`.
9. **ksni**: los callbacks del menú de bandeja se ejecutan dentro del lock interno
   de ksni; llamar a `handle.update()` desde ahí se autobloquea. Las acciones del
   menú se lanzan en `std::thread::spawn`.
10. Atajos globales: en Wayland solo vía portal `org.freedesktop.portal.GlobalShortcuts`.
    Una app no-Flatpak debe llamar a `org.freedesktop.host.portal.Registry.Register`
    en **la misma conexión D-Bus** → por eso se usa `zbus` directo y no `ashpd`.
    El id del atajo incluye el acelerador para que KDE acepte cambios.
11. RNNoise reduce ~50 dB el ruido real (ventilador/ambiente) pero casi nada el
    ruido blanco sintético: es su comportamiento, los tests usan ruido «marrón».
12. Crate `pipewire` 0.10 con feature `v0_3_77`; `symphonia` 0.5, `rubato` 0.16,
    `rusqlite` 0.32 (bundled), `ksni` 0.2 (necesita libdbus), `tauri` 2 con feature `image-png`.

## 7. Estado: qué está verificado

- 34 tests unitarios (DSP, mezcla, voces, FIFO, SQLite, decoder, atajos): OK.
- E2E real (`e2e_pipeline`, 9/9): voz llega al virtual; voz + soundboard
  simultáneos (sonido 44,1 kHz remuestreado); mute de mic sin afectar al
  soundboard; Noise Reduction (−30,7 → ~−80 dBFS); Gate (−80 dB en silencio, deja
  pasar voz); Compressor 4:1 (−0,9 → −14,5 dBFS); sin clipping; activar/desactivar
  el micrófono virtual; desconexión/reconexión del micrófono.
- Las 6 pantallas renderizadas con backend real (capturas), bandeja con logo.
- El usuario probó: micrófono virtual, monitorización por auriculares K66,
  desconexión/reconexión (funciona tras elegir K66 como salida en el nuevo selector).
- Paquetes .deb/.rpm generados; instalación de usuario hecha.

## 8. Pendiente / no verificado

- No probados con clics automatizados (Wayland sin herramientas de input):
  importar con diálogo, drag & drop de tarjetas, editar sonidos/tableros/categorías,
  perfiles (crear/duplicar/eliminar), cambio de buffer, mover biblioteca.
- Atajos globales en KDE (el portal muestra un diálogo de confirmación la 1.ª vez).
- Menú de la bandeja, marca de mute superpuesta, minimizar/cerrar a bandeja, autostart.
- Recuperación tras `systemctl --user restart pipewire` (implementada, no ejecutada
  para no cortar el audio del usuario).
- Mejoras sugeridas: indicador «voz detectada» vs «solo ruido» en Microphone (el
  medidor de entrada con ruido de fondo confunde); procesado con `RT_PROCESS`;
  AppImage (no se hizo porque Tauri descarga herramientas externas); backoff en
  reintentos de creación de streams que fallan (ahora reintenta cada 100 ms).

## 9. Eventos y comandos IPC (referencia rápida)

Eventos Rust → UI: `vf://meters` (30 fps), `vf://status`, `vf://devices`,
`vf://voice`, `vf://config`, `vf://hotkeys`, `vf://sound-load`, `vf://profile`, `vf://error`.

Comandos: `get_bootstrap`; audio: `set_input_device`, `set_virtual_mic`,
`set_denoise`, `set_gate`, `set_compressor`, `set_channel`, `set_monitor`,
`set_buffer_size`; soundboard: `import_sounds`, `update_sound`, `delete_sound`,
`trigger_sound`, `stop_sound`, `pause_sound`, `stop_all_sounds`, categorías y
tableros CRUD, `set_board_sounds`, `set_active_board`; perfiles: `list/activate/
create/rename/delete/set_default_profile`, `set_hotkeys`, `get_hotkey_status`,
`validate_accelerator`; ajustes: `save_settings`, `move_library`, `clean_library`,
`library_usage`, `open_folder`, `quit_app`.

Los cambios de motor se guardan en el perfil activo con debounce de 400 ms
(`state.rs`, hilo `voxforge-saver`).
