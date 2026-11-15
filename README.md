# VOXFORGE

Centro de control de audio en tiempo real para Linux. Mezcla tu micrófono —limpio con reducción de
ruido, noise gate y compresor— con un soundboard, y lo publica como **micrófono virtual de PipeWire**
para Discord, OBS, juegos y videollamadas.

> VOXFORGE no incluye cambiador de voz: el procesado solo mejora la calidad de la señal.

## Requisitos del sistema

| Necesario para | Paquete (Arch/CachyOS) | Debian/Ubuntu | Fedora |
|---|---|---|---|
| Motor de audio | `pipewire`, `wireplumber` | `pipewire`, `wireplumber` | `pipewire`, `wireplumber` |
| Ventana (Tauri) | `webkit2gtk-4.1`, `gtk3` | `libwebkit2gtk-4.1-0` | `webkit2gtk4.1` |
| Atajos globales | `xdg-desktop-portal` + backend de tu escritorio (`-kde`, `-gnome`, `-hyprland`) | ídem | ídem |
| Bandeja | panel con StatusNotifierItem (KDE nativo; GNOME necesita la extensión AppIndicator) | | |

Para compilar además: `rust` (≥ 1.80), `nodejs` + `npm`, `clang` (bindings de PipeWire), `pkgconf` y las
cabeceras de PipeWire (incluidas en `pipewire` en Arch; `libpipewire-0.3-dev` en Debian).

PipeWire ≥ 0.3.77 (probado con PipeWire 1.6.11 y WirePlumber 0.5.19 en CachyOS, KDE Plasma Wayland).

## Compilar y ejecutar

```bash
npm install
npx tauri dev            # desarrollo con recarga en caliente
npx tauri build          # binario + paquetes .deb y .rpm en src-tauri/target/release/bundle
```

En Arch/CachyOS: `cd packaging/arch && makepkg -si`.

## Uso rápido

1. Abre VOXFORGE: el **micrófono virtual** queda activo (panel inferior izquierdo).
2. En Discord/OBS/juego elige como micrófono **«VOXFORGE Virtual Microphone»**.
3. *Microphone*: elige tu micrófono y ajusta Noise Reduction, Noise Gate y Compressor.
4. *Soundboard*: importa MP3/WAV/OGG/FLAC; clic para reproducir, clic de nuevo para detener.
5. *Audio Mixer*: volumen y mute de voz, soundboard, monitorización y salida virtual.

## Pruebas

```bash
cd src-tauri
cargo test --lib                                      # 34 tests: DSP, mezcla, voces, FIFO, SQLite, decodificador, atajos
cargo run --release --example e2e_pipeline            # prueba real contra PipeWire (cierra antes la app)
cargo run --release --example engine_probe -- 8       # motor sin interfaz + tono por el micrófono virtual
```

`e2e_pipeline` crea un dispositivo de prueba temporal con `pw-loopback`, inyecta señales conocidas como si
fueran el micrófono y graba `voxforge.virtual_mic` con `pw-record` (una app externa) para comprobar:
paso de voz, voz + soundboard simultáneos, mute independiente, reducción de ruido, gate, compresor,
ausencia de clipping, activación/desactivación del micrófono virtual y desconexión/reconexión del micrófono.

Opción de QA: `VOXFORGE_START_PAGE=mixer voxforge` abre directamente una sección.

## Datos

* Base de datos y biblioteca: `~/.local/share/voxforge/` (respeta `XDG_DATA_HOME`).
* Inicio automático: `~/.config/autostart/` (solo si lo activas).

Arquitectura y decisiones técnicas: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
