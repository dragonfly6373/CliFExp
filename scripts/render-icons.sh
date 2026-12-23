#!/usr/bin/env bash
# Renders the desktop app icon (crates/clifexp/assets/icon/clifexp.svg) to the PNG sizes and the Windows .ico.
# png/clifexp-256.png is the window icon embedded by crates/clifexp/src/icon.rs. Needs ImageMagick 7 with librsvg. Usage: scripts/render-icons.sh
set -euo pipefail

dir="$(cd "$(dirname "$0")/.." && pwd)/crates/clifexp/assets/icon"
svg="$dir/clifexp.svg"
mkdir -p "$dir/png"
for size in 16 24 32 48 64 128 256 512; do
    magick -background none -density 768 "$svg" -resize "${size}x${size}" -strip "PNG32:$dir/png/clifexp-$size.png"
done
magick "$dir"/png/clifexp-{16,24,32,48,64,128,256}.png "$dir/clifexp.ico"
