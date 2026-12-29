# Ainsuca

> *Ainsuca* — "el canto del ave" en muyscubum (lengua muisca).

Reproductor de música local, radio y streaming abierto **100% Rust puro**, con aplicación de escritorio nativa (**`ainsuca-desktop`**, construida con **Iced 0.14** + `wgpu`/`tiny-skia` en Wayland/X11) y utilidades CLI/TUI (**`ainsuca`**).

- **Estado actual:** `v0.1.0-alpha.0` — Interfaz editorial **Ainsuca Obsidian** totalmente personalizable desde Ajustes, **integración MPRIS2 (D-Bus) para KDE Plasma / controles globales / Plasma Flex Hub con `coverart` (`mpris:artUrl`)**, **socket IPC JSON-lines + CLI completo con `--json` para agentes IA y scripts**, **PWA instalable (`apps/ainsuca-web/`)**, **APK Android (`scripts/build-android-apk.py`)**, layout vertical móvil con navegación fija arriba y controles + Moodbar fijos abajo en todas las vistas, auto-scroll tipográfico preciso de letras (`LRCLIB` + edición + SQLite), filtros y ordenamiento, playlists (`M3U/M3U8/PLS`, sugeridas algorítmicas y Moodbar), descubrimiento desde streaming y descargas organizadas.  
**Licencia:** MIT ([LICENSE](LICENSE)) — dependencias principales bajo MIT/Apache-2.0 y `Symphonia` bajo MPL-2.0 (sin dependencias GPL obligatorias). `Cargo.lock` se versiona para compilaciones reproducibles.

## Aplicación de escritorio (`ainsuca-desktop`)

Diseño **Ainsuca Obsidian** (negro cálido `#0A0907`, elevación tonal sin bordes duros ni cápsulas recargadas, halos ámbar/violeta difuminados, dock flotante minimalista, botones crema de alto contraste `#F7F4EF` e íconos vectoriales SVG propios):

- **Escenario En reproducción:** haz clic en la mini-portada o en el botón expandir de la barra inferior para abrir la vista centrada sobre un **fondo ambiental difuminado y oscuro del artista o álbum** (prioriza foto de alta resolución vía Deezer/Wikimedia con scrim regulable en Ajustes). Incluye:
  - **Portada grande** flotante sobre el fondo ambiental.
  - **Visuales reactivos en vivo** (espectro logarítmico de 32 bandas + anillo radial + osciloscopio sobre PCM real del motor Rust).
  - **Letras sincronizadas** (`LRCLIB`): **auto-scroll tipográfico preciso** (simulación de *word-wrapping* real por ancho de ventana, ponderación por duración, pausa automática al desplazarte manualmente), clic en cualquier verso para saltar, **`Buscar otra`**, **`Editar`** + **`Marcar`** (con compensación de `offset`), ajuste fino **`Sync` (`±0.1s` / `±0.5s`)**, **`Restablecer`** con confirmación inline y guardado local offline en SQLite (`saved_lyrics`).
  - **Panel `Info` ocultable/mostrable:** foto y biografía del artista más portada y reseña del álbum obtenidas sin API keys desde **Deezer** y **Wikipedia (ES → EN)**.
  - **Descarga directa desde Streaming:** botón `Descargar` en tarjetas de canción, álbumes remotos y escenario `En reproducción`, eligiendo entre tu carpeta **Descargas** o **organizada automáticamente en Biblioteca (`<música>/<Artista>/<Álbum>/<Título>.<ext>`)** con detección de extensión real, validación `Content-Type`, archivo `.part` único sin sobrescribir y re-escaneo en SQLite.
- **Diseño adaptable (desktop → móvil vertical):** `min_size` de `360×600`; por debajo de `700 px` mantiene la **navegación fija en la parte superior** y los **controles de reproducción + Moodbar fijos en la parte inferior en todas las vistas** (incluida `En reproducción`).
- **Personalización completa en Ajustes:** presets de tema (`Obsidian`, `OLED puro`, `Esmeralda`, `Amatista`, `Pizarra`, `Sepia oscuro`), 6 colores de acento, estilo de superficies (`Abierto`, `Tonal`, `Borde fino`), esquinas (`Agudo`, `Normal`, `Suave`), escala de texto (`88%`–`125%`), toggle/oscuridad del fondo ambiental (`35%`–`96%`), intensidad de halos Obsidian y carpeta predeterminada de descargas, todo persistido en SQLite (`app_settings`).
- **Filtros y ordenamiento:** filtros de formato/estado y múltiples criterios de orden en Álbumes, Canciones, Artistas, Radio y Streaming.
- **Playlists y sugerencias:** en `Cola` hay tres sub-vistas (**`Cola actual`**, **`Playlists`** y **`Sugeridas`**): guardar cola como playlist, crear/renombrar/eliminar (con confirmación inline y nombres únicos), reordenar, añadir desde buscador o con el botón `+` en listas, **importar `.m3u`/`.m3u8`/`.pls`** (estándar independiente del orden `FileN`/`TitleN`), **exportar `.m3u8`** atómico, mezclas algorítmicas locales (*Más escuchadas*, *Hi-Fi sin pérdida*, *Redescubrir*, décadas, géneros y tono cromático vía `.mood`) en segundo plano, y panel discreto **`Descubrir`** desde streaming (`Deezer` → `MusicMP3`) en Inicio y Biblioteca.
- **Sesión persistente y rendimiento:** restaura volumen, mute, ReplayGain, preamp, EQ de 10 bandas, shuffle (semilla aleatoria por sesión) y repeat desde SQLite con guardado *debounced* en lote; búsqueda *debounced*, duplicados y sugerencias en segundo plano, caché de portadas LRU con pools local/remoto separados, caché de SVG y `Tick` adaptativo (`66 ms` activo / `250 ms` en reposo).
- **Scroll continuo sin paginación:** álbumes (`1.152+`) y **Canciones** (`2.755+`) cargan de forma fluida al bajar, sin botones de página ni topes artificiales.
- **Inicio (Bento):** composición de 2 columnas (apilada en vertical) con *Destacados Hi-Fi*, *Continuar / Sugeridos*, *Hero Showcase* dinámico, fila de 4 álbumes con portadas reales y accesos rápidos a Radio y Streaming.
- **Biblioteca local:** Álbumes (portadas reales cacheadas en `~/.cache/ainsuca/covers/`), **Canciones** (búsqueda **FTS5 sin tildes**, botón `»` *Reproducir siguiente*), Artistas (maestro-detalle), Duplicados (solo lectura), Cola (`Deshacer`/`Rehacer`) y Ecualizador de 10 bandas Biquad + **ReplayGain 2.0** (guardado incremental cada 25 canciones).
- **Radio en vivo:** **Radio Browser API** (mirrors `de1`/`at1`/`fi1`/`all`: `Colombia`, `Top Mundial`, `Rock`, `Electrónica`, `Jazz`, `Salsa`, `Ambient`, `Clásica` y búsqueda) + **SomaFM** (sin anuncios), con onda animada `EN VIVO` y EQ de 10 bandas.
- **Streaming:** **MusicMP3 ★** (fuente principal por categorías/géneros, álbumes y búsqueda directa de canciones) + **Audius**, **HearThis.at** e **Internet Archive / Archive.org**.

