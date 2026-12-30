#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

if [[ -x "$ROOT/target/release/ainsuca-desktop" ]]; then
  install -m 755 "$ROOT/target/release/ainsuca-desktop" "$BIN_DIR/ainsuca-desktop"
  install -m 755 "$ROOT/target/release/ainsuca" "$BIN_DIR/ainsuca"
elif [[ -x "$ROOT/ainsuca-desktop" ]]; then
  install -m 755 "$ROOT/ainsuca-desktop" "$BIN_DIR/ainsuca-desktop"
  install -m 755 "$ROOT/ainsuca" "$BIN_DIR/ainsuca"
else
  echo "No se encontraron binarios release. Compila primero con: cargo build --release --workspace" >&2
  exit 1
fi

cp "$ROOT/packaging/linux/ainsuca.svg" "$ICON_DIR/ainsuca.svg"
if [[ -d "$ROOT/packaging/linux/icons/hicolor" ]]; then
  for sz in 64 128 256 512; do
    SRC_PNG="$ROOT/packaging/linux/icons/hicolor/${sz}x${sz}/apps/ainsuca.png"
    if [[ -f "$SRC_PNG" ]]; then
      DST_DIR="${HOME}/.local/share/icons/hicolor/${sz}x${sz}/apps"
      mkdir -p "$DST_DIR"
      cp "$SRC_PNG" "$DST_DIR/ainsuca.png"
    fi
  done
fi
sed "s|^Exec=.*|Exec=${BIN_DIR}/ainsuca-desktop|" \
  "$ROOT/packaging/linux/ainsuca.desktop" > "$APP_DIR/ainsuca.desktop"

command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APP_DIR" || true
echo "Ainsuca instalado en ${BIN_DIR} y lanzador actualizado en ${APP_DIR}/ainsuca.desktop"
