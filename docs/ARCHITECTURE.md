# Arquitectura de Ainsuca

## Principio rector

**Un solo cerebro en Rust, múltiples clientes ligeros.** Toda la lógica de audio, indexación, metadatos, Moodbar, cola, ReplayGain y futuros protocolos reside en `core/` sin depender de ningún framework de UI.

```text
core/ainsuca-library   ──┐
core/ainsuca-audio     ──┼──► apps/ainsuca-cli          (CLI + TUI Ratatui)
core/ainsuca-queue     ──┤
core/ainsuca-online    ──┘
                          ├──► apps/ainsuca-desktop     (App nativa Obsidian Glass — Iced 0.14 + wgpu/tiny-skia)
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
- **Persistencia (`db.rs`):** SQLite (`rusqlite` `bundled`, modo WAL) con tablas `tracks`, `tracks_fts` (FTS5), `playlists` / `playlist_tracks` (CRUD completo, reorden y reemplazo transaccional), `saved_lyrics` (letras editadas/elegidas y `offset_ms` offline) y `app_settings` (preferencias de apariencia y rutas).
- **Playlists e inteligencia local (`playlists.rs`):** importación `.m3u`/`.m3u8`/`.pls`, exportación `#EXTM3U` (`.m3u8`) y `suggest_playlists` determinista (reproducciones, lossless, redescubrimiento variado por artista, décadas, géneros principales y perfil cromático Moodbar).

### 2. `ainsuca-audio`
- **Decodificador local (`decoder.rs`):** `Symphonia 0.6.1` con entrega de PCM `f32` entrelazado, información exacta de flujo (`StreamInfo`), búsqueda temporal (`seek_to_ms`) y manejo de EOF `Ok(None)` de 0.6.
- **Decodificador de red (`stream.rs`):** `FfmpegStreamReader` decodifica HTTP/HTTPS, Icecast/SHOUTcast, AAC+, MP3, OGG, FLAC y HLS hacia PCM `f32le` 48 kHz estéreo, pasando por el mismo `PipeWireCatSink` y `GraphicEq` de 10 bandas. Soporta `Referer` y `User-Agent` personalizados (p. ej. MusicMP3 y HearThis.at) y reconexión automática en emisoras en vivo.
- **Visualizador en tiempo real (`visualizer.rs`):** `SpectrumAnalyzer` (banco Goertzel de 32 bandas logarítmicas + ventana Hann + suavizado exponencial + 96 puntos de osciloscopio y pico) publicado en `PlaybackSnapshot.visualizer`.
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

### 4. `ainsuca-online`
- Cliente HTTP ligero (`ureq 3.6` configurado explícitamente con `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier` usando OpenSSL y el almacén de certificados del sistema / `SSL_CERT_FILE`).
- **`radio.rs`:** Radio Browser API (con *fallback* de mirrors `de1`/`at1`/`fi1`/`all` y reporte agregado de errores: Colombia, Top Mundial, Rock, Electrónica, Jazz, Salsa, Ambient, Clásica y búsqueda) + SomaFM (`channels.json` + streams Icecast 128k MP3).
- **`musicmp3.rs`:** Fuente principal de Streaming (`genres.html`, `new_albums.html`, géneros, búsqueda de canciones/álbumes y extracción de pistas `rel` hacia `listen.musicmp3.ru` con headers compatibles). Parsea cada `<meta ... itemprop="...">` de forma aislada (`extract_meta_content`) y sanitiza etiquetas HTML para evitar filtraciones de atributos entre `url`, `duration`, `inAlbum` y `byArtist`.
- **`streaming.rs`:** Audius (tendencias/géneros/búsqueda), HearThis.at (sets populares/búsqueda) y Archive.org (`netlabels`, conciertos `etree`, `En español` + carga de pistas MP3 por álbum).
- **`lyrics.rs`:** Cliente **LRCLIB** en cascada (`get` exacto → `search` campos → `search` q → `search` título), búsqueda de múltiples candidatos (`fetch_lrclib_candidates`), priorización por coincidencia de artista, parser/serializador LRC (`parse_lrc` / `format_lrc`) e hidratación de letras editadas localmente (`lyrics_from_raw_text`).
- **`metadata.rs`:** Enriquecimiento multimedia sin API keys (`fetch_rich_media_info` + `fetch_discovery_suggestions`): fotos de alta resolución, artistas relacionados, álbumes y top tracks vía **Deezer** (`picture_xl`, `cover_xl`, `/related`, `/albums`, `/top`) y biografía/reseña vía **Wikipedia ES → EN**.
- **`http.rs`:** además de `get_json` / `download_bytes`, expone `download_file_with_headers` (`.part` temporal + renombrado atómico respetando `Referer` y `User-Agent`).

