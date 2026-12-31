<p align="center">
  <img src="assets/brand/ainsuca-splash-desktop.svg" alt="Ainsuca — Music Player" width="680" />
</p>

<h1 align="center">Ainsuca</h1>

<p align="center">
  <em>«el canto del ave» en muyscubum (lengua muisca)</em><br/>
  Reproductor multiplataforma de música local, streaming, radio en vivo y letras sincronizadas en <strong>Rust puro</strong>.
</p>

<p align="center">
  <a href="https://github.com/juantomoo/AinsucaMusicPlayer/releases/tag/v0.2.0-beta.6"><img src="https://img.shields.io/badge/version-v0.2.0--beta.6-f59e0b?style=flat-square" alt="Versión v0.2.0-beta.6" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MITNC--1.1-f7f4ef?style=flat-square&labelColor=1c1a16" alt="Licencia MITNC-1.1" /></a>
  <img src="https://img.shields.io/badge/Rust-1.89%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.89+" />
  <img src="https://img.shields.io/badge/i18n-ES%20%7C%20EN%20%7C%20PT-25c78b?style=flat-square" alt="Idiomas ES EN PT" />
  <a href="https://github.com/juantomoo/AinsucaMusicPlayer/actions/workflows/ci.yml"><img src="https://github.com/juantomoo/AinsucaMusicPlayer/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://juantomoo.github.io/AinsucaMusicPlayer/"><img src="https://img.shields.io/badge/Landing-online-f59e0b?style=flat-square" alt="Landing en línea" /></a>
  <a href="https://juantomoo.github.io/AinsucaMusicPlayer/app/"><img src="https://img.shields.io/badge/PWA-online-26bee4?style=flat-square" alt="PWA en línea" /></a>
</p>

<p align="center">
  <a href="https://juantomoo.github.io/AinsucaMusicPlayer/"><strong>Landing</strong></a> ·
  <a href="https://juantomoo.github.io/AinsucaMusicPlayer/app/"><strong>Abrir PWA</strong></a> ·
  <a href="https://github.com/juantomoo/AinsucaMusicPlayer/releases/latest"><strong>Descargar Linux / APK</strong></a> ·
  <a href="docs/ARCHITECTURE.md"><strong>Arquitectura</strong></a> ·
  <a href="docs/I18N.md"><strong>Idiomas (i18n)</strong></a> ·
  <a href="docs/DEVTOOLS.md"><strong>DevTools / MCP</strong></a> ·
  <a href="docs/TOOLCHAIN_SETUP.md"><strong>Compilación</strong></a>
</p>

---

## Principios del proyecto

- **Un solo cerebro en Rust (`core/`), clientes ligeros por plataforma:** Escritorio nativo (**`ainsuca-desktop`** — Iced 0.14), CLI/TUI/MCP (**`ainsuca`**), **PWA instalable** (**`apps/ainsuca-web/`**) y **APK Android** (**`packaging/android/`**, sin Gradle).
- **Privacidad local estricta:** en **todos** los clientes, Ainsuca **nunca escanea todo el dispositivo** buscando audio. Solo indexa y reproduce las **carpetas explícitas** que tú agregas (puedes añadir varias o quitar cualquiera sin borrar tus archivos).
- **Identidad visual unificada *Ainsuca Obsidian*:** negro cálido `#0A0907`, elevación tonal sin bordes duros, halos radiales regulables, botones crema `#F7F4EF`, logotipo de loro vectorial que adopta el color de acento elegido, tooltips explicativos en cada control y diseño adaptable tanto en escritorio como en móvil vertical.
- **Internacionalización nativa (`es` / `en` / `pt`):** se adapta automáticamente al idioma del sistema o navegador (`Auto`), con selector manual en Ajustes. Consulta [docs/I18N.md](docs/I18N.md).

---

## Identidad visual

| Icono oficial | Logotipo tipográfico | Splash móvil |
|:---:|:---:|:---:|
| <img src="assets/brand/ainsuca-icon.svg" alt="Icono Ainsuca" width="110" /> | <img src="assets/brand/ainsuca-wordmark.svg" alt="Logotipo Ainsuca" width="240" /> | <img src="assets/brand/ainsuca-splash-mobile.svg" alt="Splash móvil" width="90" /> |

