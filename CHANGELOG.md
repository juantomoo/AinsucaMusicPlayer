# Changelog

Todos los cambios relevantes de **Ainsuca** se documentan en este archivo.

## [0.1.0-alpha.0] — 2026-12-29

### Añadido
- **Carpetas múltiples explícitas en todos los reproductores (cero escaneo global del dispositivo):**
  - **Escritorio (`ainsuca-desktop`) y CLI (`ainsuca folders list|add|remove|scan`):** lista `paths.music_dirs` en SQLite; permite agregar varias carpetas o quitar cualquiera limpiando solo sus referencias en DB (archivos intactos).
  - **PWA (`apps/ainsuca-web/`):** selector de carpetas múltiples con persistencia en **IndexedDB** (`showDirectoryPicker`) y fallback `webkitdirectory`.
  - **Android APK (`packaging/android/`):** puente nativo **Storage Access Framework (`ACTION_OPEN_DOCUMENT_TREE`)** con permisos persistentes y caché asíncrona en segundo plano (`tracks_cache.json`), sin permisos `READ_MEDIA_AUDIO`/`READ_EXTERNAL_STORAGE`.
- **Motor de audio nativo Android y orden de navegación priorizado (Biblioteca local → Streaming → Radio):**
  - Se reemplazó el enrutamiento `createMediaElementSource` en WebView/PWA (causaba silencio digital por origen opaco/CORS) por **`MediaPlayer` + `AudioFocusRequest` + `MediaSession` + `android.media.audiofx.Equalizer`** nativos en `MainActivity.java` (con resolución directa de `content://` incluso desde sesiones restauradas previas y soporte `open_tab`/`ACTION_VIEW`).
  - Navegación reordenada a **Biblioteca local → Streaming → Radio** tanto en `apps/ainsuca-web`/APK (vista inicial `Biblioteca`, acceso directo `Explorar Stream` / `Ir a Radio`) como en el dock y barra móvil de `ainsuca-desktop`.
  - Corregido `TypeError` de `coverHtml()` al remover la imagen rota antes de leer `nextElementSibling`, y sincronizada la animación del visualizador con el estado nativo.
- **Paridad visual Ainsuca Obsidian, controles completos (`Shuffle` + `Repeat`) y fuentes nativas en Android (`MusicMP3 ★` + `SoundCloud`):**
  - `MainActivity.java` añade puente nativo sin CORS para **`MusicMP3 ★`** (11 categorías, búsqueda canciones → álbumes, vista detalle de álbum y reproducción `listen.musicmp3.ru` con `Referer`/`User-Agent` en `MediaPlayer.setDataSource`) y **`SoundCloud`** (APIv2 con `client_id` público y resolución lazy de stream `progressive`/`hls`).
  - Barra inferior de reproducción unificada con Linux en `apps/ainsuca-web` / APK (desktop y móvil `<= 720px`) y en `ainsuca-desktop` (`view_mobile_player`): **`Shuffle`, `Prev`, botón crema `Play/Pause`, `Next` y `Repeat` (`off`/`all`/`one`) siempre visibles**, además de barra de progreso tipo `MoodbarSeekBar` con onda `LIVE`.
  - Estilos `apps/ainsuca-web/styles.css`, `ainsuca.svg` y Ajustes alineados fielmente con `apps/ainsuca-desktop/src/theme.rs` (lienzo abierto transparente sobre halos Obsidian, 6 temas, 6 acentos, 3 estilos de superficie, 3 radios, oscuridad/toggle del fondo ambiental e intensidad de halos).
- **Persistencia de la cola y última pista entre sesiones:** `ainsuca-desktop` guarda y restaura `session.queue` (orden, pista actual, posición en ms y último item remoto) junto con volumen, mute, ReplayGain, preamp, EQ de 10 bandas, shuffle y repeat; `ainsuca-web` persiste su sesión en `localStorage`.
- **Integración MPRIS2 (D-Bus) en `ainsuca-desktop`:** servicio `org.mpris.MediaPlayer2.ainsuca` compatible con teclas multimedia globales, KDE Plasma Media Player, **Plasma Flex Hub** y `mpris-scrobbler` (incluye `mpris:artUrl`).
- **Socket IPC JSON-lines (`$XDG_RUNTIME_DIR/ainsuca.sock`, modo `0600`) y CLI completo con `--json` para agentes de IA y scripts.**
- **PWA publicada en GitHub Pages:** https://juantomoo.github.io/AinsucaMusicPlayer/
- **APK Android firmada (`scripts/build-android-apk.py`).**
- **Licencia MIT** (`LICENSE`), `Cargo.lock` versionado y workflows de **GitHub Actions** (`ci.yml`, `release.yml`, `pages.yml`).
- **Endurecimiento de seguridad y auditoría completa:** validación de URLs/esquemas, protección CRLF en cabeceras/ffmpeg, límites DoS HTTP, descargas atómicas sin sobrescritura, `busy_timeout` + índice único en SQLite, confirmación antes de borrados destructivos, pools separados + LRU en `CoverCache` y layout adaptable `360×600`.
