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
- **Escáner incremental (`scanner.rs`):** Recorrido recursivo con `walkdir` sobre extensiones soportadas (`mp3`, `flac`, `wav`, `ogg`, `opus`, `m4a`, `aac`, `alac`, `aiff`, `wv`, `mpc`). Salta archivos sin cambios comparando `(file_size, mtime_secs)`. `prune_missing` compara rutas con `Path::starts_with(root)` (límite de componente) y `build_dir_index` conserva portadas externas al escanear una carpeta de álbum única.
- **Metadatos (`lofty 0.26`):** Lee título, artista, álbum, álbum artista, género, año, número de pista/disco, duración, bitrate, sample rate, canales, detección de carátula embebida y etiquetas ReplayGain (`REPLAYGAIN_TRACK_GAIN`, `REPLAYGAIN_TRACK_PEAK`, `REPLAYGAIN_ALBUM_GAIN`, `REPLAYGAIN_ALBUM_PEAK`). Si faltan tags, infiere `Artista - Título` desde el nombre de archivo.
- **Portadas externas:** Prioriza `cover.*`, `folder.*`, `front.*`, `album.*` en la carpeta de la pista o una única imagen `.jpg`/`.png`/`.webp` presente en ese directorio.
- **Moodbar (`moodbar.rs`):** Soporta el formato estándar de 3.000 bytes (1.000 muestras `RGB` de 8 bits). Busca `.{stem}.mood` (convención Amarok/Strawberry/Clementine) o `{stem}.mood` junto al audio, con *fallback* insensible a mayúsculas. Permite renderizar barras truecolor ANSI en terminal o exportar los 1.000 puntos RGB como JSON/downsampling para UI.
- **Detector de duplicados (`duplicates.rs`):** Solo lectura. Agrupa por `(artista normalizado, título normalizado)` (sin tildes ni puntuación) y proximidad de duración (`±2,5 s`). Puntúa cada copia (lossless > bitrate > `.mood` > portada > tamaño) para recomendar cuál conservar y calcular el espacio recuperable.
- **Persistencia (`db.rs`):** SQLite (`rusqlite` `bundled`, modo WAL, `busy_timeout = 5s`) con tablas `tracks`, `tracks_fts` (FTS5), `playlists` (incluye `party_mode`) / `playlist_tracks` (índice único `(playlist_id, track_id)`), `track_reactions`, `playback_events` (tope 20.000), `saved_lyrics` y `app_settings` (`paths.music_dirs`, apariencia, `skip_on_dislike`, `party_mode_mix`, `session.queue`). Incluye `make_track_uid`, `export_taste`/`import_taste`, `delete_tracks_under_root` y `delete_tracks_outside_roots`.
- **Inteligencia de gustos (`taste.rs`) y enriquecimiento (`enrich.rs`):** perfil local con decaimiento temporal (`90d`), Moodbar, franja horaria, exclusión dura de `No me gusta` salvo `party_mode = true`, `suggest_smart_mixes` y escritura opcional de tags/portadas con `lofty 0.26` (sin sobrescribir salvo petición explícita).
- **Playlists e inteligencia local (`playlists.rs`):** importación `.m3u`/`.m3u8`/`.pls`/`.json` (límite 10 MiB, cruce `.pls` por índice numérico), exportación `#EXTM3U` (`.m3u8`) atómica con sanitización CRLF y `suggest_playlists` determinista.

