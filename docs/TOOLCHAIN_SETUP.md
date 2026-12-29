# Preparación de Herramientas (Fedora Linux y Android)

En **Fase 0** (`ainsuca-cli` y `cargo test`) solo necesitas `rustc`, `cargo` y `gcc`, ya instalados en tu sistema Fedora 44.

Para avanzar a **Fase 1** (UI en **Flutter**, salida nativa `cpal`/PipeWire/ALSA, **MPRIS2** y compilación hacia **Android**), instala lo siguiente cuando decidas activar esa fase:

## 1. Librerías de desarrollo en Fedora 44 (audio nativo + UI escritorio)

```bash
sudo dnf install \
  pipewire-devel alsa-lib-devel pulseaudio-libs-devel \
  gtk3-devel clang cmake ninja-build xz-devel
```

## 2. `rustup` + targets Android

Actualmente `rustc`/`cargo` provienen del RPM de Fedora (`1.100.1`), que no incluye compilación cruzada a Android. Para compilar el núcleo Rust hacia `arm64-v8a` / `armeabi-v7a`:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk flutter_rust_bridge_codegen
```

## 3. Android NDK

Ya tienes Android SDK y JDK 17 en `~/.local/share/eclipsetv-toolchain/`. Puedes instalar el NDK allí mismo con `sdkmanager`:

```bash
~/.local/share/eclipsetv-toolchain/android-sdk/cmdline-tools/latest/bin/sdkmanager \
  "ndk;27.2.12479018"
```

## 4. Flutter SDK (Linux escritorio + Android)

Instala el canal `stable` de Flutter (por ejemplo en `~/.local/share/flutter`) y agrégalo al `PATH`. Verifica luego con:

```bash
flutter doctor
```
