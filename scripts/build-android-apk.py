#!/usr/bin/env python3
"""Compila Ainsuca para Android (org.ainsuca.player) sin Gradle usando aapt2 + javac + d8 + apksigner."""
import hashlib
import os
import pathlib
import re
import shutil
import subprocess
import zipfile

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
ANDROID_DIR = REPO_ROOT / "packaging" / "android"
WEB_DIR = REPO_ROOT / "apps" / "ainsuca-web"
BUILD_DIR = ANDROID_DIR / "build"
DIST_DIR = REPO_ROOT / "dist"
TOOLCHAIN = pathlib.Path.home() / ".local" / "share" / "eclipsetv-toolchain"


def resolve_jdk_home() -> pathlib.Path | None:
    for candidate in (
        os.environ.get("JAVA_HOME"),
        str(TOOLCHAIN / "jdk-17"),
    ):
        if candidate and (pathlib.Path(candidate) / "bin" / "javac").is_file():
            return pathlib.Path(candidate)
    javac = shutil.which("javac")
    if javac:
        return pathlib.Path(javac).resolve().parent.parent
    return None


def resolve_sdk_dir() -> pathlib.Path:
    for candidate in (
        os.environ.get("ANDROID_SDK_ROOT"),
        os.environ.get("ANDROID_HOME"),
        str(TOOLCHAIN / "android-sdk"),
    ):
        if candidate and pathlib.Path(candidate).is_dir():
            return pathlib.Path(candidate)
    return TOOLCHAIN / "android-sdk"


def resolve_build_tools(sdk_dir: pathlib.Path) -> pathlib.Path:
    preferred = sdk_dir / "build-tools" / "34.0.0"
    if preferred.is_dir():
        return preferred
    bt_root = sdk_dir / "build-tools"
    if bt_root.is_dir():
        candidates = sorted(
            (p for p in bt_root.iterdir() if p.is_dir() and (p / "aapt2").is_file()),
            key=lambda p: p.name,
            reverse=True,
        )
        for c in candidates:
            if c.name.startswith("34."):
                return c
        if candidates:
            return candidates[0]
    return preferred


AINSUCA_SIGNING_DIR = pathlib.Path.home() / ".local" / "share" / "ainsuca-signing"


def _read_env_file(path: pathlib.Path) -> dict[str, str]:
    out: dict[str, str] = {}
    if not path.is_file():
        return out
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        out[k.strip()] = v.strip()
    return out


def resolve_signing() -> tuple[pathlib.Path, str, str, str]:
    file_env = _read_env_file(AINSUCA_SIGNING_DIR / "keystore.env")
    ks_env = os.environ.get("ANDROID_KEYSTORE_PATH") or file_env.get("ANDROID_KEYSTORE_PATH")
    if ks_env:
        keystore = pathlib.Path(ks_env)
    elif (AINSUCA_SIGNING_DIR / "ainsuca-release.keystore").is_file():
        keystore = AINSUCA_SIGNING_DIR / "ainsuca-release.keystore"
    else:
        keystore = TOOLCHAIN / "debug.keystore"
    ks_pass = (
        os.environ.get("ANDROID_KEYSTORE_PASS")
        or file_env.get("ANDROID_KEYSTORE_PASS")
        or "android"
    )
    key_alias = (
        os.environ.get("ANDROID_KEY_ALIAS")
        or file_env.get("ANDROID_KEY_ALIAS")
        or "androiddebugkey"
    )
    key_pass = (
        os.environ.get("ANDROID_KEY_PASS")
        or file_env.get("ANDROID_KEY_PASS")
        or ks_pass
    )
    return keystore, ks_pass, key_alias, key_pass


JDK_HOME = resolve_jdk_home()
JDK_BIN = (JDK_HOME / "bin") if JDK_HOME else pathlib.Path("")
SDK_DIR = resolve_sdk_dir()
BUILD_TOOLS = resolve_build_tools(SDK_DIR)
PLATFORM_JAR = SDK_DIR / "platforms" / "android-34" / "android.jar"
KEYSTORE, KS_PASS, KEY_ALIAS, KEY_PASS = resolve_signing()


def run(cmd, env=None):
    safe = [re.sub(r"^pass:.*", "pass:***", str(c)) for c in cmd]
    print("+", " ".join(safe))
    subprocess.run([str(c) for c in cmd], check=True, env=env)


def ensure_keystore():
    if KEYSTORE.exists():
        return
    KEYSTORE.parent.mkdir(parents=True, exist_ok=True)
    keytool = (JDK_BIN / "keytool") if JDK_HOME else pathlib.Path("keytool")
    run([
        keytool,
        "-genkeypair", "-v",
        "-keystore", KEYSTORE,
        "-storepass", KS_PASS,
        "-alias", KEY_ALIAS,
        "-keypass", KEY_PASS,
        "-keyalg", "RSA",
        "-keysize", "2048",
        "-validity", "10000",
        "-dname", "CN=Ainsuca,O=Ainsuca,C=CO",
    ])


