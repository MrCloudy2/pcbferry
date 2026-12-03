#!/usr/bin/env bash
# Render icon.svg into the committed icons: PNGs (the window icon, the Linux package), the
# Windows .ico (embedded in pcbferry-app.exe, and the installer's) and the macOS .icns.
# Needs rsvg-convert (librsvg) and Python with Pillow. Run it after changing icon.svg.
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p icons
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
for n in 16 24 32 48 64 128 256 512 1024; do
    rsvg-convert -w "$n" -h "$n" icon.svg -o "$tmp/$n.png"
done
cp "$tmp/256.png" icons/pcbferry-256.png
python3 -I - "$tmp" icons <<'PY'
import sys
from pathlib import Path
from PIL import Image
src, out = Path(sys.argv[1]), Path(sys.argv[2])
# Each size drawn from the vector, not scaled down from one bitmap
sizes = [16, 24, 32, 48, 64, 128, 256]
imgs = [Image.open(src / f"{n}.png").convert("RGBA") for n in sizes]
imgs[-1].save(out / "pcbferry.ico", sizes=[(n, n) for n in sizes], append_images=imgs[:-1], bitmap_format="bmp")
big = Image.open(src / "1024.png").convert("RGBA")
big.save(out / "pcbferry.icns",
         append_images=[Image.open(src / f"{n}.png").convert("RGBA") for n in (16, 32, 64, 128, 256, 512)])
PY
ls -l icons
