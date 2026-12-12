#!/usr/bin/env bash
# Construye Folio-<versión>-x86_64.AppImage. Requiere haber compilado antes:
#   cargo build --release
# Uso: packaging/build-appimage.sh
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
OUT="dist"
APPDIR="$OUT/Folio.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/scalable/apps" "$APPDIR/usr/share/metainfo"

install -m755 target/release/folio "$APPDIR/usr/bin/folio"
install -m644 packaging/folio.desktop "$APPDIR/usr/share/applications/folio.desktop"
install -m644 packaging/folio.desktop "$APPDIR/folio.desktop"
install -m644 assets/folio.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/folio.svg"
install -m644 assets/folio.svg "$APPDIR/folio.svg"
install -m644 packaging/io.github.AngelsxRod.Folio.metainfo.xml "$APPDIR/usr/share/metainfo/"

cat > "$APPDIR/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/folio" "$@"
RUN
chmod +x "$APPDIR/AppRun"

TOOL="${APPIMAGETOOL:-$OUT/appimagetool-x86_64.AppImage}"
if [ ! -x "$TOOL" ]; then
  mkdir -p "$OUT"
  curl -fsSL -o "$TOOL" \
    https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
  chmod +x "$TOOL"
fi

# APPIMAGE_EXTRACT_AND_RUN evita depender de FUSE (útil en CI y contenedores).
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" --no-appstream "$APPDIR" "$OUT/Folio-$VERSION-x86_64.AppImage"
echo "Listo: $OUT/Folio-$VERSION-x86_64.AppImage"
