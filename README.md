# Ainsuca

> *Ainsuca* — «el canto del ave» en muyscubum (lengua muisca).

Reproductor abierto de música local, radio en vivo y streaming **100% Rust puro**, con aplicación de escritorio nativa (**`ainsuca-desktop`**), CLI/TUI completo para humanos, scripts y **agentes de IA** (**`ainsuca`**), **PWA instalable** (**`apps/ainsuca-web/`**) y **APK Android** (**`packaging/android/`**).

- **Versión:** `v0.2.0-beta.2`
- **Licencia:** MIT ([LICENSE](LICENSE)) — sin dependencias GPL obligatorias (`Symphonia` MPL-2.0, `Lofty`/`ebur128`/`rusqlite`/`zbus` MIT/Apache-2.0). `Cargo.lock` versionado.
- **PWA en línea:** https://juantomoo.github.io/AinsucaMusicPlayer/
- **Privacidad local estricta:** en **todos** los reproductores (Escritorio, CLI, PWA y Android APK), Ainsuca **nunca escanea todo el dispositivo** buscando audio. Solo indexa y reproduce las **carpetas explícitas** que tú agregues (puedes añadir varias o quitar cualquiera sin borrar archivos).

---

## 1. Aplicación de escritorio (`ainsuca-desktop` — Iced 0.14)

Estética editorial **Ainsuca Obsidian** (negro cálido `#0A0907`, elevación tonal sin bordes duros, halos difuminados regulables, botones crema `#F7F4EF`, íconos vectoriales SVG cacheados con `OnceLock`).

- **Integración Linux / KDE Plasma (`MPRIS2` D-Bus):** expone `org.mpris.MediaPlayer2.ainsuca` (`/org/mpris/MediaPlayer2`) con `Identity = "Ainsuca"`, `DesktopEntry = "ainsuca"`, `PlaybackStatus`, `LoopStatus`, `Shuffle`, `Volume`, `Position`, señal `Seeked` y **`Metadata` con carátula (`mpris:artUrl`)**. Compatible con teclas multimedia globales, el widget de **KDE Plasma Media Player**, **Plasma Flex Hub** y `mpris-scrobbler`.
- **Persistencia completa de sesión y cola:** al cerrar y reabrir restaura volumen, mute, ReplayGain, preamp, EQ de 10 bandas, shuffle (semilla aleatoria por sesión), repeat, **la cola completa ordenada y la última pista/posición** lista para reanudar sin reproducir de golpe.
- **Carpetas múltiples locales (Ajustes):** agrega o quita varias carpetas de música; quitar una carpeta limpia únicamente sus referencias en SQLite (**nunca borra archivos del disco**).
- **Escenario `En reproducción`:** fondo ambiental difuminado y oscuro del artista o álbum (Deezer/Wikimedia) con **`Portada`**, **`Visuales`** (espectro logarítmico Goertzel de 32 bandas + anillo radial + osciloscopio PCM real), **`Letras`** (`LRCLIB`: auto-scroll tipográfico preciso, `Buscar otra`, `Editar` + `Marcar` compensando `offset`, `Sync ±0.1s/±0.5s`, confirmación inline antes de `Restablecer` y guardado offline en `saved_lyrics`) y panel desplegable **`Info`** (Deezer + Wikipedia ES → EN).
- **Radio en vivo y Streaming:**
  - **Radio:** **Radio Browser API** (`Colombia`, `Top Mundial`, `Rock`, `Electrónica`, `Jazz`, `Salsa`, `Ambient`, `Clásica`, búsqueda) + **SomaFM** sin anuncios.
  - **Streaming y exploración universal:** **Explorar (Deezer: personalizado según tu biblioteca local y reacciones —o charts globales si no hay música local—, búsqueda universal, artista/discografía/relacionados, álbumes y playlists públicas con botones de descarga `↓` y `Descargar álbum`/`Descargar playlist`)**, **MusicMP3 ★** (principal, con opción **`Sin filtro`** y búsqueda global que trae la discografía completa del artista separada por **Álbumes de estudio, Sencillos / EP, Compilaciones, En vivo, Remixes y Canciones** con año), **SoundCloud APIv2**, **Audius**, **HearThis.at**, **Archive.org** y plugin opcional **YouTube Music (`yt-dlp`)**. Incluye descarga individual, **descarga de álbum completo**, **`Descargar sección`** y modo **`Seleccionar`** para descargas en lote hacia Descargas o Biblioteca (`<carpeta>/<Artista>/<Álbum>/<Título>.<ext>` con extensión real, `.part` único y sin sobrescritura).
