#!/usr/bin/env bash
# Regenerate every icon from assets/quibble.svg. Needs rsvg-convert (librsvg) and Python with Pillow.
set -euo pipefail
cd "$(dirname "$0")/.."
SVG=assets/quibble.svg
T=apps/quibble-app/src-tauri/icons
mkdir -p extension/icons "$T"
for s in 16 32 48 128; do rsvg-convert -w $s "$SVG" -o extension/icons/$s.png; done
rsvg-convert -w 32 "$SVG" -o "$T/32x32.png"
rsvg-convert -w 128 "$SVG" -o "$T/128x128.png"
rsvg-convert -w 256 "$SVG" -o "$T/128x128@2x.png"
rsvg-convert -w 512 "$SVG" -o "$T/icon.png"
rsvg-convert -w 1024 "$SVG" -o assets/quibble-1024.png
python3 - <<'PY'
from PIL import Image
im = Image.open("assets/quibble-1024.png").convert("RGBA")
t = "apps/quibble-app/src-tauri/icons/"
im.save(t + "icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
im.save(t + "icon.icns")
PY
cp "$SVG" ui/assets/quibble.svg
echo "icons regenerated"
