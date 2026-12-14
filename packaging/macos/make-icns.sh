#!/usr/bin/env bash
# Regenera packaging/macos/folio.icns a partir de folio-macos.svg (solo en macOS).
# Uso: packaging/macos/make-icns.sh
set -euo pipefail
cd "$(dirname "$0")"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
SET="$WORK/folio.iconset"
mkdir -p "$SET"
swiftc -O render-icon.swift -o "$WORK/render-icon"
for s in 16 32 128 256 512; do
  "$WORK/render-icon" folio-macos.svg "$SET/icon_${s}x${s}.png" "$s"
  "$WORK/render-icon" folio-macos.svg "$SET/icon_${s}x${s}@2x.png" "$((s * 2))"
done
iconutil -c icns "$SET" -o folio.icns
echo "Listo: packaging/macos/folio.icns"