- **Actualización remota:** verificación contra **GitHub Releases** con comparación SemVer y verificación **SHA-256** (Linux: `ainsuca update check|apply` y tarjeta en Ajustes de Desktop con reemplazo atómico `.bak`; Android: instalador in-app mediante `ApkFileProvider` propio; PWA: Service Worker `network-first` con recarga automática al detectar versión nueva).
- **Reacciones, perfil de escucha y `Modo fiesta`:** botones **`Favorito`**, **`Me gusta`** y **`No me gusta`** (`track_uid` normalizado compartido entre local y streaming), listas **`Favoritas`** y **`No me gusta`** (omitidas en mezclas/reproducción automática, **nunca borradas automáticamente**, con confirmación en dos pasos para eliminar archivos locales y **siempre disponibles para playlists en `Modo fiesta`**). Motor local `taste.rs` con decaimiento temporal, Moodbar, exportación/importación `ainsuca-taste.json` y mezclas inteligentes en segundo plano.
- **Plugins modulares opcionales (`~/.config/ainsuca/plugins/`):** fuentes extensibles mediante manifiestos JSON con verificación de compatibilidad por SO/binario; **`yt-dlp`** es estrictamente opcional y no se empaqueta en la APK Android.
- **Cola, Playlists, Sugeridas y Descargas:** cuatro pestañas (`Cola`, `Playlists`, `Sugeridas`, `Descargas`). La cola de descargas gestiona hasta 2 descargas simultáneas con barra de progreso en vivo, cancelación, reintento, reproducción directa e importación atómica a la Biblioteca SQLite (o desde CLI con `ainsuca stream download ... --import`). CRUD completo de playlists con confirmación inline de borrado, indicador **`Modo fiesta`** por playlist, nombres únicos, reordenamiento, importación `.m3u`/`.m3u8`/`.pls`/`.json`, exportación atómica `.m3u8`, mezclas algorítmicas locales y panel **`Descubrir`** (`Deezer` → `MusicMP3`).
- **Diseño adaptable (`360×600` → desktop):** por debajo de `700 px` mantiene la **navegación fija arriba** y los **controles + Moodbar fijos abajo en todas las vistas**. Personalización completa en Ajustes (6 temas, 6 acentos, superficies, esquinas, escala tipográfica `88%–125%`, oscuridad/toggle del fondo ambiental y halos).
- **Rendimiento:** scroll continuo sin paginación, búsqueda y guardado en SQLite con *debounce*, duplicados y sugerencias en segundo plano, `CoverCache` LRU con pools local/remoto separados y `Tick` adaptativo (`66 ms` activo / `120 ms` reposo).

### Instalación local en Fedora / Linux

```bash
./packaging/linux/install-local.sh
```

Instala `ainsuca` y `ainsuca-desktop` en `~/.local/bin/`, el ícono SVG y el lanzador `~/.local/share/applications/ainsuca.desktop`.

---

## 2. CLI completo para humanos, scripts y agentes de IA (`ainsuca`)

Usa el socket Unix IPC `$XDG_RUNTIME_DIR/ainsuca.sock` (modo `0600`) para controlar `ainsuca-desktop` en vivo y la misma base de datos SQLite para operaciones locales.

**Flags globales:** `--db <RUTA>`, `--socket <RUTA>`, `--json` (salida JSON estructurada en todos los comandos).

