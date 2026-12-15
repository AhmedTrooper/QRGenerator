#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${HOME}/.local"
BIN_DIR="${PREFIX}/bin"
APP_DIR="${PREFIX}/share/applications"
ICON_PNG_DIR="${PREFIX}/share/icons/hicolor/512x512/apps"
ICON_SVG_DIR="${PREFIX}/share/icons/hicolor/scalable/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_PNG_DIR" "$ICON_SVG_DIR"

install -m 0755 "${SCRIPT_DIR}/qrgenerator" "${BIN_DIR}/qrgenerator"
install -m 0644 "${SCRIPT_DIR}/share/applications/com.ahmedtrooper.qrgenerator.desktop" \
    "${APP_DIR}/com.ahmedtrooper.qrgenerator.desktop"
install -m 0644 "${SCRIPT_DIR}/share/icons/hicolor/512x512/apps/com.ahmedtrooper.qrgenerator.png" \
    "${ICON_PNG_DIR}/com.ahmedtrooper.qrgenerator.png"
install -m 0644 "${SCRIPT_DIR}/share/icons/hicolor/scalable/apps/com.ahmedtrooper.qrgenerator.svg" \
    "${ICON_SVG_DIR}/com.ahmedtrooper.qrgenerator.svg"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${PREFIX}/share/icons/hicolor" || true
fi

echo "Installed QRGenerator to ${BIN_DIR}/qrgenerator"
echo "Make sure ${BIN_DIR} is on your PATH."
