# VOXFORGE — Arquitectura y decisiones técnicas

## Visión general

```
┌──────────────────────── Interfaz (React + TS, WebView) ────────────────────────┐
│ Dashboard · Soundboard · Mixer · Microphone · Profiles · Settings              │
│  - nunca procesa audio; solo envía intenciones (invoke) y muestra eventos      │
│  - medidores: bus propio + requestAnimationFrame (sin re-render de React)      │
└───────────────▲──────────────────────────────────────────────┬─────────────────┘
        eventos │ vf://meters (30 fps), vf://status, vf://voice … │ comandos Tauri
┌───────────────┴──────────────────────────────────────────────▼─────────────────┐
│ commands/   capa IPC fina, valida entradas                                     │
│ state.rs    orquestación: motor ↔ SQLite ↔ perfiles ↔ atajos ↔ bandeja         │
│ persistence SQLite (rusqlite)   soundboard/ importación y decodificación       │
│ hotkeys.rs  portal XDG GlobalShortcuts (zbus)   tray.rs  StatusNotifierItem    │
└───────────────▲──────────────────────────────────────────────┬─────────────────┘
   atomics +    │ crossbeam (try_send)          pipewire::channel│ EngineCommand
┌───────────────┴──────────────────────────────────────────────▼─────────────────┐
│ audio/mod.rs  AudioEngine: fachada + supervisor con reconexión                 │
│ audio/pw_engine.rs  hilo PipeWire: streams, registro, reconciliación           │
│ audio/core.rs  EngineCore: DSP + voces + mezcla (sin PipeWire, testeable)      │
│ dsp/  RNNoise · Noise Gate · Compressor · limitador · suavizado                │
└────────────────────────────────────────────────────────────────────────────────┘
```

## Flujo de audio

```
Micrófono físico ─► [voxforge.capture] ─► Noise Reduction ─► Noise Gate ─► Compressor ─► FIFO ─► fader mic ─┐
Soundboard (voces polifónicas, volumen por sonido) ─────────────────────────────────────► fader SB ────────┤
                                                                                                         mezcla
                                                    fader salida ─► limitador ─► [voxforge.virtual_mic] ◄──┘
                                        (mezcla independiente) mic? + SB? ─► fader monitor ─► limitador ─► [voxforge.monitor] ─► auriculares
```

La mezcla de monitorización se calcula en paralelo y **nunca** se suma a la del micrófono virtual, por lo
que monitorizar no puede introducir audio ni bucles en lo que reciben otras aplicaciones.

## Micrófono virtual (decisión clave)

* Se crea con `pw_stream` en dirección **output** y `media.class = Audio/Source`, `node.virtual = true`,
  `node.name = voxforge.virtual_mic`. PipeWire lo publica como fuente normal: aparece en `pactl list
  sources`, pavucontrol, Discord, OBS, navegadores, etc.
* **Hallazgo verificado**: con WirePlumber 0.5.19 / PipeWire 1.6.11 un nodo `Audio/Source/Virtual`
  (incluso creado con `pw-loopback`) no recibe puertos y los enlaces fallan con *"wrong ports"*. Por eso
  se usa `Audio/Source` + `node.virtual=true`.
* `node.always-process = true`: el nodo se planifica aunque ninguna app lo use, así el soundboard,
  los medidores y la monitorización siguen funcionando.
* Vive mientras VOXFORGE está abierto; se elimina al salir (probado) o al desactivarlo.
* No se modifica ningún archivo de configuración de PipeWire/WirePlumber ni se requiere root.

## Reloj y sincronización entre streams

Los tres streams se ejecutan en el mismo hilo del bucle de PipeWire (sin `RT_PROCESS`), por lo que el
`EngineCore` se comparte con `Rc<RefCell>` sin locks. Un único stream actúa como **reloj** de la mezcla:
micrófono virtual > monitorización > captura. La captura escribe en una FIFO de tamaño fijo; el reloj la
consume y limita la latencia acumulada (descarta el exceso por deriva de reloj, rellena con silencio si
falta y lo contabiliza como *underrun*).

