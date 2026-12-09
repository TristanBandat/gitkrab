#!/bin/bash
# Makes the PNG and ICO versions of io.github.gitkrab.svg. Run it after
# changing the SVG, and commit the results. Needs rsvg-convert and Python.
set -euo pipefail
cd "$(dirname "$0")"

svg=io.github.gitkrab.svg
sizes="16 24 32 48 64 128 256"
for size in $sizes; do
    mkdir -p "hicolor/${size}x$size/apps"
    rsvg-convert -w "$size" -h "$size" "$svg" -o "hicolor/${size}x$size/apps/io.github.gitkrab.png"
done
# The program's icon on Windows: all sizes in one file, as PNG, which Windows
# reads since Vista. ImageMagick would store them uncompressed, 30 times larger.
python3 - $sizes <<'PY'
import struct, sys
sizes = [int(size) for size in sys.argv[1:]]
images = [open(f"hicolor/{s}x{s}/apps/io.github.gitkrab.png", "rb").read() for s in sizes]
offset = 6 + 16 * len(images)
header = struct.pack("<HHH", 0, 1, len(images))
for size, image in zip(sizes, images):
    # Width and height are single bytes; 0 means 256.
    header += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset)
    offset += len(image)
open("../../windows/gitkrab.ico", "wb").write(header + b"".join(images))
PY
