# Changelog

Todos los cambios relevantes de **Ainsuca** se documentan en este archivo.

## [0.1.0-alpha.0] — 2026-12-29

### Añadido
- **Carpetas múltiples explícitas en todos los reproductores (cero escaneo global del dispositivo):**
  - **Escritorio (`ainsuca-desktop`) y CLI (`ainsuca folders list|add|remove|scan`):** lista `paths.music_dirs` en SQLite; permite agregar varias carpetas o quitar cualquiera limpiando solo sus referencias en DB (archivos intactos).
  - **PWA (`apps/ainsuca-web/`):** selector de carpetas múltiples con persistencia en **IndexedDB** (`showDirectoryPicker`) y fallback `webkitdirectory`.
  - **Android APK (`packaging/android/`):** puente nativo **Storage Access Framework (`ACTION_OPEN_DOCUMENT_TREE`)** con permisos persistentes y proxy interno `shouldInterceptRequest` (`HTTP 206` para *seek*), sin permisos `READ_MEDIA_AUDIO`/`READ_EXTERNAL_STORAGE`.
- **Persistencia de la cola y última pista entre sesiones:** `ainsuca-desktop` guarda y restaura `session.queue` (orden, pista actual, posición en ms y último item remoto) junto con volumen, mute, ReplayGain, preamp, EQ de 10 bandas, shuffle y repeat; `ainsuca-web` persiste su sesión en `localStorage`.
- **Integración MPRIS2 (D-Bus) en `ainsuca-desktop`:** servicio `org.mpris.MediaPlayer2.ainsuca` compatible con teclas multimedia globales, KDE Plasma Media Player, **Plasma Flex Hub** y `mpris-scrobbler` (incluye `mpris:artUrl`).
- **Socket IPC JSON-lines (`$XDG_RUNTIME_DIR/ainsuca.sock`, modo `0600`) y CLI completo con `--json` para agentes de IA y scripts.**
- **PWA publicada en GitHub Pages:** https://juantomoo.github.io/AinsucaMusicPlayer/
- **APK Android firmada (`scripts/build-android-apk.py`).**
- **Licencia MIT** (`LICENSE`), `Cargo.lock` versionado y workflows de **GitHub Actions** (`ci.yml`, `release.yml`, `pages.yml`).
- **Endurecimiento de seguridad y auditoría completa:** validación de URLs/esquemas, protección CRLF en cabeceras/ffmpeg, límites DoS HTTP, descargas atómicas sin sobrescritura, `busy_timeout` + índice único en SQLite, confirmación antes de borrados destructivos, pools separados + LRU en `CoverCache` y layout adaptable `360×600`.