Los SVG maestros viven en [`assets/brand/`](assets/brand/) (`mark`, `icon`, `round`, `maskable`, `monochrome`, `wordmark`, `splash-desktop`, `splash-mobile`). En tiempo de ejecución, el fondo adopta `--bg`, el plumaje y `MUSIC PLAYER` adoptan `--accent`, y el pico/ojo/`AINSUCA` adoptan `--text`.

---

## Matriz de funciones por plataforma

| Capacidad | Escritorio (`ainsuca-desktop`) | CLI / MCP (`ainsuca`) | Android APK (`org.ainsuca.player`) | PWA (`ainsuca-web`) |
|---|:---:|:---:|:---:|:---:|
| Carpetas locales explícitas (cero escaneo global) | ✅ SQLite + FTS5 | ✅ `folders` | ✅ SAF (`ACTION_OPEN_DOCUMENT_TREE`) | ✅ `showDirectoryPicker` / IndexedDB |
| Audio nativo + EQ de 10 bandas | ✅ Symphonia + PipeWire | ✅ `play` / `eq` | ✅ `MediaPlayer` + `Equalizer` | ✅ `<audio>` + Media Session |
| Reproducción en segundo plano + controles del SO | ✅ MPRIS2 / KDE Plasma | ✅ IPC | ✅ `AinsucaPlaybackService` (`MediaStyle`) | ✅ Media Session API |
| Orden priorizado **Biblioteca → Stream → Radio** | ✅ | ✅ | ✅ | ✅ |
| **Explorar** (catálogo global) + **MusicMP3 ★** + audio comunitario | ✅ | ✅ | ✅ (puente nativo sin CORS) | ⚠️ CORS del navegador |
| **Audius**, **HearThis.at**, **Archive.org**, **Radio Browser**, **SomaFM** | ✅ | ✅ | ✅ | ✅ |
| Plugin opcional **extractor externo (`yt-dlp`)** | ✅ Opcional | ✅ Opcional | — *(no se empaqueta)* | — |
| Letras sincronizadas (`LRCLIB`) + editor + guardado offline | ✅ | ✅ `lyrics` | ✅ | ✅ |
| Reacciones (`Favorito`, `Me gusta`, `No me gusta`) + `Modo fiesta` | ✅ | ✅ `taste` | ✅ | ✅ |
| Cola de descargas en vivo + descarga de álbum/lote | ✅ | ✅ `--import` | ✅ Pool 2 hilos + SAF | ✅ Descarga directa |
| Actualización remota verificada (GitHub Releases) | ✅ SHA-256 `.bak` | ✅ `update` | ✅ `ApkFileProvider` | ✅ SW `network-first` |
| Ajustes ordenados (1. Carpetas → 2. Idioma/Apariencia → …) | ✅ | — | ✅ | ✅ |
| Tooltips explicativos en todos los controles | ✅ `Tooltip` nativo | ✅ `--help` | ✅ `title` | ✅ `title` |
| i18n automático (`es` / `en` / `pt`) | ✅ `locales/*.json` | — | ✅ `i18n.js` | ✅ `i18n.js` |
| Barras verticales ampliadas (+35%) en pantallas estrechas | ✅ `< 700 px` | — | ✅ `≤ 720 px` (3 filas) | ✅ `≤ 720 px` (3 filas) |
| Control autónomo DevTools / MCP | ✅ `ainsuca.sock` | ✅ `ui` + `mcp` | ⚠️ Debug builds | ✅ Chrome DevTools MCP |

---

## 1. Aplicación de escritorio (`ainsuca-desktop` — Iced 0.14)

- **Integración Linux / KDE Plasma (`MPRIS2` D-Bus):** expone `org.mpris.MediaPlayer2.ainsuca` con `Identity = "Ainsuca"`, `DesktopEntry = "ainsuca"`, `PlaybackStatus`, `LoopStatus`, `Shuffle`, `Volume`, `Position`, señal `Seeked` y **`Metadata` con carátula (`mpris:artUrl`)**. Compatible con teclas multimedia globales, **KDE Plasma Media Player**, **Plasma Flex Hub** y `mpris-scrobbler`.
- **Persistencia de sesión y cola:** al reabrir restaura volumen, mute, ReplayGain, preamp, EQ de 10 bandas, shuffle, repeat, **la cola completa ordenada y la última pista/posición**.
- **Ajustes reorganizados lógicamente:**
  1. **Biblioteca y carpetas locales** (+ carpeta predeterminada de descargas y KPIs)
  2. **Idioma (`Auto` / `Español` / `English` / `Português`) y personalización visual** (6 temas, 6 acentos, superficies, esquinas, oscuridad/toggle de fondo ambiental, intensidad de halos y escala de texto `88%–125%`)
  3. **Análisis de sonoridad (EBU R128 / ReplayGain 2.0)**
  4. **Preferencias de escucha y gustos (100% local)**
  5. **Plugins opcionales (modular)**
  6. **Actualización remota**
  7. **Acerca de y licencia (`MITNC-1.1`)**
