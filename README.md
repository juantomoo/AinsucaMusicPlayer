# Ainsuca

> *Ainsuca* — "el canto del ave" en muyscubum (lengua muisca).

Reproductor de música local, radio y streaming abierto **100% Rust puro**, con aplicación de escritorio nativa (**`ainsuca-desktop`**, construida con **Iced 0.14** + `wgpu`/`tiny-skia` en Wayland/X11) y utilidades CLI/TUI (**`ainsuca`**).

**Estado actual:** `v0.1.0-alpha.0` — Interfaz editorial **Ainsuca Obsidian** (tonal, sin cajas ni cápsulas recargadas), adaptable hasta vertical móvil (`360px`), escenario **En reproducción** con **fondo ambiental difuminado del artista/álbum**, **letras sincronizadas con auto-scroll, búsqueda manual, editor y persistencia local (`LRCLIB` + SQLite)**, panel desplegable de **biografía e info (`Deezer` + `Wikipedia`)**, **Radio en vivo** y **Streaming** con **MusicMP3**.  
**Licencia:** Por definir antes de la primera publicación pública.

## Aplicación de escritorio (`ainsuca-desktop`)

Diseño **Ainsuca Obsidian** (negro cálido `#0A0907`, elevación tonal sin bordes duros ni cápsulas recargadas, halos ámbar/violeta difuminados, dock flotante minimalista, botones crema de alto contraste `#F7F4EF` e íconos vectoriales SVG propios):

- **Escenario En reproducción:** haz clic en la mini-portada o en el botón expandir de la barra inferior para abrir la vista centrada sobre un **fondo ambiental difuminado del artista o álbum** (prioriza foto de alta resolución vía Deezer/Wikimedia con fallback a la portada local). Incluye:
  - **Portada grande** flotante sobre el fondo ambiental.
  - **Visuales reactivos en vivo** (espectro logarítmico de 32 bandas + anillo radial + osciloscopio sobre PCM real del motor Rust).
  - **Letras sincronizadas** (`LRCLIB`): **auto-scroll continuo** siguiendo la línea activa sin cajas ni bordes, clic en cualquier verso para saltar, **`Buscar otra`** (selector manual entre hasta 15 candidatos de LRCLIB), **`Editar`** (editor inline con botón **`Marcar`** para estampar `[mm:ss.xx]` al ritmo de reproducción), ajuste fino de **`Sync` (`±0.1s` / `±0.5s`)**, **`Restablecer`** y guardado local offline en SQLite (`saved_lyrics`).
  - **Panel `Info` ocultable/mostrable:** foto y biografía del artista más portada y reseña del álbum obtenidas sin API keys desde **Deezer** y **Wikipedia (ES → EN)**.
- **Diseño adaptable (desktop → móvil vertical):** `min_size` de `360×600`; por debajo de `700 px` cambia automáticamente al dock inferior compacto, mini-reproductor táctil y grillas de 1–2 columnas.
- **Scroll continuo sin paginación:** álbumes (`1.152+`) y **Canciones** (`2.755+`) cargan de forma fluida al bajar, sin botones de página ni topes artificiales.
- **Inicio (Bento):** composición de 2 columnas (apilada en vertical) con *Destacados Hi-Fi*, *Continuar / Sugeridos*, *Hero Showcase* dinámico, fila de 4 álbumes con portadas reales y accesos rápidos a Radio y Streaming.
- **Biblioteca local:** Álbumes (portadas reales cacheadas en `~/.cache/ainsuca/covers/`), **Canciones** (búsqueda **FTS5 sin tildes**, botón `»` *Reproducir siguiente*), Artistas (maestro-detalle), Duplicados (solo lectura), Cola (`Deshacer`/`Rehacer`) y Ecualizador de 10 bandas Biquad + **ReplayGain 2.0** (guardado incremental cada 25 canciones).
- **Radio en vivo:** **Radio Browser API** (mirrors `de1`/`at1`/`fi1`/`all`: `Colombia`, `Top Mundial`, `Rock`, `Electrónica`, `Jazz`, `Salsa`, `Ambient`, `Clásica` y búsqueda) + **SomaFM** (sin anuncios), con onda animada `EN VIVO` y EQ de 10 bandas.
- **Streaming:** **MusicMP3 ★** (fuente principal por categorías/géneros, álbumes y búsqueda directa de canciones) + **Audius**, **HearThis.at** e **Internet Archive / Archive.org**.

### Lanzamiento en Fedora KDE Plasma

El repositorio incluye ícono SVG y lanzador `.desktop` en [packaging/linux/](packaging/linux/):

```bash
# Ejecutar directamente
./target/release/ainsuca-desktop

# Instalar lanzador e ícono en el menú de aplicaciones
mkdir -p ~/.local/share/icons/hicolor/scalable/apps ~/.local/share/applications
cp packaging/linux/ainsuca.svg ~/.local/share/icons/hicolor/scalable/apps/ainsuca.svg
cp packaging/linux/ainsuca.desktop ~/.local/share/applications/ainsuca.desktop
```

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
