#!/bin/sh
# Prepares ffmpeg and ffprobe as a "sidecar" for Tauri (src-tauri/binaries) on macOS and Linux.
# It only copies them from an installed ffmpeg (macOS: brew install ffmpeg).
# A Homebrew ffmpeg depends on Homebrew's libraries, so the result runs on this computer only;
# a self-contained build for distribution comes with packaging.
# The binaries are not stored in git.
set -eu
triple=$(rustc -vV | sed -n 's/^host: //p')
dest="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/binaries"
mkdir -p "$dest"

for tool in ffmpeg ffprobe; do
    src=$(command -v "$tool" || true)
    if [ -z "$src" ]; then
        echo "Error: '$tool' is not installed. Run: brew install ffmpeg" >&2
        exit 1
    fi
    # follow links to the real file
    cp -fL "$src" "$dest/$tool-$triple"
    chmod +x "$dest/$tool-$triple"
    echo "$tool -> $dest/$tool-$triple"
done
