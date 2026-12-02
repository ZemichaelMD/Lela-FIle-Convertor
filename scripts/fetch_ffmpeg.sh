#!/usr/bin/env bash
# Download a static ffmpeg + ffprobe into vendor/ffmpeg/bin so the app can bundle them.
# Override the source with:
#   LELA_FFMPEG_DIR=/path/to/dir/containing/ffmpeg/and/ffprobe
#   LELA_FFMPEG_ARCHIVE=/path/to/ffmpeg.zip
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${DEST:-$ROOT/vendor/ffmpeg/bin}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

log() { printf '%s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

install_pair_from_dir() {
    local dir="$1"
    local missing=0
    for bin in ffmpeg ffprobe; do
        local found
        found="$(find "$dir" -type f \( -name "$bin" -o -name "$bin.exe" \) | head -n 1)"
        if [ -z "$found" ]; then
            printf 'warning: %s not found under %s\n' "$bin" "$dir" >&2
            missing=1
            continue
        fi
        cp "$found" "$DEST/$bin"
        chmod +x "$DEST/$bin"
    done
    return "$missing"
}

mkdir -p "$DEST"

if [ -n "${LELA_FFMPEG_DIR:-}" ]; then
    install_pair_from_dir "$LELA_FFMPEG_DIR" ||
        fail "LELA_FFMPEG_DIR must contain both ffmpeg and ffprobe"
elif [ -n "${LELA_FFMPEG_ARCHIVE:-}" ]; then
    [ -f "$LELA_FFMPEG_ARCHIVE" ] || fail "archive not found: $LELA_FFMPEG_ARCHIVE"
    case "$LELA_FFMPEG_ARCHIVE" in
        *.zip) unzip -q "$LELA_FFMPEG_ARCHIVE" -d "$TMP/extract" ;;
        *) mkdir -p "$TMP/extract"; tar -xf "$LELA_FFMPEG_ARCHIVE" -C "$TMP/extract" ;;
    esac
    install_pair_from_dir "$TMP/extract" || fail "archive did not contain both binaries"
else
    OS="$(uname -s)"
    ARCH="$(uname -m)"
    case "$OS-$ARCH" in
        Darwin-arm64) PLATFORM=macos/arm64 ;;
        Linux-x86_64) PLATFORM=linux/amd64 ;;
        Linux-aarch64 | Linux-arm64) PLATFORM=linux/arm64 ;;
        *)
            fail "No automatic static build for $OS-$ARCH. Set LELA_FFMPEG_ARCHIVE=/path/to/archive or LELA_FFMPEG_DIR=/path/to/bin."
            ;;
    esac

    BASE="https://ffmpeg.martin-riedl.de/redirect/latest/$PLATFORM/release"
    for bin in ffmpeg ffprobe; do
        log "Downloading $bin for $PLATFORM…"
        curl -fL --retry 3 --connect-timeout 20 -o "$TMP/$bin.zip" "$BASE/$bin.zip"
        mkdir -p "$TMP/$bin-unpack"
        unzip -q "$TMP/$bin.zip" -d "$TMP/$bin-unpack"
        found="$(find "$TMP/$bin-unpack" -type f -name "$bin" | head -n 1)"
        [ -n "$found" ] || fail "downloaded archive did not contain $bin"
        cp "$found" "$DEST/$bin"
        chmod +x "$DEST/$bin"
    done
fi

for bin in ffmpeg ffprobe; do
    [ -x "$DEST/$bin" ] || fail "missing $DEST/$bin"
    "$DEST/$bin" -version >/dev/null 2>&1 || fail "$DEST/$bin is not runnable on this machine"
done

log "ffmpeg:  $("$DEST/ffmpeg" -version 2>/dev/null | head -n 1)"
log "ffprobe: $("$DEST/ffprobe" -version 2>/dev/null | head -n 1)"
log "Installed into $DEST"
