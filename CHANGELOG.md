# Changelog

Todos los cambios relevantes de **Ainsuca** se documentan en este archivo.

## [0.2.0-beta.6] — 2026-12-30

### Añadido
- **Open Graph / WhatsApp, SEO, SEM y descubrimiento para agentes de IA (`site/`, `apps/ainsuca-web/`):**
  - Nuevas imágenes oficiales **`site/og-image.png`** (1200×630, 270 KB) y **`site/og-square.png`** (600×600) + favicons/iconos `192`/`512`/`apple-touch-icon`.
  - Etiquetas completas Open Graph (`og:image`, `og:image:secure_url`, dimensiones, `og:locale`), Twitter Cards (`summary_large_image`), `canonical`, `hreflang` y JSON-LD Schema.org (`WebSite`, `SoftwareApplication`, `FAQPage`).
  - Nuevos archivos **`site/manifest.webmanifest`**, **`site/robots.txt`**, **`site/sitemap.xml`**, **`site/llms.txt`** y **`site/llms-full.txt`**. Manifiesto enriquecido en `apps/ainsuca-web/manifest.json` (`ainsuca-pwa-v17`).
- **Restricción regional para Israel (`IL`):**
  - Nuevo `geo-guard.js` (landing, PWA y APK) y `core/ainsuca-online/src/region.rs` (Escritorio y CLI) que bloquean ejecución y reproducción ante zona horaria/locale o geo-IP de `IL`, además de **`packaging/cloudflare/geo-block-worker.js`** para bloqueo perimetral HTTP 451 si se usa dominio propio tras Cloudflare.
- **Soporte Windows 7 / 8 / 8.1 / 10 / 11 (compilado en GitHub Actions):**
  - Nuevo backend de audio nativo **WinMM (`waveOut`)** en `core/ainsuca-audio/src/sink.rs` (sin COM/WinRT, lectura volátil de `dw_flags`, funciona en Windows 7–11).
  - Guardas `#[cfg(unix)]` / `#[cfg(windows)]` en `zbus`/MPRIS, socket IPC, rutas `%LOCALAPPDATA%` / `%APPDATA%`, detección de idioma Win32 (`GetUserDefaultLocaleName`), apertura de logs/enlaces (`rundll32`) y `ffmpeg.exe` portable sin ventana de consola (`CREATE_NO_WINDOW`).
  - Ícono oficial `packaging/windows/ainsuca.ico` incrustado mediante `apps/ainsuca-desktop/build.rs` + `rc.exe`.
  - Release workflow: **`windows-release`** (`x86_64-pc-windows-msvc`, incluye `ffmpeg.exe`) y **`windows7-release`** (Rust nightly Tier 3 `x86_64-win7-windows-msvc` con `-Z build-std`).
- **Soporte Xbox One / Series X|S (`.appx` + PWA):**
  - `packaging/xbox/AppxManifest.xml`, tile assets (`StoreLogo`, `Square44x44`, `Square150x150`, `Square310x310`, `Wide310x150`, `SplashScreen`) y `scripts/build-xbox-msix.ps1` (empaquetado con `MakeAppx.exe` + firma autofirmada para sideload en Xbox Dev Mode).
  - Corregido reemplazo insensible a mayúsculas en `AppxManifest.xml` para preservar `<?xml version="1.0"?>`.
- Actualizados `site/index.html`, `README.md` y `updater.rs` (detección de assets Windows/Win7/Xbox). Android `versionCode="8"`.

## [0.2.0-beta.5] — 2026-12-30

### Corregido
- **Bloqueo/deadlock del motor de audio al cambiar desde streaming a otra canción o biblioteca local (`core/ainsuca-audio/src/stream.rs`):**
  - `FfmpegStreamReader::drop()` hacía `join()` del hilo lector mientras `self.rx` seguía vivo. Con buena conexión el canal acotado (`96` bloques ≈ 8.2 s) se llenaba y `tx.send()` bloqueaba permanentemente al hilo lector, congelando todo el motor de audio (`ainsuca-audio`) y dejando sin sonar pistas locales o nuevos streams.
  - Ahora se libera `self.rx.take()` **antes** de terminar `ffmpeg` y hacer `join()`, desbloqueando el hilo al instante. Se agregó `drop_does_not_deadlock_when_ring_buffer_is_full` como prueba de regresión.
