# Changelog

Todos los cambios relevantes de **Ainsuca** se documentan en este archivo.

## [0.1.0-alpha.0] — 2026-12-29

### Añadido
- **Integración MPRIS2 (D-Bus) en `ainsuca-desktop`:** servicio `org.mpris.MediaPlayer2.ainsuca` compatible con controles multimedia globales, KDE Plasma Media Player, **Plasma Flex Hub**, pantalla de bloqueo y `mpris-scrobbler` (incluye `mpris:artUrl` con portadas locales `file://` en caché y remotas `https://`, `PropertiesChanged`, `Seeked`, `Shuffle`, `LoopStatus`, `Volume`, `Raise` y `Quit`).
- **Socket IPC JSON-lines (`$XDG_RUNTIME_DIR/ainsuca.sock`, modo `0600`)** para control remoto local instantáneo.
- **CLI completo para agentes de IA y scripts (`ainsuca`):** `--json` global, `--socket`, control en vivo (`status`, `toggle`, `pause`, `resume`, `stop`, `next`, `prev`, `seek`, `volume`, `mute`, `shuffle`, `repeat`, `eq`, `preamp`, `rg`, `open`, `raise`, `quit`, `notify`, `ipc`), gestión de cola (`queue`), playlists (`playlist`), radio (`radio`), streaming y descargas (`stream`), letras (`lyrics`), información enriquecida (`info`) y descubrimiento (`discover`).
- **PWA multiplataforma (`apps/ainsuca-web/`):** aplicación web progresiva instalable (Obsidian Editorial, Radio Browser, SomaFM, Audius, HearThis.at, Archive.org, letras sincronizadas LRCLIB, ecualizador Web Audio de 10 bandas, Media Session API con portadas, `manifest.json` y Service Worker offline), lista para **GitHub Pages**.
- **Empaquetado Android WebView (`packaging/android/` + `scripts/build-android-apk.py`):** compilación directa de APK firmada sin Gradle (`aapt2 + javac + d8 + apksigner`).
- **Licencia MIT** (`LICENSE`), `Cargo.lock` versionado y flujos de **GitHub Actions** (`ci.yml`, `release.yml`, `pages.yml`).
- **Endurecimiento de seguridad y auditoría completa:** validación de URLs/esquemas, protección CRLF en cabeceras/ffmpeg, límites de tamaño HTTP, descargas atómicas sin sobrescritura, `busy_timeout` + índice único en SQLite, confirmación antes de borrados destructivos, pools separados + LRU en `CoverCache` y layout adaptable `360×600`.
