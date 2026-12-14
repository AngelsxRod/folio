#!/usr/bin/env bash
# Construye dist/Folio.app y dist/Folio-<versión>-macos-<arquitectura>.dmg (solo en macOS).
#
# Uso:
#   packaging/macos/build-app.sh             # arquitectura de esta Mac
#   packaging/macos/build-app.sh --universal # Apple Silicon + Intel en un solo binario
#
# Firma: por defecto ad hoc (basta para usarla en esta Mac). Para distribuirla sin
# avisos de Gatekeeper, define SIGN_IDENTITY="Developer ID Application: …" y, tras
# crear el .dmg, notarízalo con `xcrun notarytool submit … --wait` y `xcrun stapler`.
set -euo pipefail
cd "$(dirname "$0")/../.."

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
OUT="dist"
APP="$OUT/Folio.app"
export MACOSX_DEPLOYMENT_TARGET=11.0

if [ "${1:-}" = "--universal" ]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin
  mkdir -p target/universal
  lipo -create -output target/universal/folio \
    target/aarch64-apple-darwin/release/folio target/x86_64-apple-darwin/release/folio
  BIN=target/universal/folio
  ARCH=universal
else
  cargo build --release
  BIN=target/release/folio
  ARCH="$(uname -m)"
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m755 "$BIN" "$APP/Contents/MacOS/folio"
sed "s/@VERSION@/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
install -m644 packaging/macos/folio.icns "$APP/Contents/Resources/folio.icns"
printf 'APPL????' > "$APP/Contents/PkgInfo"
plutil -lint "$APP/Contents/Info.plist" >/dev/null

if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$APP"
else
  codesign --force --sign - "$APP"
fi
codesign --verify --strict "$APP"

# Imagen de disco con el atajo a /Applications para arrastrar e instalar.
DMG="$OUT/Folio-$VERSION-macos-$ARCH.dmg"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -quiet -volname "Folio $VERSION" -srcfolder "$STAGE" -fs HFS+ -format UDZO "$DMG"
if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --sign "$SIGN_IDENTITY" --timestamp "$DMG"
fi
echo "Listo: $APP"
echo "Listo: $DMG"
