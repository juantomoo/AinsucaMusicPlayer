# Arquitectura de Ainsuca

## Principio rector

**Un solo cerebro en Rust, múltiples clientes ligeros.** Toda la lógica de audio, indexación, metadatos, Moodbar, cola, ReplayGain y futuros protocolos reside en `core/` sin depender de ningún framework de UI.

```text
core/ainsuca-library   ──┐
core/ainsuca-audio     ──┼──► apps/ainsuca-cli          (Fase 0 — verificación real)
core/ainsuca-queue     ──┘
                          ├──► apps/ainsuca-desktop     (App nativa de escritorio — Iced 0.14 + wgpu/tiny-skia)
                          ├──► flutter_rust_bridge v2   (Android / expansión multiplataforma)
                          ├──► UniFFI                   (Fase 4 — tvOS / extensiones nativas)
                          └──► WASM / playerd HTTP+WS   (Fase 3–5 — Web/PWA, Tizen, webOS, Roku)
```

## Módulos Fase 0

### 1. `ainsuca-library`
- **Escáner incremental (`scanner.rs`):** Recorrido recursivo con `walkdir` sobre extensiones soportadas (`mp3`, `flac`, `wav`, `ogg`, `opus`, `m4a`, `aac`, `alac`, `aiff`, `wv`, `mpc`). Salta archivos sin cambios comparando `(file_size, mtime_secs)`.
- **Metadatos (`lofty 0.26`):** Lee título, artista, álbum, álbum artista, género, año, número de pista/disco, duración, bitrate, sample rate, canales, detección de carátula embebida y etiquetas ReplayGain (`REPLAYGAIN_TRACK_GAIN`, `REPLAYGAIN_TRACK_PEAK`, `REPLAYGAIN_ALBUM_GAIN`, `REPLAYGAIN_ALBUM_PEAK`). Si faltan tags, infiere `Artista - Título` desde el nombre de archivo.
- **Portadas externas:** Prioriza `cover.*`, `folder.*`, `front.*`, `album.*` en la carpeta de la pista o una única imagen `.jpg`/`.png`/`.webp` presente en ese directorio.
- **Moodbar (`moodbar.rs`):** Soporta el formato estándar de 3.000 bytes (1.000 muestras `RGB` de 8 bits). Busca `.{stem}.mood` (convención Amarok/Strawberry/Clementine) o `{stem}.mood` junto al audio, con *fallback* insensible a mayúsculas. Permite renderizar barras truecolor ANSI en terminal o exportar los 1.000 puntos RGB como JSON/downsampling para UI.
- **Detector de duplicados (`duplicates.rs`):** Solo lectura. Agrupa por `(artista normalizado, título normalizado)` (sin tildes ni puntuación) y proximidad de duración (`±2,5 s`). Puntúa cada copia (lossless > bitrate > `.mood` > portada > tamaño) para recomendar cuál conservar y calcular el espacio recuperable.
- **Persistencia (`db.rs`):** SQLite (`rusqlite` `bundled`, modo WAL) con tabla `tracks`, tabla virtual `tracks_fts` (FTS5 sincronizado por triggers sobre título, artista, álbum, género y ruta), tablas `playlists` / `playlist_tracks`, `play_count`, actualización masiva transaccional de ReplayGain (`COALESCE` en upsert para no perder mediciones al re-escanear) y exportación ordenada para UI.

### 2. `ainsuca-audio`
- **Decodificador (`decoder.rs`):** `Symphonia 0.6.1` con entrega de PCM `f32` entrelazado, información exacta de flujo (`StreamInfo`), búsqueda temporal (`seek_to_ms`) y manejo de EOF `Ok(None)` de 0.6.
- **DSP (`dsp.rs`):**
  - Ecualizador gráfico/paramétrico de **10 bandas Biquad** (RBJ Cookbook: 31, 62, 125, 250, 500, 1k, 2k, 4k, 8k, 16k Hz) con bypass automático cuando está plano y *soft-clip* preventivo (`tanh`).
  - Multiplicador **ReplayGain 2.0** con protección contra *clipping* (`min(gain, 1.0 / peak)`).
  - Analizador **EBU R128** (`ebur128` puro Rust): sonoridad integrada (LUFS), rango dinámico (LRA) y *true peak* (dBTP), calculando el ajuste ReplayGain respecto a `-18.0 LUFS`.
