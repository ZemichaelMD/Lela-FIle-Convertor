#!/usr/bin/env bash
# Build a macOS .app with ffmpeg bundled in Contents/Resources/bin.
#
# Optional environment:
#   CODESIGN_IDENTITY   "Developer ID Application: …" (defaults to ad-hoc "-")
#   NOTARY_PROFILE      notarytool keychain profile name
#   MAKE_DMG=1          also produce dist/Lela File Convertor.dmg
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_NAME="Lela File Convertor"
BUNDLE_ID="com.lela.fileconvertor"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
BIN="$ROOT/target/release/lela-file-convertor"
FF_DIR="${LELA_FFMPEG_DIR:-$ROOT/vendor/ffmpeg/bin}"
DIST="$ROOT/dist"
APP="$DIST/$APP_NAME.app"

if [ ! -x "$FF_DIR/ffmpeg" ] || [ ! -x "$FF_DIR/ffprobe" ]; then
    printf 'error: bundled ffmpeg is missing.\nRun scripts/fetch_ffmpeg.sh first (or set LELA_FFMPEG_DIR).\n' >&2
    exit 1
fi

log() { printf '%s\n' "$*"; }

log "Building release binary…"
cargo build --release --manifest-path "$ROOT/Cargo.toml"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/bin"
cp "$BIN" "$APP/Contents/MacOS/$APP_NAME"
cp "$FF_DIR/ffmpeg" "$FF_DIR/ffprobe" "$APP/Contents/Resources/bin/"
chmod +x "$APP/Contents/MacOS/$APP_NAME" "$APP/Contents/Resources/bin/ffmpeg" "$APP/Contents/Resources/bin/ffprobe"

strip -x "$APP/Contents/MacOS/$APP_NAME" 2>/dev/null || true
strip -x "$APP/Contents/Resources/bin/ffmpeg" 2>/dev/null || true
strip -x "$APP/Contents/Resources/bin/ffprobe" 2>/dev/null || true

if [ -f "$ROOT/assets/icon.icns" ]; then
    cp "$ROOT/assets/icon.icns" "$APP/Contents/Resources/icon.icns"
    ICON_ENTRY='    <key>CFBundleIconFile</key><string>icon.icns</string>'
else
    ICON_ENTRY=''
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$APP_NAME</string>
    <key>CFBundleDisplayName</key><string>$APP_NAME</string>
    <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
    <key>CFBundleExecutable</key><string>$APP_NAME</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key><true/>
$ICON_ENTRY
</dict>
</plist>
PLIST

plutil -lint "$APP/Contents/Info.plist" >/dev/null

IDENTITY="${CODESIGN_IDENTITY:--}"
if [ "$IDENTITY" = "-" ]; then
    log "Signing ad-hoc (local use only)…"
    codesign --force --sign - "$APP/Contents/Resources/bin/ffmpeg"
    codesign --force --sign - "$APP/Contents/Resources/bin/ffprobe"
    codesign --force --sign - "$APP"
else
    log "Signing with $IDENTITY…"
    codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP/Contents/Resources/bin/ffmpeg"
    codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP/Contents/Resources/bin/ffprobe"
    codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP"
fi

if [ -n "${NOTARY_PROFILE:-}" ]; then
    log "Notarizing…"
    ditto -c -k --keepParent "$APP" "$DIST/$APP_NAME.zip"
    xcrun notarytool submit "$DIST/$APP_NAME.zip" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$APP"
fi

if [ "${MAKE_DMG:-0}" = "1" ]; then
    log "Building DMG…"
    DMG="$DIST/$APP_NAME.dmg"
    rm -f "$DMG"
    STAGE="$DIST/dmg-stage"
    rm -rf "$STAGE"
    mkdir -p "$STAGE"
    cp -R "$APP" "$STAGE/"
    ln -s /Applications "$STAGE/Applications"
    hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
    rm -rf "$STAGE"
    log "DMG: $DMG"
fi

log "App: $APP"