- **Rechazo estricto de falsos positivos en resolución de streaming (`core/ainsuca-online/src/resolver.rs`, `apps/ainsuca-web/app.js`, `ainsuca-pwa-v16`):**
  - Eliminado el respaldo débil sin validación de artista (`score >= 30` / `weak_track`) que devolvió *Airbag — Redemption (Live)* para *Gackt — REDEMPTION (Live)* y *𝄞 — GACKT - U+K* para *Gackt — RETURNER (Live)*.
  - Nueva puerta estricta de **artista + título principal** con normalización de paréntesis/sufijos de versión y límites de palabra en MusicMP3 (solo valida artista contra `cand.artist`), Comunidad, Audius, HearThis y el extractor opcional `yt-dlp`. También replicada en PWA/APK (`matchesArtistTitleStrict`).
  - Nuevas pruebas unitarias de regresión para los casos reales reportados (*Gackt* y *This Mortal Coil*).
- **Duración, portada y álbum preservados en pistas resueltas desde Explorar (`apps/ainsuca-desktop/src/main.rs`):**
  - `BgEvent::ResolvedAudioReady` ahora conserva `duration_ms`, `artwork_url` y el nombre del álbum de `CatalogTrack` cuando el stream resuelto no los devuelve, evitando ver `0:55 / 0:00` en la barra de progreso.
- Android bumped a `versionCode="7"`.

## [0.2.0-beta.4] — 2026-12-30

### Cambiado / Corregido
- **Eliminación de marcas comerciales visibles:** removidas todas las menciones visibles a plataformas y marcas comerciales de terceros en la interfaz de Escritorio, PWA, Android APK, CLI, plugins, `README.md` y documentación (`Explorar` / `Catálogo global`, `Comunidad`, `Extractor externo (yt-dlp)`).
- **Explorar como vista principal de Streaming + resolución completa (adiós clips de 29s):**
  - Al abrir `Streaming` (en Escritorio y APK Android) se abre **`Explorar`** directamente.
  - `resolver.rs` y `apps/ainsuca-web/app.js` ahora priorizan **MusicMP3 ★** usando búsqueda completa (`fetch_musicmp3_catalog_full`), título limpio y exploración de hasta 2 álbumes coincidentes antes de recurrir a fuentes de respaldo. Las vistas previas de ~30 s se descartan si existe alternativa completa y, cuando son último recurso, se avisa explícitamente al usuario.
- **Transición automática de álbumes en streaming y buffer robusto (`ainsuca-audio`):**
  - Nueva cola remota de streaming en `ainsuca-desktop` (`stream_queue` + `stream_queue_idx`) y en `Explorar` de PWA/APK: pulsar una canción dentro de un álbum/playlist/tendencias encola la lista completa; **`Siguiente`**, **`Anterior`**, **`Repeat`** y **`Shuffle`** y el auto-avance al terminar cada canción ahora funcionan en streaming.
  - `FfmpegStreamReader` (`stream.rs`): hilo lector dedicado con **buffer en memoria de ~8 s** (pre-llenado rápido de ~425 ms), reconexión HTTP/HTTPS automática, captura de `stderr` para diagnóstico exacto y estado en vivo **`buffering` / `buffer_ms`** propagado a la UI (`RESOLVIENDO…`, `BUFFER · …ms`, `ERROR`). En Android, `MediaPlayer` ahora reporta `MEDIA_INFO_BUFFERING_START/END` y porcentaje.
- **Debug persistente y reporte de errores en PC:**
  - Nuevo `apps/ainsuca-desktop/src/logger.rs` (`~/.local/state/ainsuca/ainsuca.log`, rotación a `2 MiB`, salida a `stderr` con `--debug` o `AINSUCA_DEBUG=1`), tarjeta **7. Diagnóstico y reporte de errores** en Ajustes (`Copiar informe`, `Abrir log`, `Reportar error` en GitHub Issues, `Limpiar`), panel equivalente en PWA/APK y comando CLI **`ainsuca doctor`** (soporta `--json`).