- **Salidas de audio (`sink.rs`):**
  - Trait `AudioSink` agnóstico del SO.
  - `NullSink` para tests automatizados, CI y benchmarks sin hardware.
  - `PipeWireCatSink` (`pw-cat --playback --raw --format f32`) para reproducción inmediata en Fedora Linux sin dependencias `-devel`.
  - *Seams preparados para siguiente etapa:* `CpalSink` (PipeWire/ALSA/WASAPI/CoreAudio) y `OboeSink` (Android AAudio/OpenSL ES).
- **Motor (`engine.rs`):** Hilo dedicado de audio con `PlayItem` (ruta + ReplayGain por pista), comandos `Play`, `PlayNow`, `SetUpcoming`, `Pause`, `Resume`, `Stop`, `SeekMs`, `SetVolume`, `SetReplayGainEnabled`, `SetPreampDb`, `SetEqGains`, `Next` y `Shutdown`. Pre-abre la siguiente pista (Dual-Deck ligero) en los últimos 3 s y expone contadores `auto_transitions` / `eos_events` para mantener sincronizada `ainsuca-queue`.

### 3. `ainsuca-queue`
- Cola ordenada con `PlayNext`, `Push`, `Remove`, `Move`, `JumpTo`, `Clear`.
- Modos de repetición: `Off`, `All`, `One`.
- **Shuffle** Fisher-Yates determinista (inyectable por semilla para tests reproducibles), preservando la pista actual en primera posición del orden mezclado.
- Historial acotado y pila **Undo / Redo** de mutaciones de cola.

### 4. `apps/ainsuca-desktop` (App nativa `iced 0.14`)
- Interfaz **Obsidian Glass** 100% Rust puro con Wayland/X11 (`wgpu` + `tiny-skia` + `cosmic-text`), sin depender de GTK/WebKit.
- **Portadas (`covers.rs`):** extrae portadas embebidas o externas vía `ainsuca-library::extract_cover_bytes`, genera miniaturas `220×220` con `image 0.25` en `~/.cache/ainsuca/covers/` desde un hilo dedicado.
- **Widgets `Canvas` (`widgets.rs`):** emblema vectorial `AinsucaLogo`, `PlaceholderCover` y **`MoodbarSeekBar`** cromática de 24 bits interactiva (clic y arrastre para buscar posición).
- **Vistas:** `Álbumes` (grilla con paginación y detalle), `Canciones`, `Artistas` (maestro-detalle), `Cola`, `Ecualizador` (10 bandas + 5 presets + ReplayGain 2.0 + preamp), `Duplicados` (solo lectura) y `Biblioteca` (escaneo y lote EBU R128 cancelable con guardado incremental cada 25 pistas).

### 5. `apps/ainsuca-cli` (CLI + TUI `ratatui`)
- Comandos: `scan`, `stats`, `search`, `artists`, `duplicates`, `replaygain` (lote paralelo con `std::thread::scope` y guardado en SQLite cada 25 pistas), `mood`, `loudness`, `play` (`--replaygain`, `--eq`, `--shuffle`) y `tui`.
- **`tui.rs` (`ratatui 0.30` + `crossterm 0.29`):** vistas `Biblioteca`, `Cola` y `EQ` (5 presets), búsqueda FTS5 en vivo, *guard* `Drop` de restauración de terminal y barra de progreso cromática real de **24 bits** construida desde los `.mood` (color pleno reproducido, cursor blanco, futuro atenuado al 38%).

## Seguridad e higiene de licencias

- Evita dependencias GPL obligatorias en el núcleo (`Symphonia` MPL-2.0, `Lofty` MIT/Apache-2.0, `ebur128` MIT, `rusqlite` MIT).
- Cero telemetría, cero red en Fase 0.
- La licencia final de Ainsuca permanece marcada como *por definir* antes de publicar el repositorio.
