# Ainsuca

> *Ainsuca* — "el canto del ave" en muyscubum (lengua muisca).

Reproductor de música local **100% Rust puro**, con aplicación de escritorio nativa (**`ainsuca-desktop`**, construida con **Iced 0.14** + `wgpu`/`tiny-skia` en Wayland/X11) y herramientas CLI/TUI (**`ainsuca`**). Pensado primero para **reproducción local excelente en Linux Fedora**, con hoja de ruta hacia Android, radio, streaming abierto (OpenSubsonic/Jellyfin), Web/PWA y Smart TVs.

**Estado actual:** `v0.1.0-alpha.0` — App de escritorio nativa funcional en Fedora 44.  
**Licencia:** Por definir antes de la primera publicación pública.

## Aplicación de escritorio (`ainsuca-desktop`)

Estética **Obsidian Glass** con acento ámbar solar, acelerada por GPU (Wayland/X11) y sin dependencias GTK/WebKit:

- **Álbumes:** Grilla con **portadas reales** extraídas de MP3/FLAC (o `cover.jpg`/`folder.jpg`) con caché en disco `~/.cache/ainsuca/covers/` y vista de detalle por álbum.
- **Canciones:** Listado limpio con búsqueda **FTS5 en vivo sin tildes**, badges `FLAC`/`MP3`, ReplayGain y punto indicador de `.mood`.
- **Artistas:** Vista maestro-detalle con reproducción de toda la discografía del artista.
- **Cola:** Reordenar (`↑`/`↓`), quitar, vaciar, `Deshacer`/`Rehacer`, *Shuffle* Fisher-Yates y `Repeat` (`Off`/`All`/`One`).
- **Ecualizador:** 10 bandas Biquad (`31 Hz`–`16 kHz`), 5 presets (`Plano`, `Rock`, `Graves`, `Vocal`, `Electrónica`), **ReplayGain 2.0** con preamp y limitador anti-clipping.
- **Duplicados:** Informe visual de solo lectura (nunca borra archivos) que agrupa copias normalizadas y recomienda cuál conservar.
- **Biblioteca y Ajustes:** Escaneo incremental y **analizador masivo EBU R128** con barra de progreso, pausa/cancelación y **guardado incremental cada 25 pistas** en SQLite.
- **Barra de reproducción inferior:** Mini-portada, transporte completo, volumen/mute y **barra de progreso Moodbar cromática de 24 bits clicable y arrastrable** (`Canvas`).

### Lanzamiento en Fedora KDE Plasma

El repositorio incluye ícono SVG y lanzador `.desktop` en [packaging/linux/](packaging/linux/). Para abrirlo desde terminal o desde el menú de aplicaciones (**Ainsuca**):

```bash
# Ejecutar directamente
./target/release/ainsuca-desktop

# Instalar lanzador e ícono en el menú de aplicaciones
mkdir -p ~/.local/share/icons/hicolor/scalable/apps ~/.local/share/applications
cp packaging/linux/ainsuca.svg ~/.local/share/icons/hicolor/scalable/apps/ainsuca.svg
cp packaging/linux/ainsuca.desktop ~/.local/share/applications/ainsuca.desktop
```

Atajos en la app de escritorio: `Ctrl+F` (buscar), `Ctrl+→` / `Ctrl+←` (siguiente / anterior).

## Estructura del Workspace

```text
ainsuca/
├── core/
│   ├── ainsuca-library/   # Escáner incremental, Lofty 0.26, extract_cover_bytes, .mood, duplicados, SQLite + FTS5
│   ├── ainsuca-audio/     # Symphonia 0.6, EQ 10 bandas biquad, EBU R128 / ReplayGain 2.0, AudioSink (PipeWire / Null)
│   └── ainsuca-queue/     # Cola con shuffle sin repetición, repeat, historial y undo/redo
├── apps/
│   ├── ainsuca-desktop/   # App gráfica nativa para usuario final (Iced 0.14 + Image 0.25)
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

## CLI complementaria (`ainsuca`)

```bash
./target/release/ainsuca scan "/ruta/a/tu/musica"
./target/release/ainsuca stats
./target/release/ainsuca replaygain             # guarda cada 25 pistas (Ctrl+C conserva el avance)
./target/release/ainsuca duplicates --limit 20  # solo lectura
./target/release/ainsuca search "garcia"
./target/release/ainsuca mood "Dancing Queen"
./target/release/ainsuca tui
```

Base de datos por defecto: `$XDG_DATA_HOME/ainsuca/library.db` (`~/.local/share/ainsuca/library.db`). Caché de portadas: `~/.cache/ainsuca/covers/`.