def read_version() -> str:
    txt = (ANDROID_DIR / "AndroidManifest.xml").read_text(encoding="utf-8")
    m = re.search(r'android:versionName="([^"]+)"', txt)
    return m.group(1) if m else "0.1.0"


def prepare_icons():
    res_mipmap = ANDROID_DIR / "res" / "mipmap-xxxhdpi"
    res_mipmap.mkdir(parents=True, exist_ok=True)
    icon_src = WEB_DIR / "icons" / "icon-192.png"
    shutil.copy2(icon_src, res_mipmap / "ic_launcher.png")


def write_sha256(file_path: pathlib.Path) -> pathlib.Path:
    digest = hashlib.sha256()
    with file_path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            digest.update(chunk)
    sha_path = file_path.with_name(f"{file_path.name}.sha256")
    sha_path.write_text(f"{digest.hexdigest()}  {file_path.name}\n", encoding="utf-8")
    return sha_path


def main():
    if not PLATFORM_JAR.exists() or not BUILD_TOOLS.exists():
        raise SystemExit(
            f"Falta Android SDK en {SDK_DIR}. Instala platforms;android-34 y build-tools;34.0.0."
        )

    env = os.environ.copy()
    if JDK_HOME:
        env["JAVA_HOME"] = str(JDK_HOME)
        env["PATH"] = f"{JDK_BIN}:{env.get('PATH', '')}"

    ensure_keystore()
    prepare_icons()

    if BUILD_DIR.exists():
        shutil.rmtree(BUILD_DIR)
    for sub in ("gen", "obj", "dex", "compiled_res"):
        (BUILD_DIR / sub).mkdir(parents=True)

    www_out = BUILD_DIR / "assets" / "www"
    shutil.copytree(WEB_DIR, www_out)

    compiled_zip = BUILD_DIR / "compiled_res" / "res.zip"
    run([BUILD_TOOLS / "aapt2", "compile", "--dir", ANDROID_DIR / "res", "-o", compiled_zip])

    unsigned_apk = BUILD_DIR / "unsigned.apk"
    run([
        BUILD_TOOLS / "aapt2", "link",
        "-o", unsigned_apk,
        "-I", PLATFORM_JAR,
        "--manifest", ANDROID_DIR / "AndroidManifest.xml",
        "-A", BUILD_DIR / "assets",
        "--java", BUILD_DIR / "gen",
        "--min-sdk-version", "26",
        "--target-sdk-version", "34",
        "--auto-add-overlay",
        compiled_zip,
    ])

    java_files = sorted(ANDROID_DIR.glob("src/**/*.java")) + sorted((BUILD_DIR / "gen").glob("**/*.java"))
    javac_bin = (JDK_BIN / "javac") if JDK_HOME else pathlib.Path("javac")
    run([
        javac_bin,
        "-encoding", "UTF-8",
        "-source", "1.8",
        "-target", "1.8",
        "-cp", PLATFORM_JAR,
        "-d", BUILD_DIR / "obj",
        *java_files,
    ], env=env)

    class_files = sorted((BUILD_DIR / "obj").glob("**/*.class"))
    run([
        BUILD_TOOLS / "d8",
        "--min-api", "26",
        "--lib", PLATFORM_JAR,
        "--output", BUILD_DIR / "dex",
        *class_files,
    ], env=env)

    dex_file = BUILD_DIR / "dex" / "classes.dex"
    with zipfile.ZipFile(unsigned_apk, "a", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.write(dex_file, arcname="classes.dex")

    aligned_apk = BUILD_DIR / "aligned.apk"
    DIST_DIR.mkdir(parents=True, exist_ok=True)
    ver = read_version()
    final_apk = DIST_DIR / f"Ainsuca-android-v{ver}.apk"
    run([BUILD_TOOLS / "zipalign", "-f", "4", unsigned_apk, aligned_apk])
    run([
        BUILD_TOOLS / "apksigner", "sign",
        "--ks", KEYSTORE,
        "--ks-key-alias", KEY_ALIAS,
        "--ks-pass", f"pass:{KS_PASS}",
        "--key-pass", f"pass:{KEY_PASS}",
        "--out", final_apk,
        aligned_apk,
    ], env=env)
    run([BUILD_TOOLS / "apksigner", "verify", "--verbose", final_apk], env=env)
    sha_path = write_sha256(final_apk)
    print(f"\n[OK] APK listo: {final_apk} ({final_apk.stat().st_size:,} bytes)")
    print(f"[OK] SHA-256: {sha_path}")


if __name__ == "__main__":
    main()