### 2. `ainsuca-audio`
- **Decodificador local (`decoder.rs`):** `Symphonia 0.6.1` con entrega de PCM `f32` entrelazado, información exacta de flujo (`StreamInfo`), búsqueda temporal exacta (`time_base.calc_time(seeked.actual_ts)`), límite de `128` errores consecutivos y manejo de EOF `Ok(None)` de 0.6.
- **Decodificador de red (`stream.rs`):** `FfmpegStreamReader` valida esquema `http(s)` y caracteres de control, sanitiza cabeceras CRLF, aplica `-rw_timeout 12000000`, conserva alineación estéreo `f32` con buffer residual y decodifica HTTP/HTTPS, Icecast/SHOUTcast, AAC+, MP3, OGG, FLAC y HLS hacia PCM `f32le` 48 kHz estéreo, pasando por el mismo `PipeWireCatSink` y `GraphicEq` de 10 bandas.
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
- Cliente HTTP ligero (`ureq 3.6` con pools globales `OnceLock` de `NativeTls` + `RootCerts::PlatformVerifier`), límites seguros (`8 MiB` JSON / `4 MiB` texto), validación `is_http_url`, sanitización CRLF y decodificación de entidades HTML nombradas y numéricas.
- **`radio.rs`:** Radio Browser API (con *fallback* de mirrors `de1`/`at1`/`fi1`/`all` y reporte agregado de errores: Colombia, Top Mundial, Rock, Electrónica, Jazz, Salsa, Ambient, Clásica y búsqueda) + SomaFM (`channels.json` + streams Icecast 128k MP3 con `url_encode` y validación de artwork).
- **`musicmp3.rs`:** Fuente principal de Streaming (`genres.html`, `new_albums.html`, géneros, búsqueda de canciones/álbumes y extracción de pistas `rel` hacia `listen.musicmp3.ru` con headers compatibles, `upgrade_cover` HTTPS, verificación UTF-8 segura en `check_html_usable` y restricción de host `musicmp3.ru`). Parsea cada `<meta ... itemprop="...">` de forma aislada (`extract_meta_content`) y sanitiza etiquetas HTML.
- **`streaming.rs`:** Audius (tendencias/géneros/búsqueda), HearThis.at (sets populares/búsqueda, validación URL) y Archive.org (`netlabels`, conciertos `etree`, `En español`, escape Lucene + pistas `.mp3`/`.flac`/`.ogg`/`.opus`/`.m4a`).
- **`lyrics.rs`:** Cliente **LRCLIB** en cascada (`get` exacto → `search` campos → `search` q → `search` título), `fetch_lrclib_lyrics_with_duration`, búsqueda de múltiples candidatos (`fetch_lrclib_candidates`), limpieza selectiva de metadatos en paréntesis, priorización por coincidencia de artista y proximidad de duración, parser/serializador LRC (`parse_lrc` / `format_lrc`) e hidratación de letras editadas localmente (`lyrics_from_raw_text`).
- **`metadata.rs`, `deezer.rs`, `musicbrainz.rs`, `soundcloud.rs`, `resolver.rs`, `plugins.rs` y `ytmusic.rs`:** catálogo universal Deezer (charts, búsqueda, artista/discografía/relacionados, álbum, playlists públicas), Wikipedia ES → EN, MusicBrainz (`1.1 s` rate-limit) + Cover Art Archive + iTunes `1200×1200`, SoundCloud APIv2, resolución en cascada (`AudioResolver`: MusicMP3 ★ → SoundCloud → Audius → HearThis → `yt-dlp` opcional), registro de plugins modulares JSON (`~/.config/ainsuca/plugins/`) y módulo opcional `ytmusic.rs` (InnerTube `WEB_REMIX` sin Python + binario `yt-dlp` del sistema en Linux; no incluido en APK Android).
- **`http.rs`:** además de `get_json` / `download_bytes`, expone `download_file_with_headers` (rechazo de respuestas no-audio, inferencia real de extensión, `.part` único por PID/secuencia y renombrado atómico sin sobrescritura).