### 5. `apps/ainsuca-desktop` (App nativa Obsidian Glass — `iced 0.14`)
- Estética **Ainsuca Obsidian** editorial y tonal (sin bordes ni cápsulas recargadas): negro cálido `#0A0907`, halos radiales suaves de 48 capas (`ObsidianBackdrop`), elevación tonal sutil, dock flotante (`86px`), botones crema `#F7F4EF` y acentos ámbar/esmeralda/coral.
- **Módulos de UI:** `settings.rs` (`UiSettings` persistido en `app_settings`), `theme.rs` (paletas dinámicas vía `RwLock<ThemeState>`), `lyrics_layout.rs` (simulación de *word-wrapping* real por ancho de carácter/panel y pausa temporal de scroll manual), `ui_types.rs` (filtros/ordenamientos y sanitización de rutas), `panels.rs` (Cola/Playlists/Sugeridas, Apariencia, Descubrimiento, modales de Descarga y selector de Playlist).
- **Diseño adaptable (`responsive`):** `min_size` `360×600`; en ancho `< 700 px` mantiene la **navegación fija superior** y el **reproductor con `MoodbarSeekBar` fijo inferior en todas las vistas** (incluida `NowPlaying`).
- **Escenario `NowPlaying`:** fondo ambiental difuminado a pantalla completa del artista o portada (`~/.cache/ainsuca/backdrops/`, Gaussian blur `16.0` + scrim cálido Obsidian), selector `Portada`, `Visuales` (`AudioVisualizer` en Canvas impulsado por PCM real), `Letras` (tipografía abierta sin bordes, auto-scroll automático vía `operation::scroll_to`, búsqueda manual LRCLIB, editor inline `text_editor` con botón `Marcar` para estampar tiempos, ajuste de `Sync` y persistencia offline en `saved_lyrics`) y panel desplegable `Info` (`Deezer` + `Wikipedia`).
- **Íconos (`icons.rs`):** kit completo de SVG vectoriales embebidos (cero dependencia de glifos de fuente).
- **Portadas y fondos (`covers.rs`):** pool de 3 hilos para extraer carátulas locales (`extract_cover_bytes`), descargar portadas/fotos remotas (`~/.cache/ainsuca/covers/`) y generar fondos difuminados ambientales (`~/.cache/ainsuca/backdrops/`).
- **Widgets `Canvas` (`widgets.rs`):** `AinsucaLogo`, `ObsidianBackdrop`, `AudioVisualizer`, `PlaceholderCover` y **`MoodbarSeekBar`** (24-bit clicable/arrastrable en local; onda animada `EN VIVO` en radio).
- **Scroll continuo:** sin botones de página ni tope de 400 pistas; carga progresiva automática al acercarse al 80% del scroll.
- **Vistas:** `Inicio` (Bento), `NowPlaying`, `Álbumes`, `Canciones`, `Artistas`, `Radio`, `Streaming`, `Cola`, `EQ`, `Duplicados` y `Ajustes`.

### 6. `apps/ainsuca-cli` (CLI + TUI `ratatui`)
- Comandos: `scan`, `stats`, `search`, `artists`, `duplicates`, `replaygain` (lote paralelo con `std::thread::scope` y guardado en SQLite cada 25 pistas), `mood`, `loudness`, `play` (`--replaygain`, `--eq`, `--shuffle`) y `tui`.
- **`tui.rs` (`ratatui 0.30` + `crossterm 0.29`):** vistas `Biblioteca`, `Cola` y `EQ` (5 presets), búsqueda FTS5 en vivo, *guard* `Drop` de restauración de terminal y barra de progreso cromática real de **24 bits** construida desde los `.mood` (color pleno reproducido, cursor blanco, futuro atenuado al 38%).

## Seguridad e higiene de licencias

- Evita dependencias GPL obligatorias en el núcleo (`Symphonia` MPL-2.0, `Lofty` MIT/Apache-2.0, `ebur128` MIT, `rusqlite` MIT).
- Cero telemetría, cero red en Fase 0.
- La licencia final de Ainsuca permanece marcada como *por definir* antes de publicar el repositorio.