- **Integración de escritorio Linux (MPRIS2 D-Bus):** expone `org.mpris.MediaPlayer2.ainsuca` con `PlaybackStatus`, `Metadata` (`xesam:title`, `xesam:artist`, `xesam:album`, `mpris:length`, `mpris:artUrl` vía `file://` en caché o `https://`), `Seeked`, `Shuffle`, `LoopStatus`, `Volume`, `Raise` y `Quit`. Compatible con teclas multimedia globales, el widget de **KDE Plasma Media Player**, **Plasma Flex Hub** y `mpris-scrobbler`.
- **CLI completo para agentes IA y scripts (`ainsuca`):** `--json` global y `--socket` para controlar `ainsuca-desktop` en vivo (`status`, `toggle`, `pause`, `resume`, `stop`, `next`, `prev`, `seek +10|-5|30`, `volume`, `mute`, `shuffle`, `repeat`, `eq`, `preamp`, `rg`, `open`, `raise`, `quit`, `notify`, `play-track`, `play-album`, `play-artist`, `ipc`), más `queue`, `playlist`, `radio`, `stream` (incluye descarga), `lyrics`, `info`, `discover`, `albums`, `tracks`, `search`, `scan`, `duplicates`, `replaygain`, `mood`, `loudness` y `tui`.
- **PWA y Android APK:** `apps/ainsuca-web/` es una PWA instalable lista para GitHub Pages (Radio Browser, SomaFM, Audius, HearThis, Archive.org, letras sincronizadas LRCLIB, archivos locales, EQ Web Audio de 10 bandas y Media Session API). `scripts/build-android-apk.py` genera el APK firmado sin Gradle embebiendo la PWA offline.

### Lanzamiento en Fedora KDE Plasma

El repositorio incluye ícono SVG, lanzador `.desktop` y script de instalación local en [packaging/linux/](packaging/linux/):

```bash
# Instalar binarios release, ícono y lanzador KDE
./packaging/linux/install-local.sh
```

### Android APK (sin Gradle)

```bash
python3 scripts/build-android-apk.py
adb install -r dist/Ainsuca-android-v0.1.0-alpha.0.apk
```

### PWA (GitHub Pages)

El flujo `.github/workflows/pages.yml` publica automáticamente `apps/ainsuca-web/` en GitHub Pages cuando se habilita *Settings → Pages → Source: GitHub Actions*.

## Estructura del Workspace

```text
ainsuca/
├── core/
│   ├── ainsuca-library/   # Escáner incremental, Lofty 0.26, extract_cover_bytes, .mood, duplicados, SQLite + FTS5
│   ├── ainsuca-audio/     # Symphonia 0.6, FfmpegStreamReader, SpectrumAnalyzer (Goertzel), EQ 10 bandas, EBU R128, PipeWire
│   ├── ainsuca-queue/     # Cola con shuffle sin repetición, repeat, historial y undo/redo
│   └── ainsuca-online/    # ureq (NativeTls + PlatformVerifier): Radio Browser, SomaFM, MusicMP3, Audius, HearThis, Archive.org, LRCLIB, Deezer/Wikipedia
├── apps/
│   ├── ainsuca-desktop/   # App gráfica Obsidian Glass adaptable (Iced 0.14 + SVG icons + Image 0.25)
│   └── ainsuca-cli/       # Utilidades CLI y reproductor TUI (`ainsuca tui`)
├── packaging/linux/       # Ícono SVG y lanzador .desktop para Fedora/Linux
└── docs/
    ├── ARCHITECTURE.md    # Diseño técnico del núcleo Rust
    └── TOOLCHAIN_SETUP.md # Opcional: PipeWire/ALSA dev, rustup, Android NDK, Flutter
```

## Compilación y pruebas

```bash
cargo test --workspace
cargo test -p ainsuca-online --test live_smoke -- --ignored --nocapture
cargo build --release --workspace
```

Requiere `ffmpeg` en `PATH` para Radio en vivo y Streaming remoto (MP3, AAC+, HLS, Icecast/SHOUTcast).