- **Landing oficial + PWA en `/app/` (`pages.yml`):** nueva landing *Ainsuca Obsidian* en `site/` publicada en `https://juantomoo.github.io/AinsucaMusicPlayer/` con la PWA (`ainsuca-pwa-v15`) en `https://juantomoo.github.io/AinsucaMusicPlayer/app/` y enlace destacado desde `juantomoo.github.io`. Android `versionCode=6`.

## [0.2.0-beta.3] — 2026-12-30

### Cambiado / Añadido
- **Licencia MIT + No Capture (`MITNC-1.1`):** sustituida la licencia MIT por el texto oficial de `MIT + No Capture License (MITNC-1.1)` (`SPDX-License-Identifier: LicenseRef-MITNC-1.1`, *source-available*), permitiendo uso comercial/personal y modificación a partes no excluidas y restringiendo entidades de IA con bloqueos asimétricos de investigación o acceso VIP. Actualizados `Cargo.toml` y los 6 manifiestos de crates con `license-file`.
- **Internacionalización nativa (`es` / `en` / `pt`):**
  - Escritorio (`apps/ainsuca-desktop/src/i18n.rs` + `locales/{es,en,pt}.json` con test de paridad de claves y ausencia de `"temas"` en ES): detección automática de `LC_ALL`/`LC_MESSAGES`/`LANG`/`LANGUAGE`, persistencia en `ui.lang` y selector `Auto / Español / English / Português` en Ajustes.
  - PWA / Android (`apps/ainsuca-web/i18n.js`, `ainsuca-pwa-v14`): detección automática de `navigator.languages`/`navigator.language`, atributos `data-i18n*` en `index.html`, persistencia en `localStorage` y exposición de `lang`/`langPref` en `ainsucaGetDebugState()`.
  - CLI DevTools: soporte `--lang` en `ainsuca ui theme` y reporte `lang` / `lang_effective` en `ainsuca ui snapshot`.
- **Ajustes reorganizados en orden lógico (Escritorio, PWA y APK):**
  1. Biblioteca y carpetas locales (+ carpeta predeterminada de descargas y KPIs)
  2. Idioma y personalización visual
  3. Análisis de sonoridad (EBU R128 / ReplayGain 2.0) *(Escritorio)*
  4. Preferencias de escucha y gustos (100% local)
  5. Plugins opcionales (modular)
  6. Actualización remota
  7. Acerca de y licencia (`MITNC-1.1`)
- **Tooltips explicativos en todos los controles:** helper nativo `tip(...)` en Escritorio (`widgets.rs` + `tooltip_box_style` en `theme.rs`) y atributos `title` localizados en toda la PWA/APK.
- **Barras verticales ampliadas (+35%):** en pantallas estrechas (`< 700 px` Escritorio, `≤ 720 px` PWA/APK), la navegación superior y el reproductor inferior son ~35% más grandes y espaciados, con distribución en **3 filas** (`Moodbar` `20 px` / metadatos a ancho completo / transporte centrado `Play 46×46 px`).
- **Documentación enriquecida:** `README.md` renovado con banner y galería de marca SVG, badges, matriz multiplataforma y guía de licencia `MITNC-1.1`; nuevo `docs/I18N.md`; actualizados `docs/ARCHITECTURE.md`, `docs/DEVTOOLS.md` y `docs/TOOLCHAIN_SETUP.md`. Android `versionCode=5`.

## [0.2.0-beta.2] — 2026-12-30

