#!/usr/bin/env bash
# Regenerate packaging/icon.{png,icns,ico} + hicolor sizes from icon.svg.
# Requires: rsvg-convert, ImageMagick (magick). Committed outputs — CI does not
# rerun this; only humans do when the SVG changes.
set -euo pipefail
cd "$(dirname "$0")"

for size in 16 32 48 128 256 512; do
  rsvg-convert -w "$size" -h "$size" icon.svg -o "icon-${size}.png"
done
cp icon-256.png icon.png

# Windows .ico (multi-size)
magick icon-16.png icon-32.png icon-48.png icon-256.png icon.ico

# macOS .icns — real ICNS container with PNG-compressed entries (ic07..ic11).
# ImageMagick lacks a true ICNS encoder; python emits the container directly.
python3 - <<'PY'
import struct
ENTRIES = [  # (ostype, png) — per Apple ICNS spec, PNG data is legal payload
    (b"ic07", "icon-128.png"),  # 128x128
    (b"ic08", "icon-256.png"),  # 256x256
    (b"ic09", "icon-512.png"),  # 512x512
    (b"icp4", "icon-16.png"),   # 16x16 legacy
    (b"icp5", "icon-32.png"),   # 32x32 legacy
]
out = bytearray(b"icns" + struct.pack(">I", 0))  # length patched at end
for ostype, path in ENTRIES:
    data = open(path, "rb").read()
    out += ostype + struct.pack(">I", len(data) + 8) + data
struct.pack_into(">I", out, 4, len(out))
open("icon.icns", "wb").write(out)
print(f"icon.icns: {len(out)} bytes, {len(ENTRIES)} entries")
PY

echo "generated: icon{,-16,-32,-48,-128,-256,-512}.png icon.ico icon.icns"