### 5. `apps/ainsuca-desktop` (App nativa Obsidian Glass — `iced 0.14`)
- Estética **Ainsuca Obsidian** editorial y tonal (sin bordes ni cápsulas recargadas): negro cálido `#0A0907`, halos radiales suaves de 48 capas (`ObsidianBackdrop`), elevación tonal sutil, dock flotante (`86px`), botones crema `#F7F4EF` y acentos ámbar/esmeralda/coral.
- **Módulos de UI:** `settings.rs` (`UiSettings` persistido en `app_settings`, incluye `ui.lang`), `i18n.rs` + `locales/{es,en,pt}.json` (detección automática del sistema y paridad verificada por tests), `theme.rs` (paletas dinámicas vía `RwLock<ThemeState>` y `tooltip_box_style`), `lyrics_layout.rs` (simulación de *word-wrapping* real por ancho de carácter/panel y pausa temporal de scroll manual), `ui_types.rs` (filtros/ordenamientos y sanitización de rutas), `panels.rs` (Cola/Playlists/Sugeridas, Idioma y Apariencia, Descubrimiento, modales de Descarga y selector de Playlist), `widgets.rs` (incluye `tip(...)` para tooltips nativos) y `devtools.rs` (snapshot, captura PNG nativa, `resize`, `set_theme`, `ui_action`, `ui_logs`).
- **Diseño adaptable (`responsive`):** `min_size` `360×600`; en ancho `< 700 px` mantiene la **navegación fija superior** y el **reproductor inferior de 3 filas (~35% más grande)** con `MoodbarSeekBar` de `20 px` y `Play` de `46×46 px` fijos en todas las vistas (incluida `NowPlaying`).
- **Escenario `NowPlaying`:** fondo ambiental difuminado a pantalla completa del artista o portada (`~/.cache/ainsuca/backdrops/`, Gaussian blur `16.0` + scrim cálido Obsidian), selector `Portada`, `Visuales` (`AudioVisualizer` en Canvas impulsado por PCM real), `Letras` (tipografía abierta sin bordes, auto-scroll automático vía `operation::scroll_to`, búsqueda manual LRCLIB, editor inline `text_editor` con botón `Marcar` para estampar tiempos, ajuste de `Sync` y persistencia offline en `saved_lyrics`) y panel desplegable `Info` (`Deezer` + `Wikipedia`).
- **Íconos (`icons.rs`):** kit completo de SVG vectoriales embebidos cacheados con `OnceLock` (cero realojamiento por frame ni dependencia de glifos de fuente).
- **Portadas y fondos (`covers.rs`):** pools separados (2 hilos locales + 2 hilos remotos) con caché LRU acotada (`360` entradas), reintento tras `30s` en fallos transitorios y validación de tamaño mínimo en caché (`~/.cache/ainsuca/covers/` y `~/.cache/ainsuca/backdrops/`).
- **Widgets `Canvas` (`widgets.rs`):** `AinsucaLogo`, `ObsidianBackdrop`, `AudioVisualizer`, `PlaceholderCover` y **`MoodbarSeekBar`** (24-bit clicable/arrastrable en local; onda animada `EN VIVO` en radio).
- **Scroll continuo:** sin botones de página ni tope de 400 pistas; carga progresiva automática al acercarse al 80% del scroll.
- **Integración de escritorio y automatización (`mpris.rs`, `ipc.rs`):**
  - **MPRIS2 D-Bus (`zbus 5`):** registra `org.mpris.MediaPlayer2.ainsuca` (`/org/mpris/MediaPlayer2`) con `Identity = "Ainsuca"`, `DesktopEntry = "ainsuca"`, `PlaybackStatus`, `LoopStatus`, `Shuffle`, `Volume`, `Position`, `Metadata` (`mpris:trackid`, `mpris:length`, `xesam:title`, `xesam:artist`, `xesam:album`, `mpris:artUrl` con `file://` de miniatura en caché o URL remota `https://`), señal `Seeked` y métodos `Play`/`Pause`/`PlayPause`/`Stop`/`Next`/`Previous`/`Seek`/`SetPosition`/`OpenUri`/`Raise`/`Quit`.
  - **Socket IPC local (`$XDG_RUNTIME_DIR/ainsuca.sock`, modo `0600`):** protocolo JSON-lines (`{"cmd":"...","args":{...}}` → `{"ok":true,"data":{...}}`) consumido por `ainsuca` CLI, scripts externos y agentes de IA.
- **Vistas:** `Inicio` (Bento), `NowPlaying`, `Álbumes`, `Canciones`, `Artistas`, `Radio`, `Streaming`, `Cola`, `EQ`, `Duplicados` y `Ajustes`.

