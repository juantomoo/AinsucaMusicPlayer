# Preparación de Herramientas (Fedora Linux, Android y PWA)

## 1. Requisitos base (Desktop y CLI en Fedora 44)

Ya incluidos si compilas con `rustc`/`cargo` del sistema:
- `rustc` / `cargo` (>= 1.89)
- `gcc`, `pkg-config`, `openssl-devel`, `dbus-devel`
- `ffmpeg` (para Radio en vivo y Streaming remoto)
- `pw-cat` (`pipewire-utils`, para salida de audio en Linux)

Para compilar `ainsuca-desktop` y `ainsuca` en modo release e instalarlos en `~/.local/bin/`:

```bash
cargo build --release --workspace --locked
./packaging/linux/install-local.sh
```

## 2. APK Android (`org.ainsuca.player`, sin Gradle)

El script [scripts/build-android-apk.py](../scripts/build-android-apk.py) compila la app Android WebView + puente SAF (`ACTION_OPEN_DOCUMENT_TREE`, sin escaneo global del teléfono) usando `aapt2`, `javac`, `d8`, `zipalign` y `apksigner` desde `~/.local/share/eclipsetv-toolchain/`:

- JDK 17 (`jdk-17/`)
- Android SDK `platforms;android-34` y `build-tools;34.0.0`
- Keystore propio de producción (`~/.local/share/ainsuca-signing/ainsuca-release.keystore` + `keystore.env` modo `0600`, cargado en GitHub Actions Secrets `ANDROID_KEYSTORE_*`). Si no existe, usa variables de entorno o fallback local.

```bash
python3 scripts/build-android-apk.py
adb install -r dist/Ainsuca-android-v0.2.0-beta.4.apk
```

> **Nota para teléfonos Xiaomi / Redmi (MIUI / HyperOS):** para instalar por `adb install`, activa **Depuración USB** y **Instalar vía USB** en *Opciones de desarrollador* con la pantalla desbloqueada. Si MIUI bloquea `INSTALL_FAILED_USER_RESTRICTED`, abre el archivo `Ainsuca-android-v0.2.0-beta.4.apk` desde la carpeta *Descargas* del teléfono.

## 3. Landing y PWA (GitHub Pages)

No requiere bundler: `.github/workflows/pages.yml` publica la **landing oficial** (`site/`) en `/` y la **PWA** (`apps/ainsuca-web/`) en `/app/`:

- Landing: https://juantomoo.github.io/AinsucaMusicPlayer/
- PWA: https://juantomoo.github.io/AinsucaMusicPlayer/app/

Validación local de sintaxis:

```bash
node --check apps/ainsuca-web/i18n.js
node --check apps/ainsuca-web/app.js
node --check apps/ainsuca-web/sw.js
node --check apps/ainsuca-web/taste.js
python3 -m py_compile scripts/build-android-apk.py
```

## 4. Futuro cliente Android nativo en Rust (`OboeSink` + `flutter_rust_bridge`)

Cuando se pase del wrapper Android actual al motor nativo Rust en móvil:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add aarch64-linux-android armv7-linux-androideabi
cargo install cargo-ndk
```
