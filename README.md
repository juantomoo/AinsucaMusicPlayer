# Ainsuca

> *Ainsuca* — "el canto del ave" en muyscubum (lengua muisca).

Reproductor de música local, radio y streaming abierto **100% Rust puro**, con aplicación de escritorio nativa (**`ainsuca-desktop`**, construida con **Iced 0.14** + `wgpu`/`tiny-skia` en Wayland/X11) y utilidades CLI/TUI (**`ainsuca`**).

**Estado actual:** `v0.1.0-alpha.0` — Interfaz **Obsidian Glass** inspirada en EclipseTV, scroll continuo sin paginación, íconos vectoriales SVG, **Radio en vivo** y **Streaming abierto**.  
**Licencia:** Por definir antes de la primera publicación pública.

## Aplicación de escritorio (`ainsuca-desktop`)

Diseño **Obsidian Glass** (negro cálido `#0A0907`, halos ámbar/violeta, dock flotante en cápsula, botones crema de alto contraste `#F7F4EF`, vidrio ahumado y bordes sutiles):

- **Íconos vectoriales SVG propios:** cero glifos/emojis faltantes en controles de transporte, dock, volumen, cola, búsqueda o ajustes.
- **Scroll continuo sin paginación:** álbumes (`1.152+`) y canciones (`2.755+`) cargan de forma fluida a medida que bajas, sin botones de página ni topes artificiales.
- **Inicio (Bento):** composición de 2 columnas con *Destacados Hi-Fi*, *Continuar / Sugeridos*, *Hero Showcase* dinámico, fila de 4 álbumes con portadas reales y accesos rápidos a Radio y Streaming.
- **Biblioteca local:** Álbumes (portadas reales cacheadas en `~/.cache/ainsuca/covers/`), Canciones (búsqueda **FTS5 sin tildes**), Artistas (maestro-detalle), Duplicados (solo lectura), Cola (`Deshacer`/`Rehacer`) y Ecualizador de 10 bandas Biquad + **ReplayGain 2.0** (guardado incremental cada 25 pistas).
- **Radio en vivo** *(fuentes abiertas de EclipseTV)*: **Radio Browser API** (`Colombia`, `Top Mundial`, `Rock`, `Electrónica`, `Jazz`, `Salsa`, `Ambient`, `Clásica` y búsqueda) + **SomaFM** (estaciones curadas sin anuncios), con onda animada `EN VIVO` y procesamiento por el EQ de 10 bandas.
- **Streaming abierto** *(fuentes abiertas de EclipseTV)*: **Audius** (tendencias por género y búsqueda), **HearThis.at** (sets/mixes populares y búsqueda) y **Internet Archive / Archive.org** (netlabels, conciertos `etree`, música en español y reproductor de pistas MP3 por álbum).
- **Barra flotante inferior:** Mini-portada redondeada, transporte SVG, **Moodbar 24-bit clicable/arrastrable** (o señal animada en radio en vivo), acceso rápido a Cola/EQ y volumen/mute.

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
│   ├── ainsuca-audio/     # Symphonia 0.6, FfmpegStreamReader (radio/streaming), EQ 10 bandas, EBU R128, PipeWire
│   ├── ainsuca-queue/     # Cola con shuffle sin repetición, repeat, historial y undo/redo
│   └── ainsuca-online/    # Clientes HTTP (ureq/native-tls): Radio Browser, SomaFM, Audius, HearThis, Archive.org
├── apps/
│   ├── ainsuca-desktop/   # App gráfica Obsidian Glass (Iced 0.14 + SVG icons + Image 0.25)
│   └── ainsuca-cli/       # Utilidades CLI y reproductor TUI (`ainsuca tui`)
├── packaging/linux/       # Ícono SVG y lanzador .desktop para Fedora/Linux
└── docs/
    ├── ARCHITECTURE.md    # Diseño técnico del núcleo Rust
    └── TOOLCHAIN_SETUP.md # Opcional: PipeWire/ALSA dev, rustup, Android NDK, Flutter
```

## Compilación y pruebas

```bash
cargo test --workspace
cargo build --release --workspace
```

Requiere `ffmpeg` en `PATH` para la reproducción de Radio en vivo y Streaming remoto (incluyendo AAC+, HLS e Icecast/SHOUTcast).