| Área | Subcomandos |
|---|---|
| **Control en vivo (IPC)** | `status`, `toggle`, `resume`, `pause`, `stop`, `next`, `prev`, `seek (+10\|-5\|30)`, `volume <0..1.5>`, `mute [on\|off\|toggle]`, `shuffle [on\|off\|toggle]`, `repeat <off\|all\|one>`, `eq <preset\|csv>`, `preamp <dB>`, `rg [on\|off\|toggle]`, `open <vista>`, `raise`, `quit`, `notify <msg>`, `ipc <cmd> [json]` |
| **Carpetas explícitas** | `folders list`, `folders add <dir>`, `folders remove <dir>`, `folders scan` |
| **Biblioteca local** | `scan <dir> [--prune]`, `stats`, `search <q>`, `albums`, `tracks`, `artists`, `duplicates`, `replaygain`, `mood <target>`, `loudness <file>`, `play <files...>`, `play-track <id\|ruta\|q>`, `play-album <album>`, `play-artist <artist>`, `tui` |
| **Cola remota** | `queue list\|add\|next\|jump\|remove\|move\|clear` |
| **Playlists** | `playlist list\|show\|create\|rename\|delete\|add\|remove\|move\|play\|import\|export\|suggest` |
| **Radio y Streaming** | `radio list\|play`, `stream search\|album\|play\|download` |
| **Reacciones y gustos** | `like`, `dislike`, `fav`, `unreact`, `taste summary\|mixes\|export\|import` |
| **Catálogo, resolución y plugins** | `catalog charts\|search\|artist\|album\|playlist`, `resolve <artista> <título>`, `enrich`, `update check\|apply`, `plugins list\|enable\|disable\|install\|remove`, `yt search\|stream\|playlist` *(requiere plugin opcional `yt-dlp`)* |
| **Letras y metadatos** | `lyrics get\|search\|saved\|set\|delete\|live`, `info <artist> [album]`, `discover [seeds...]` |
| **DevTools / Agentes IA** | `ui snapshot\|screenshot\|resize\|theme\|action\|logs`, `mcp` *(servidor MCP stdio JSON-RPC 2.0)* — ver [docs/DEVTOOLS.md](docs/DEVTOOLS.md) |

Ejemplos para automatización o agentes:

```bash
ainsuca --json status
ainsuca --json folders add ~/Música
ainsuca --json folders scan
ainsuca --json stream search "Daft Punk" --source musicmp3 --limit 5
ainsuca --json open lyrics
```

---

## 3. PWA (`apps/ainsuca-web/`) y Android APK (`packaging/android/`)

- **PWA (GitHub Pages):** https://juantomoo.github.io/AinsucaMusicPlayer/
  - Estética unificada **Ainsuca Obsidian** (mismos tokens de `theme.rs`: lienzo transparente sobre halos, 6 temas, 6 acentos, superficies, radios y barra flotante con `Shuffle`, `Prev`, `Play/Pause`, `Next`, `Repeat` y progreso tipo `MoodbarSeekBar` siempre visibles tanto en desktop como en móvil).
  - Orden priorizado **Biblioteca → Stream → Radio** (tanto en PWA/APK como en el dock/barra móvil de `ainsuca-desktop`, cuya barra móvil también incluye `Shuffle` y `Repeat`).
  - **Carpetas locales explícitas** (`showDirectoryPicker` + persistencia en **IndexedDB** o `webkitdirectory`), **cola persistente**, **reacciones (`Favorito`, `Me gusta`, `No me gusta`) + `Modo fiesta` + export/import `ainsuca-taste.json`** en `localStorage`, Radio Browser, SomaFM, Audius, HearThis.at, Archive.org, letras sincronizadas `LRCLIB`, visualizador y **Media Session API**. Sin interceptación `createMediaElementSource` sobre `<audio>` para evitar silencio por CORS en emisoras y streams.
  - *Nota CORS:* `Explorar (Deezer)`, `MusicMP3` y `SoundCloud` APIv2 requieren cabeceras/orígenes bloqueados por navegadores; corren de forma nativa en **`ainsuca-desktop`**, **`ainsuca` CLI** y la **APK Android**.