### 6. `apps/ainsuca-cli` (CLI para agentes IA + TUI `ratatui`)
- **Flags globales:** `--db <RUTA>`, `--socket <RUTA>` y `--json` (salida JSON estructurada en todos los subcomandos).
- **Subcomandos locales/biblioteca:** `scan`, `stats`, `search`, `albums`, `tracks`, `artists`, `duplicates`, `replaygain` (lote paralelo), `mood`, `loudness`, `play` (`--replaygain`, `--eq`, `--shuffle`) y `tui`.
- **Subcomandos IPC (control en vivo de `ainsuca-desktop`):** `status`, `toggle`, `resume`, `pause`, `stop`, `next`, `prev`, `seek`, `volume`, `mute`, `shuffle`, `repeat`, `eq`, `preamp`, `rg`, `open`, `raise`, `quit`, `notify`, `play-track`, `play-album`, `play-artist`, `ipc` (raw JSON).
- **Subcomandos de ecosistema (`agent_cli.rs`):** `folders` (`list`, `add`, `remove`, `scan`), `queue` (`list`, `add`, `next`, `jump`, `remove`, `move`, `clear`), `playlist` (`list`, `show`, `create`, `rename`, `delete`, `add`, `remove`, `move`, `play`, `import`, `export`, `suggest`), `radio` (`list`, `play`), `stream` (`search`, `album`, `play`, `download`), `lyrics` (`get`, `search`, `saved`, `set`, `delete`, `live`), `info` y `discover`.
- **Subcomandos DevTools / MCP (`devtools_cli.rs`):** `ui snapshot|screenshot|resize|theme|action|logs` (soporta `--lang`) y servidor stdio JSON-RPC 2.0 `mcp`.
- **`tui.rs` (`ratatui 0.30` + `crossterm 0.29`):** vistas `Biblioteca`, `Cola` y `EQ` (5 presets), búsqueda FTS5 en vivo, *guard* `Drop` de restauración de terminal y barra de progreso cromática real de **24 bits** construida desde los `.mood` (color pleno reproducido, cursor blanco, futuro atenuado al 38%).

### 7. `apps/ainsuca-web` (PWA) y `packaging/android` (APK sin Gradle)
- **PWA (`apps/ainsuca-web/`):** cliente web instalable (`manifest.json`, `sw.js` `ainsuca-pwa-v14`, `i18n.js` para `es`/`en`/`pt`, iconos SVG/PNG `favicon-32`→`512` y `maskable`, splash screens) alineado con **Ainsuca Obsidian** (`theme.rs`: lienzo abierto sobre halos, 6 temas, 6 acentos, superficies, radios, logo vectorial de loro dinámico y barra flotante con `Shuffle`, `Prev`, `Play/Pause`, `Next` y `Repeat` siempre visibles; en `≤ 720 px`, navegación superior y reproductor de 3 filas ampliados ~35%). Ajustes ordenados empezando por carpetas locales explícitas. Omite `createMediaElementSource` sobre `<audio>` para evitar silencio digital por origen opaco/CORS. Desplegable en GitHub Pages vía `.github/workflows/pages.yml`.
- **Android APK (`packaging/android/` + `scripts/build-android-apk.py`):** wrapper Android WebView (`org.ainsuca.player`, `minSdk 26`, `targetSdk 34`, sin `READ_MEDIA_AUDIO`/`READ_EXTERNAL_STORAGE`) con puente **Storage Access Framework (`ACTION_OPEN_DOCUMENT_TREE`)**, caché asíncrona (`tracks_cache.json`), fuentes nativas sin CORS (**Explorar Deezer**, **MusicMP3 ★** y **SoundCloud APIv2**), motor de **audio nativo (`MediaPlayer` + `AudioFocusRequest` + `MediaSession` + `android.media.audiofx.Equalizer`)**, **`AinsucaPlaybackService`** (`mediaPlayback` foreground service con notificación `MediaStyle`), **`ApkFileProvider`** para actualizaciones in-app, soporte de cabeceras `Referer`/`User-Agent`, proxy `shouldInterceptRequest` (`HTTP 206`) como respaldo y cleartext para radios HTTP, compilado con `aapt2 + javac + d8 + apksigner`.

## Seguridad e higiene de licencias

- **Licencia:** **MIT + No Capture (`MITNC-1.1`)** (`LICENSE`, `SPDX-License-Identifier: LicenseRef-MITNC-1.1`, *source-available*, no OSI open-source) referenciada vía `license-file` en el workspace y los 6 crates `ainsuca-*`. Permite uso comercial/personal y modificación a partes no excluidas; restringe a entidades de IA que apliquen bloqueos asimétricos de investigación o acceso VIP.
- Evita dependencias GPL obligatorias en el núcleo (`Symphonia` MPL-2.0, `Lofty` MIT/Apache-2.0, `ebur128` MIT, `rusqlite` MIT). `Cargo.lock` versionado.
- Cero telemetría ni secretos en el repositorio.
- Endurecimiento aplicado en toda la pila: validación de URL/esquema, protección CRLF, topes DoS de lectura, `NaN`/UTF-8 safety, `busy_timeout` e índice único SQLite, descargas atómicas sin sobrescritura y confirmación antes de borrados destructivos (playlists y letras locales).