- **Escenario `En reproducción`:** fondo ambiental difuminado del artista o álbum con **`Portada`**, **`Visuales`** (espectro logarítmico Goertzel de 32 bandas + anillo radial + osciloscopio PCM real), **`Letras`** (`LRCLIB` con auto-scroll preciso, `Buscar otra`, `Editar` + `Marcar`, `Sync ±0.1s/±0.5s` y guardado offline en `saved_lyrics`) y panel desplegable **`Info`** (datos editoriales y biografía abierta).
- **Streaming, Explorar y Buffer robusto:** **`Explorar`** es la vista principal al abrir Streaming (tendencias, artistas, álbumes y playlists personalizadas según tu biblioteca local). Al reproducir cualquier canción o álbum se encola la **lista completa** (con transición automática, `Siguiente`/`Anterior` y `Repeat`/`Shuffle`) y cada pista se resuelve completa vía **MusicMP3 ★** (búsqueda directa, título limpio y exploración de álbumes antes de recurrir a respaldos), evitando clips de 29–30 s. El lector `ffmpeg` corre en hilo dedicado con **buffer de ~8 s**, reconexión automática, captura de `stderr` y avisos en vivo de **`RESOLVIENDO…` / `BUFFER` / `ERROR`**.
- **Diagnóstico y reporte de errores en PC:** log rotativo persistente en `~/.local/state/ainsuca/ainsuca.log` (`2 MiB`), sección **7. Diagnóstico y reporte de errores** en Ajustes (`Copiar informe`, `Abrir log`, `Reportar error` en GitHub Issues, `Limpiar`) y comando **`ainsuca doctor`**.
- **Móvil / pantalla estrecha (`< 700 px`):** barra de navegación superior y reproductor inferior **~35% más grandes y espaciados** (3 filas en el reproductor para que el título nunca se trunque, `Play` de `46×46 px`, `Moodbar` de `20 px`).

### Instalación local en Fedora / Linux

```bash
cargo build --release --workspace --locked
./packaging/linux/install-local.sh
```

Instala `ainsuca` y `ainsuca-desktop` en `~/.local/bin/`, el ícono SVG + PNGs `hicolor` (`64`→`512`) y el lanzador `~/.local/share/applications/ainsuca.desktop`.

---

## 2. CLI y servidor MCP (`ainsuca`)

Usa el socket Unix IPC `$XDG_RUNTIME_DIR/ainsuca.sock` (modo `0600`) para controlar `ainsuca-desktop` en vivo y la misma base SQLite para operaciones locales.

**Flags globales:** `--db <RUTA>`, `--socket <RUTA>`, `--json` (salida estructurada en todos los subcomandos).

| Área | Subcomandos |
|---|---|
| **Control en vivo (IPC)** | `status`, `toggle`, `resume`, `pause`, `stop`, `next`, `prev`, `seek`, `volume`, `mute`, `shuffle`, `repeat`, `eq`, `preamp`, `rg`, `open`, `raise`, `quit`, `notify`, `ipc` |
| **Carpetas explícitas** | `folders list\|add\|remove\|scan` |
| **Biblioteca local** | `scan`, `stats`, `search`, `albums`, `tracks`, `artists`, `duplicates`, `replaygain`, `mood`, `loudness`, `play`, `play-track`, `play-album`, `play-artist`, `tui` |
| **Cola remota** | `queue list\|add\|next\|jump\|remove\|move\|clear` |
| **Playlists** | `playlist list\|show\|create\|rename\|delete\|add\|remove\|move\|play\|import\|export\|suggest` |
| **Radio y Streaming** | `radio list\|play`, `stream search\|album\|play\|download` |
| **Reacciones y gustos** | `like`, `dislike`, `fav`, `unreact`, `taste summary\|mixes\|export\|import` |
| **Catálogo, actualización y plugins** | `catalog charts\|search\|artist\|album\|playlist`, `resolve`, `enrich`, `update check\|apply`, `plugins list\|enable\|disable\|install\|remove`, `yt search\|stream\|playlist` |
| **Letras y metadatos** | `lyrics get\|search\|saved\|set\|delete\|live`, `info`, `discover` |
| **DevTools / Debug / Agentes IA** | `doctor`, `ui snapshot\|screenshot\|resize\|theme\|action\|logs`, `mcp` — ver [docs/DEVTOOLS.md](docs/DEVTOOLS.md) |