- **Android APK (`org.ainsuca.player`, sin Gradle):**
  - No solicita `READ_MEDIA_AUDIO` ni `READ_EXTERNAL_STORAGE` y **no escanea todo el teléfono**.
  - Incluye **Explorar (Deezer)** (listas, búsqueda universal, artista/discografía/relacionados, álbumes y playlists públicas), **MusicMP3 ★** (principal: 11 categorías, búsqueda canciones → álbumes, detalle de álbum y streaming con cabeceras `Referer`/`User-Agent` nativas) y **SoundCloud** (APIv2 `progressive`/`hls`), además de Audius, HearThis.at, Archive.org, Radio Browser y SomaFM. El plugin `yt-dlp` **no se incluye** en la APK para mantenerla ligera.
  - Listas **`Favoritas`** y **`No me gusta`** en `Cola`, **`Modo fiesta`** y borrado local SAF (`deleteDocumentUri`) solo bajo confirmación explícita en dos pasos.
  - Usa **Storage Access Framework (`ACTION_OPEN_DOCUMENT_TREE`)** con permisos persistentes y escaneo asíncrono cacheado (`tracks_cache.json`) para abrir al instante sin bloquear la UI.
  - Motor de **audio nativo Android** (`MediaPlayer` + `AudioFocusRequest` + `MediaSession` + `Equalizer` de hardware/NXP) reproduciendo `content://` y streams HTTPS directamente (cero silencio por CORS en WebView), con fallback proxy `HTTP 206` y soporte para intents `open_tab`, `open_stream_source` y `ACTION_VIEW`.
  - Compilar APK firmado:
    ```bash
    python3 scripts/build-android-apk.py
    adb install -r dist/Ainsuca-android-v0.2.0-beta.2.apk
    ```

---

## 4. Estructura y GitHub Actions (CI / Release / Pages)

```text
ainsuca/
├── .github/workflows/
│   ├── ci.yml             # Tests + build release + validación JS/Python en cada push/PR
│   ├── release.yml        # Al crear tag v*, publica Linux x86_64 y APK Android firmados (.sha256)
│   └── pages.yml          # Publica apps/ainsuca-web/ en GitHub Pages
├── core/
│   ├── ainsuca-library/   # Escáner incremental multi-carpeta, Lofty 0.26, Moodbar, duplicados, SQLite + FTS5
│   ├── ainsuca-audio/     # Symphonia 0.6, FfmpegStreamReader, Goertzel 32b, EQ 10b, EBU R128, PipeWire
│   ├── ainsuca-queue/     # Cola con shuffle aleatorio/determinista, repeat, historial y undo/redo
│   └── ainsuca-online/    # ureq (NativeTls): Radio Browser, SomaFM, MusicMP3, Audius, HearThis, Archive, LRCLIB, Deezer/Wikipedia
├── apps/
│   ├── ainsuca-desktop/   # App nativa Iced 0.14 + MPRIS2 D-Bus + socket IPC
│   ├── ainsuca-cli/       # CLI completo con --json + TUI Ratatui
│   └── ainsuca-web/       # PWA Obsidian instalable
├── packaging/
│   ├── linux/             # SVG, .desktop e install-local.sh
│   └── android/           # Wrapper WebView con SAF (ACTION_OPEN_DOCUMENT_TREE)
├── scripts/
│   └── build-android-apk.py
└── docs/
    ├── ARCHITECTURE.md
    ├── DEVTOOLS.md
    └── TOOLCHAIN_SETUP.md
```

## Compilación y pruebas

```bash
cargo test --workspace --locked
cargo test -p ainsuca-online --test live_smoke -- --ignored --nocapture
cargo build --release --workspace --locked
```

Publicar una nueva versión en GitHub Releases:

```bash
git tag v0.2.0-beta.2
git push origin v0.2.0-beta.2
```
