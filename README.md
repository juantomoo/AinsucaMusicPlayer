# Ainsuca

> *Ainsuca* — "el canto del ave" en muyscubum (lengua muisca).

Reproductor de música multiplataforma en desarrollo con núcleo en **Rust puro**, orientado primero a **reproducción local excelente** en **Linux Fedora** (con planes de expansión a **Android**, radio, streaming abierto OpenSubsonic/Jellyfin, Web/PWA, Smart TVs y audio multi-sala).

**Estado actual:** `Fase 0.5 — Reproductor local interactivo en Rust puro` (`v0.1.0-alpha.0`).  
**Licencia:** Por definir antes de la primera publicación pública.

## Estructura del Workspace

```text
ainsuca/
├── core/
│   ├── ainsuca-library/   # Escáner incremental, Lofty 0.26, parser .mood (Moodbar), duplicados, SQLite + FTS5
│   ├── ainsuca-audio/     # Symphonia 0.6, EQ 10 bandas biquad, EBU R128 / ReplayGain 2.0, AudioSink (PipeWire / Null)
│   └── ainsuca-queue/     # Cola persistible, shuffle sin repetición, repeat, historial y undo/redo
├── apps/
│   └── ainsuca-cli/       # CLI + reproductor interactivo de terminal (`ainsuca tui`) con Ratatui
└── docs/
    ├── ARCHITECTURE.md    # Diseño técnico y hoja de ruta Fase 0 → Fase 5
    └── TOOLCHAIN_SETUP.md # Instalación opcional de deps nativas (PipeWire/ALSA dev, rustup, NDK, Flutter)
```

## Requisitos mínimos (Rust puro)

- **Rust >= 1.89** (`rustc` y `cargo`) + `gcc` (probado en Fedora 44 con `rustc 1.100.1`).
- En Fedora, la salida de audio inmediata usa `pw-cat` (PipeWire, incluido por defecto) sin requerir paquetes `-devel` adicionales. Ver [docs/TOOLCHAIN_SETUP.md](docs/TOOLCHAIN_SETUP.md) para habilitar `cpal`/PipeWire nativo, Android NDK y Flutter cuando decidas dar el salto gráfico.

## Uso rápido

```bash
# Compilar y ejecutar pruebas unitarias (15/15)
cargo test --workspace

# Escanear una biblioteca local (incremental, ignora pistas sin cambios)
cargo run --release -p ainsuca-cli -- scan "/home/juan/Datos/Datos Juan/Music"

# Abrir el reproductor interactivo de terminal (Moodbar 24-bit, FTS5, cola, EQ)
cargo run --release -p ainsuca-cli -- tui

# Ver resumen de la biblioteca indexada
cargo run --release -p ainsuca-cli -- stats

# Detectar pistas duplicadas (solo lectura; nunca borra archivos)
cargo run --release -p ainsuca-cli -- duplicates --limit 20
cargo run --release -p ainsuca-cli -- duplicates --json

# Analizar sonoridad EBU R128 en paralelo y guardar ReplayGain 2.0 en SQLite
cargo run --release -p ainsuca-cli -- replaygain --limit 50
cargo run --release -p ainsuca-cli -- replaygain   # toda la biblioteca pendiente

# Búsqueda instantánea FTS5 (sin tildes)
cargo run --release -p ainsuca-cli -- search "garcia"

# Visualizar Moodbar (.mood) en la terminal en color real (24-bit) o JSON
cargo run --release -p ainsuca-cli -- mood "Dancing Queen"
cargo run --release -p ainsuca-cli -- mood "Dancing Queen" --json

# Medir sonoridad EBU R128 de una pista puntual
cargo run --release -p ainsuca-cli -- loudness "/ruta/a/pista.flac"

# Reproducir audio local vía PipeWire (con ReplayGain desde DB, EQ y shuffle)
cargo run --release -p ainsuca-cli -- play "/ruta/a/pista.mp3" --volume 0.8 --replaygain
```

### Atajos del reproductor TUI (`ainsuca tui`)

| Tecla | Acción |
|---|---|
| `/` | Buscar en vivo (FTS5 sin tildes) |
| `Enter` | Reproducir pista seleccionada |
| `Space` | Pausar / Reanudar |
| `n` / `p` | Siguiente / Anterior (reinicia si lleva > 3 s) |
| `←` / `→` | Retroceder / Avanzar 5 s (en EQ: cambiar banda) |
| `↑` / `↓` o `j` / `k` | Navegar lista (en EQ: ±1 dB) |
| `+` / `-` | Volumen ±5% |
| `s` / `r` / `g` | Shuffle · Repeat (`Off`/`All`/`One`) · ReplayGain on/off |
| `a` / `A` | Agregar a la cola / Reproducir siguiente |
| `d` / `u` / `U` | Quitar de cola · Undo · Redo |
| `Tab` / `e` | Cambiar vista (`Biblioteca` / `Cola` / `EQ`) · Atajo a EQ |
| `1`–`5` (en EQ) | Presets: Plano, Rock, Graves, Vocal, Electrónica |
| `q` | Detener y salir limpiamente |

Por defecto la base de datos SQLite se guarda en `$XDG_DATA_HOME/ainsuca/library.db` (o `~/.local/share/ainsuca/library.db`), configurable con `--db <ruta>`.