```bash
ainsuca --json status
ainsuca --json doctor
ainsuca --json folders add ~/Música
ainsuca --json ui theme --lang en --accent emerald
ainsuca --json stream search "Depeche Mode" --source musicmp3 --limit 5
```

---

## 3. Landing, PWA (`apps/ainsuca-web/`) y Android APK (`packaging/android/`)

- **Landing del proyecto:** https://juantomoo.github.io/AinsucaMusicPlayer/ (`site/`)
- **PWA en línea:** https://juantomoo.github.io/AinsucaMusicPlayer/app/ (`apps/ainsuca-web/`)
  - Service Worker `network-first` (`ainsuca-pwa-v17`) con recarga automática al detectar versión nueva.
  - Previsualización oficial para WhatsApp y redes (`site/og-image.png` 1200×630 + `og-square.png` 600×600), `site/manifest.webmanifest`, `robots.txt`, `sitemap.xml`, `llms.txt`, `llms-full.txt` y Schema.org JSON-LD (`SoftwareApplication` + `WebSite` + `FAQPage`) para SEO/SEM y agentes de IA.
  - Restricción regional para Israel (`IL`) en cliente (`geo-guard.js` y `core/ainsuca-online/src/region.rs`) y worker de ejemplo para bloqueo perimetral HTTP 451 en Cloudflare (`packaging/cloudflare/geo-block-worker.js`).
  - Idioma automático del navegador/dispositivo (`i18n.js`: `es`, `en`, `pt`) y selector manual en Ajustes.
  - Ajustes ordenados empezando por **1. Biblioteca y carpetas locales**, luego **2. Idioma y personalización visual**, gustos, plugins, actualización remota, **7. Diagnóstico y reporte de errores** y licencia `MITNC-1.1`.
  - En vertical (`≤ 720 px`), barra superior ampliada y reproductor inferior de 3 filas con controles ~35% más grandes (`Play 46×46 px`, `Moodbar 20 px`, iconos `21 px`).
- **Android APK (`org.ainsuca.player`, `versionCode=8`, sin Gradle):**
  - Cero permisos `READ_MEDIA_AUDIO` / `READ_EXTERNAL_STORAGE` — solo **Storage Access Framework (`ACTION_OPEN_DOCUMENT_TREE`)**.
  - Motor de audio nativo (`MediaPlayer` + `AudioFocusRequest` + `MediaSession` + `Equalizer` + listeners de `buffering`) + servicio **`AinsucaPlaybackService`** (`mediaPlayback`, notificación `MediaStyle` con carátula y controles en pantalla de bloqueo).
  - Fuentes nativas sin CORS (**Explorar**, **MusicMP3 ★** y audio comunitario) + Audius, HearThis.at, Archive.org, Radio Browser y SomaFM.
  - Firmada con keystore de producción propio (`CN=Ainsuca Music Player`, RSA 4096).
  - Compilar e instalar:
    ```bash
    python3 scripts/build-android-apk.py
    adb install -r dist/Ainsuca-android-v0.2.0-beta.6.apk
    ```

---

## 3b. Windows (7 / 8 / 8.1 / 10 / 11) y Xbox (One / Series X|S)

- **Windows 10 / 11 (`ainsuca-*-windows-x86_64.zip`):** compilado en GitHub Actions (`windows-latest`, `x86_64-pc-windows-msvc`) con `ainsuca-desktop.exe` (ícono incrustado, sin ventana de consola), `ainsuca.exe`, audio nativo **WinMM (`waveOut`)**, TLS nativo SChannel y `ffmpeg.exe` incluido.
- **Windows 7 SP1 / 8 / 8.1 (`ainsuca-*-win7-x86_64.zip`):** compilado en GitHub Actions con Rust nightly y el target oficial Tier 3 `x86_64-win7-windows-msvc` (`-Z build-std`). Requiere KB3140245 para TLS 1.2 en Windows 7.
- **Xbox One / Series X|S (`Ainsuca-xbox-*.appx`):** paquete Hosted Web App apuntando a `https://juantomoo.github.io/AinsucaMusicPlayer/app/`, empaquetado con `MakeAppx.exe` y firmado con `SignTool.exe` para **Xbox Dev Mode** (Device Portal). En Xbox Retail también se puede abrir directo desde Microsoft Edge.

