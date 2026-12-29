# Ainsuca

> *Ainsuca* — "el canto del ave" en muyscubum (lengua muisca).

Reproductor de música multiplataforma en desarrollo con núcleo en **Rust**, orientado primero a **reproducción local excelente** en **Linux Fedora** y **Android**, antes de extenderse a radio, streaming abierto (OpenSubsonic/Jellyfin), Web/PWA, Smart TVs y audio multi-sala.

**Estado actual:** `Fase 0 — Cimientos del núcleo Rust` (`v0.1.0-alpha.0`).  
**Licencia:** Por definir antes de la primera publicación pública.

## Estructura del Workspace

```text
ainsuca/
├── core/
│   ├── ainsuca-library/   # Escáner incremental, Lofty 0.26, parser .mood (Moodbar), SQLite + FTS5
│   ├── ainsuca-audio/     # Symphonia 0.6, EQ 10 bandas biquad, EBU R128, AudioSink (PipeWire / Null)
│   └── ainsuca-queue/     # Cola persistible, shuffle sin repetición, repeat, historial y undo/redo
├── apps/
│   └── ainsuca-cli/       # CLI de verificación y uso directo en Fase 0
└── docs/
    ├── ARCHITECTURE.md    # Diseño técnico y hoja de ruta Fase 0 → Fase 5
    └── TOOLCHAIN_SETUP.md # Instalación opcional de deps nativas (PipeWire/ALSA dev, rustup, NDK, Flutter)
```

## Requisitos mínimos (Fase 0)

- **Rust >= 1.89** (`rustc` y `cargo`) + `gcc` (probado en Fedora 44 con `rustc 1.100.1`).
- En Fedora, la salida de audio inmediata usa `pw-cat` (PipeWire, incluido por defecto) sin requerir paquetes `-devel` adicionales. Ver [docs/TOOLCHAIN_SETUP.md](docs/TOOLCHAIN_SETUP.md) para habilitar `cpal`/PipeWire nativo, Android NDK y Flutter en Fase 1.

## Uso rápido (CLI Fase 0)

```bash
# Compilar y ejecutar pruebas
cargo test --workspace

# Escanear una biblioteca local (incremental, ignora pistas sin cambios)
cargo run --release -p ainsuca-cli -- scan "/home/juan/Datos/Datos Juan/Music"

# Ver resumen de la biblioteca indexada
cargo run --release -p ainsuca-cli -- stats

# Búsqueda instantánea FTS5
cargo run --release -p ainsuca-cli -- search "ABBA"

# Visualizar Moodbar (.mood) en la terminal en color real (24-bit) o JSON
cargo run --release -p ainsuca-cli -- mood "Dancing Queen"
cargo run --release -p ainsuca-cli -- mood "Dancing Queen" --json

# Medir sonoridad EBU R128 / ReplayGain 2.0
cargo run --release -p ainsuca-cli -- loudness "/ruta/a/pista.flac"

# Reproducir audio local vía PipeWire (Ctrl+C para detener)
cargo run --release -p ainsuca-cli -- play "/ruta/a/pista.mp3" --volume 0.8
```

Por defecto la base de datos SQLite se guarda en `$XDG_DATA_HOME/ainsuca/library.db` (o `~/.local/share/ainsuca/library.db`), configurable con `--db <ruta>`.

## Hoja de ruta resumida

- **Fase 0 (actual):** Núcleo Rust (`library`, `audio`, `queue`), lectura nativa de `.mood`, SQLite FTS5, EBU R128, EQ 10 bandas, CLI funcional y verificación real sobre biblioteca de 22 GB.
- **Fase 1:** UI **Flutter** + `flutter_rust_bridge v2`, salida nativa PipeWire/ALSA (`cpal`), **MPRIS2** (Fedora), **MediaSession** + AAudio/Oboe (**Android**), gapless Dual-Deck completo.
- **Fase 2:** Escritorios adicionales (Windows/macOS), iOS, editor de tags, *Smart Playlists*, AutoEq y bit-perfect.
- **Fase 3:** Radio Browser, Podcasting 2.0, OpenSubsonic/Navidrome, Jellyfin, LRCLIB, ListenBrainz, Connect LAN.
- **Fase 4+:** Web/PWA + WASM, Smart TVs (Android TV, Tizen, webOS, tvOS, Roku), multi-sala (Sendspin/Snapcast), MIR local y stems.
