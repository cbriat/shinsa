#!/bin/sh
# Make Shinsa's icon files from the SVGs in assets/icon. Needs rsvg-convert
# (Homebrew: librsvg), iconutil (macOS) and Python 3 with Pillow.
#   assets/icon/Shinsa.icns, shinsa.ico   the app icon (choices/enso.svg)
#   assets/icon/menubar.rgba              macOS menu-bar glyph (menubar.svg), 44×44 RGBA
#   assets/icon/choices/NAME.png          512 px: the Dock icon while Shinsa runs
#   assets/icon/choices/NAME-64.png       the browser tab's icon
#   assets/icon/choices/NAME-32.rgba      Windows: the icon near the clock, 32×32 RGBA
# The seal's character (choices/seal.svg) is 審 from Noto Serif JP Bold
# (SIL Open Font License), as outlines.
set -e
cd "$(dirname "$0")/../assets/icon"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

# The app icon, every size of a macOS icon set, and the Windows .ico.
mkdir "$T/Shinsa.iconset"
for s in 16 32 128 256 512; do
  rsvg-convert -w $s -h $s choices/enso.svg -o "$T/Shinsa.iconset/icon_${s}x${s}.png"
  rsvg-convert -w $((s * 2)) -h $((s * 2)) choices/enso.svg -o "$T/Shinsa.iconset/icon_${s}x${s}@2x.png"
done
iconutil -c icns "$T/Shinsa.iconset" -o Shinsa.icns
rsvg-convert -w 256 -h 256 choices/enso.svg -o "$T/ico.png"
rsvg-convert -w 44 -h 44 menubar.svg -o "$T/menubar.png"
for n in enso seal papers reading journals pen; do
  rsvg-convert -w 512 -h 512 choices/$n.svg -o "$T/$n.png"
  rsvg-convert -w 64 -h 64 choices/$n.svg -o "$T/$n-64.png"
  rsvg-convert -w 32 -h 32 choices/$n.svg -o "$T/$n-32.png"
done
python3 - "$T" <<'PY'
import sys
from PIL import Image
t = sys.argv[1]
Image.open(f"{t}/ico.png").save("shinsa.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
open("menubar.rgba", "wb").write(Image.open(f"{t}/menubar.png").convert("RGBA").tobytes())
for n in "enso seal papers reading journals pen".split():
    Image.open(f"{t}/{n}.png").save(f"choices/{n}.png", optimize=True)
    Image.open(f"{t}/{n}-64.png").save(f"choices/{n}-64.png", optimize=True)
    open(f"choices/{n}-32.rgba", "wb").write(Image.open(f"{t}/{n}-32.png").convert("RGBA").tobytes())
PY
echo "icons made in assets/icon"