---

## 4. Estructura del repositorio y documentación

```text
ainsuca/
├── .github/workflows/     # ci.yml · release.yml · pages.yml (Node 24)
├── assets/brand/          # SVGs maestros oficiales + splash screens + PNGs
├── core/
│   ├── ainsuca-library/   # Escáner multi-carpeta, Lofty 0.26, Moodbar, duplicados, SQLite+FTS5, taste.rs
│   ├── ainsuca-audio/     # Symphonia 0.6, FfmpegStreamReader, Goertzel 32b, EQ 10b, EBU R128, PipeWire
│   ├── ainsuca-queue/     # Cola, shuffle, repeat, historial y undo/redo
│   └── ainsuca-online/    # Catálogo global, Radio Browser, SomaFM, MusicMP3, Audius, HearThis, Archive, LRCLIB, updater
├── site/                  # Landing oficial en https://juantomoo.github.io/AinsucaMusicPlayer/
├── apps/
│   ├── ainsuca-desktop/   # App nativa Iced 0.14 + MPRIS2 + IPC + devtools.rs + logger.rs + i18n.rs
│   ├── ainsuca-cli/       # CLI --json + doctor + TUI Ratatui + devtools_cli.rs + servidor MCP
│   └── ainsuca-web/       # PWA Obsidian en /app/ (app.js, i18n.js, taste.js, styles.css, sw.js)
├── packaging/
│   ├── linux/             # ainsuca.svg, hicolor PNGs, .desktop e install-local.sh
│   ├── windows/           # ainsuca.ico, ainsuca.rc y README-WINDOWS.txt (Win 7–11)
│   ├── xbox/              # AppxManifest.xml, Assets/ y README-XBOX.txt (Dev Mode)
│   └── android/           # Wrapper WebView + SAF + AinsucaPlaybackService + ApkFileProvider (sin Gradle)
├── scripts/
│   ├── build-android-apk.py
│   └── build-xbox-msix.ps1
└── docs/
    ├── ARCHITECTURE.md    # Diseño técnico completo por crate y cliente
    ├── DEVTOOLS.md        # CLI `ainsuca ui`, servidor MCP `ainsuca mcp` y debugging web/Android
    ├── I18N.md            # Idiomas (es/en/pt), detección automática y guía para añadir nuevos idiomas
    └── TOOLCHAIN_SETUP.md # Compilación en Fedora Linux, APK sin Gradle, firma y PWA
```

## Compilación, pruebas y release

```bash
cargo test --workspace --locked
cargo test -p ainsuca-online --test live_smoke -- --ignored --nocapture
cargo build --release --workspace --locked
node --check apps/ainsuca-web/i18n.js && node --check apps/ainsuca-web/app.js && node --check apps/ainsuca-web/sw.js && node --check apps/ainsuca-web/taste.js
python3 -m py_compile scripts/build-android-apk.py
```

Publicar una nueva versión en GitHub Releases (Linux x86_64 `.tar.gz` + APK Android firmado + `.sha256`):

```bash
git tag v0.2.0-beta.5
git push origin v0.2.0-beta.5
```

---

## Licencia — MIT + No Capture (`MITNC-1.1`)

Este proyecto se distribuye bajo la licencia **[MIT + No Capture License (MITNC-1.1)](LICENSE)** (`SPDX-License-Identifier: LicenseRef-MITNC-1.1`).

- Es una licencia de **código disponible (*source-available*, no OSI open-source)** basada en MIT.
- Para cualquier **parte no excluida** (personas, comunidades, proyectos independientes y empresas normales), permite **usar, copiar, modificar, distribuir y comercializar** libremente el software conservando el aviso de copyright y el texto completo de la licencia.
- Excluye expresamente (Sección 2) a entidades de IA que entrenen modelos con obras públicas aplicando **restricciones asimétricas a la investigación legítima** (*Asymmetric Research Restriction*) o **acceso VIP asimétrico** (*Asymmetric VIP Gating*), incluyendo cláusula de subsanación de 30 días y puerto seguro para usuarios independientes (Sección 2(d)).
- Las dependencias del núcleo Rust (`Symphonia` MPL-2.0, `Lofty`/`ebur128`/`rusqlite`/`zbus` MIT/Apache-2.0) conservan sus propias licencias sin requerir GPL obligatoria.