### Cambiado / Añadido
- **Identidad visual oficial (SVG vectorial + multi-formato + splash screens):**
  - Nuevo emblema oficial de **Ainsuca** (cresta y pico de loro) y logotipo tipográfico **`AINSUCA / MUSIC PLAYER`** vectorizados con exactitud a partir del diseño original en `assets/brand/` (`ainsuca-mark.svg`, `ainsuca-icon.svg`, `ainsuca-round.svg`, `ainsuca-maskable.svg`, `ainsuca-monochrome.svg`, `ainsuca-wordmark.svg`, `ainsuca-splash-desktop.svg`, `ainsuca-splash-mobile.svg` y PNGs maestros).
  - **Respeto estricto a la paleta dinámica de la app:** el fondo oscuro usa `bg_base`/`--bg`, el plumaje y `MUSIC PLAYER` usan `accent`/`--accent`, y el pico/ojo/marco/`AINSUCA` usan `TEXT_PRIMARY`/`--text` (`#F7F4EF`).
  - **Desktop (`ainsuca-desktop`):** `widgets.rs` renderiza el SVG vectorial exacto cacheado y añade un splash screen al iniciar (se cierra automáticamente o con clic).
  - **Linux:** `packaging/linux/ainsuca.svg` + PNGs `hicolor/{64,128,256,512}x{size}/apps/ainsuca.png` instalados por `install-local.sh` y empaquetados en `release.yml`.
  - **PWA (`ainsuca-pwa-v13`):** logo inline y splash screen `#splash-screen` dinámicos, `favicon-32.png`, `icon-180.png`, iconos `maskable` (`192`/`512`) y `apple-touch-startup-image` (`1080×2400`, `1170×2532`, `1920×1080`).
  - **Android APK (`versionCode=4`):** iconos adaptativos vectoriales (`mipmap-anydpi-v26` + `monochrome`), `android:roundIcon`, mipmaps `mdpi`→`xxxhdpi`, icono de notificación monocromático `ic_stat_ainsuca.xml`, splash screen pre-Android 12 (`splash_background.xml`) y Android 12+ (`values-v31/styles.xml`).

## [0.2.0-beta.1] — 2026-12-30

### Añadido / Mejorado
- **DevTools y control autónomo de la GUI (`ainsuca ui` + `ainsuca mcp`):**
  - `apps/ainsuca-desktop/src/devtools.rs`: captura PNG nativa de la ventana vía `iced::window::screenshot` (funciona en Wayland y X11 sin diálogos de permiso), `ui_snapshot` estructurado completo, `resize`, `set_theme`, `ui_action` (dispara acciones reales de UI como `check_update`, `open_explore`, `stream_search`, `radio_category`, `queue_tab`, `stage_mode`) y buffer circular `ui_logs` de eventos/toasts/errores.
  - `apps/ainsuca-cli/src/devtools_cli.rs`: subcomandos `ainsuca ui snapshot|screenshot|resize|theme|action|logs` y servidor **MCP stdio JSON-RPC 2.0 (`ainsuca mcp`)** sin dependencias externas. Documentado en `docs/DEVTOOLS.md`.
  - `apps/ainsuca-web/app.js`: helper `window.ainsucaGetDebugState()` para inspección automatizada (PWA `ainsuca-pwa-v12`).
- **Servicio de reproducción en segundo plano Android (`AinsucaPlaybackService.java`):** `ForegroundService` (`mediaPlayback`) puro en Java sin AndroidX/Gradle con notificación `MediaStyle`, carátula asíncrona y botones `Anterior`/`Play-Pausa`/`Siguiente`/`Detener` para pantalla de bloqueo y ahorro de batería MIUI; permiso `POST_NOTIFICATIONS` en Android 13+. `WebView.setWebContentsDebuggingEnabled` restringido a builds `FLAG_DEBUGGABLE`.
- **Aceleración de `Explorar`:** consultas paralelas en `core/ainsuca-online/src/deezer.rs` (`std::thread::scope` para semillas + charts + detalles en paralelo) y en `apps/ainsuca-web/app.js` (`Promise.all`).
- **Identidad criptográfica propia y GitHub Actions Node 24:**
  - Nuevo **keystore de producción propio** (`CN=Ainsuca Music Player`, RSA 4096) fuera del repositorio y cargado en secretos de CI. *(Nota: al actualizar desde `v0.1.0-alpha.*` firmado con el keystore local anterior de EclipseTV, se requiere una única desinstalación/reinstalación limpia en Android).*
  - Actualizadas todas las acciones de `ci.yml`, `pages.yml` y `release.yml` a versiones compatibles con **Node 24** (`checkout@v7`, `setup-java@v6`, `upload-artifact@v7`, `download-artifact@v8`, `configure-pages@v6`, `upload-pages-artifact@v5`, `deploy-pages@v5`, `action-gh-release@v3`).