Reglas del hilo de audio respetadas: sin asignaciones (buffers prereservados), sin disco, sin bloqueos
(`try_borrow_mut`, `try_send`, atómicos), parámetros con suavizado por muestra (sin clicks).

**Limitación**: al no usar `RT_PROCESS`, el procesado corre en el bucle principal de PipeWire del cliente
y no en el hilo de datos de tiempo real. En pruebas no hubo underruns a 512 muestras; con buffers de
128 en equipos cargados podría haber cortes. Pasar a `RT_PROCESS` exigiría estructuras `Send` lock-free
entre streams (siguiente mejora natural).

## Procesamiento (sin cambiador de voz)

| Procesador | Implementación | Notas |
|---|---|---|
| Noise Reduction | RNNoise (`nnnoiseless`, red neuronal) | tramas de 480 muestras, +10 ms constantes; mezcla seca/procesada = intensidad. Muy eficaz con ruido real (ventilador, ambiente: −48 dB en pruebas); apenas actúa sobre ruido blanco sintético, que es su comportamiento conocido. |
| Noise Gate | propio | envolvente de pico, histéresis 4 dB, attack/hold/release lineales, rango −80 dB |
| Compressor | propio, feed-forward en dB, rodilla suave 6 dB | attack/release sobre la reducción, makeup suavizado, medidor de reducción |
| Limitador | saturación suave > −1,4 dBFS | la salida nunca supera 0 dBFS |

No existe ningún procesado de tono, formantes ni transformación de identidad.

## Frecuencia de muestreo

Todo el motor trabaja a 48 kHz (frecuencia de RNNoise y por defecto de PipeWire). Los adaptadores de
PipeWire convierten formato/frecuencia de los dispositivos. Los sonidos importados se decodifican
(symphonia) y remuestrean (rubato, FFT) a 48 kHz estéreo **al importarlos**, nunca durante la reproducción.

## Dispositivos y recuperación

* El registro de PipeWire se observa en vivo: altas/bajas de fuentes y salidas, cambios de dispositivo
  predeterminado (metadata `default`) y enlaces (para mostrar qué apps usan el micrófono virtual).
* Una función de **reconciliación** (en cada comando y cada 100 ms) compara configuración y grafo y
  crea/destruye streams: cubre cambios del usuario, desconexión (se marca *micrófono desconectado*,
  el micrófono virtual sigue activo) y reconexión automática.
* La captura usa `node.dont-reconnect` y nunca puede apuntar a un nodo `voxforge.*` → imposible
  realimentar el micrófono virtual aunque el usuario lo ponga como predeterminado del sistema.
* Si PipeWire se cae o reinicia, el supervisor reintenta con back-off (0,5 → 5 s) y restaura
  configuración y sonidos.

## Atajos globales

En Wayland ninguna app puede capturar el teclado global; el estándar es el portal
`org.freedesktop.portal.GlobalShortcuts` (KDE ≥ 5.27, GNOME ≥ 48, Hyprland). Se habla D-Bus con `zbus`
directamente porque una app no empaquetada en Flatpak debe registrarse con
`org.freedesktop.host.portal.Registry.Register` **en la misma conexión** (ashpd no lo permite).
El escritorio puede pedir confirmación la primera vez. Conflictos internos se detectan antes de enviar.

## Persistencia

SQLite en `~/.local/share/voxforge/voxforge.db` (`XDG_DATA_HOME`), migraciones con `user_version`.
Tablas: `settings`, `sounds`, `categories`, `boards`, `board_sounds`, `profiles` (configuración en JSON
tolerante a versiones). Los cambios del motor se guardan en el perfil activo con *debounce* de 400 ms.
Los audios se copian a `~/.local/share/voxforge/sounds` con nombres UUID (sin rutas del usuario).

## Seguridad

Sin root; sin tocar configuración global; validación de extensión, tamaño (≤ 100 MB), duración
(≤ 15 min) y decodificación completa antes de copiar; nombres de archivo internos sin *path traversal*;
instancia única (plugin single-instance); CSP restrictiva sin recursos remotos (fuentes empaquetadas).