## [0.1.0-alpha.1] — 2026-12-29

### Añadido / Mejorado
- **Release multiplataforma completo en GitHub Actions (`release.yml`):** ahora compila y publica conjuntamente los binarios de **Linux x86_64** (`.tar.gz` + `.sha256`) y el **APK Android firmado** (`Ainsuca-android-*.apk` + `.sha256`) con `prerelease: false` para habilitar las actualizaciones remotas directas en ambos sistemas.
- **`scripts/build-android-apk.py` compatible con CI y firma consistente:** detecta `JAVA_HOME`, `ANDROID_SDK_ROOT`/`ANDROID_HOME`, variables de firma (`ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASS`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASS`) y genera `.apk.sha256`.
- **Actualizador Android endurecido (`MainActivity.java`):** revalida el host HTTPS de GitHub en cada redirección y guía al usuario si falta el permiso *Instalar apps desconocidas* (`canRequestPackageInstalls()`).
- **Icono lanzador Android actualizado** con el logotipo de loro (`ic_launcher.png`).

## [0.1.0-alpha.0] — 2026-12-29

### Añadido
- **Logotipo de loro dinámico, Explorar personalizado con descargas y actualización remota (Linux, Android APK y PWA):**
  - **Logo de loro dinámico al acento:** rediseñados `AinsucaLogo` (`widgets.rs`), `index.html` (SVG inline con `var(--accent)` / `var(--accent-light)`), `ainsuca.svg` (web y Linux) e íconos `icon-192.png` / `icon-512.png` para que el emblema sea un loro reconocible cuyo plumaje y aro cambien al instante con el color destacado elegido por el usuario.
  - **Explorar personalizado + descargas (`deezer.rs`, `explore.rs`, `app.js`):** algoritmo que usa la biblioteca local y reacciones/gustos (excluyendo `No me gusta` salvo en `Modo fiesta`) para priorizar artistas relacionados, álbumes recientes, canciones y playlists; cuando no hay música local ni reacciones se muestran únicamente las tendencias globales sin personalizar. Botones `↓` para descargar canciones, álbumes completos (`Descargar álbum`), discografías y playlists públicas directamente vía `AudioResolver` → cola de descargas.
  - **Actualización remota (`updater.rs`, `ApkFileProvider.java`, `sw.js`):** verificación contra GitHub Releases con comparación SemVer y verificación **SHA-256** (`ainsuca update check|apply` en CLI, tarjeta en Ajustes de Desktop con reemplazo atómico `.bak`), instalador in-app para Android APK (`REQUEST_INSTALL_PACKAGES` + `ApkFileProvider` propio sin Gradle) y Service Worker **network-first** (`ainsuca-pwa-v10`) con aviso de nueva versión PWA.
- **Búsqueda global sin filtros de género en MusicMP3, discografía completa por sección/año y descargas de álbum / en lote:**
  - `core/ainsuca-online/src/musicmp3.rs`: `fetch_musicmp3_catalog_full` permite desactivar los filtros de género (`None` / `"Sin filtro"`) e ignora cualquier categoría al buscar para consultar simultáneamente la **página de artista completa** (`Studio Albums`, `Singles / EP`, `Compilation albums`, `Lives`, `Remixes` con año exacto), `all=albums` y `all=songs`. Helpers `classify_streaming_item`, `extract_item_year` y `ReleaseCategory`.
  - `ainsuca-desktop` y `apps/ainsuca-web` / `packaging/android` (`ainsuca-pwa-v9`): pill **`Sin filtro`** (pulsar el género activo lo desactiva), filtros `Todo` / `Álbumes` / `Sencillos / EP` / `Compilaciones` / `Vivo / Remix` / `Canciones`, ordenamiento `Año ↓` / `Año ↑` / `A-Z` / `Duración`, resultados agrupados por sección con **`Descargar sección`**, botón **`Descargar álbum (N)`**, descarga directa `↓` en tarjetas de álbum y modo **`Seleccionar`** para descargar múltiples álbumes y canciones en lote (pool acotado de 2 descargas simultáneas también en Android con `ExecutorService`).
- **Cola de descargas con progreso en vivo e importación a Biblioteca:**
  - `core/ainsuca-online/src/http.rs`: `download_file_with_progress` con lectura de `Content-Length`, bloques de `32 KiB`, cancelación cooperativa (`AtomicBool` + borrado de `.part`) y test unitario.
  - `ainsuca-desktop`: nuevo módulo `downloads.rs` y pestaña **`Descargas (N)`** dentro de **`Cola`** (hasta 2 descargas simultáneas FIFO, progreso en vivo vía atomics, `Cancelar`, `Reintentar`, `Reintentar fallidas`, `Limpiar finalizadas`, `Reproducir` e **`Importar a Biblioteca`** con copia atómica e indexación SQLite). También respeta `paths.music_dirs` cuando `music_dir` heredado está vacío y expone `downloads` en el JSON IPC `status`.
  - `ainsuca-cli`: bandera `--import` en `ainsuca stream download` para descargar e indexar en un solo paso.
  - `apps/ainsuca-web` / `packaging/android` (`ainsuca-pwa-v8`): puente nativo `startDownload`, `cancelDownload` e `importDownloadToSaf` (escribe directo en la carpeta SAF seleccionada con actualización instantánea de `tracks_cache.json` o vía `MediaStore` sin permisos globales), botones `↓` en Streaming/Álbum/Sonar y panel **`Cola de descargas`** en `Cola`. Corregido filtro `ainsuca-local.invalid` en el borrado seguro de `No me gusta`.
- **Sistema de reacciones (`Favorito` / `Me gusta` / `No me gusta`), motor de gustos y `Modo fiesta`:**
  - `core/ainsuca-library`: tablas `track_reactions` y `playback_events` (tope 20.000), columna `playlists.party_mode` con migración segura, `track_uid` normalizado compartido entre biblioteca local y streaming, exportación/importación `ainsuca-taste.json`, motor `taste.rs` (decaimiento de 90 días, peso por evento, Moodbar, exclusión dura de `No me gusta` salvo `party_mode = true`, mezclas dinámicas por franja/mood/redescubrimiento), importación `.json` en `playlists.rs` y enriquecimiento opcional de etiquetas vía `lofty 0.26` (`enrich.rs`).
  - `ainsuca-desktop` y `apps/ainsuca-web`/APK: botones de reacción en `NowPlaying` y reproductor flotante, listas **`Favoritas`** y **`No me gusta`** (omitidas en automático, **nunca auto-eliminadas**, confirmación explícita en dos pasos para borrar archivos locales y **siempre disponibles para `Modo fiesta`**), toggle `Modo fiesta` y tarjeta de perfil de escucha con export/import JSON.
- **Catálogo universal de streaming, `AudioResolver` y plugins modulares (`yt-dlp` opcional):**
  - `core/ainsuca-online`: clientes `deezer.rs` (charts, búsqueda universal, artista/discografía/relacionados, álbum, playlists públicas), `musicbrainz.rs` (`1.1 s` rate-limit + Cover Art Archive + iTunes `1200×1200`), `soundcloud.rs` (APIv2), `resolver.rs` (cascada Local → MusicMP3 ★ → SoundCloud → Audius → HearThis → `yt-dlp` opcional), `plugins.rs` (registro JSON en `~/.config/ainsuca/plugins/` con verificación de compatibilidad por SO/binario) y `ytmusic.rs` (InnerTube `WEB_REMIX` sin Python + `yt-dlp` externo opcional en Linux; no incluido en APK Android).
  - `ainsuca-cli`: nuevos subcomandos `like`, `dislike`, `fav`, `unreact`, `taste`, `catalog`, `plugins`, `yt`, `resolve` y `enrich`.
  - `packaging/android`: puente `fetchDeezerJson` y `deleteDocumentUri` (SAF seguro bajo confirmación) + explorador Deezer y reacciones en `apps/ainsuca-web` (`ainsuca-pwa-v7`).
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
