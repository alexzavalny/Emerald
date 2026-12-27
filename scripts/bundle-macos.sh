#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ -z "${RUSTUP_TOOLCHAIN:-}" ] && [ "$(uname -m)" = arm64 ] &&
    rustup toolchain list | grep -q '^stable-aarch64-apple-darwin'; then
    export RUSTUP_TOOLCHAIN=stable-aarch64-apple-darwin
fi
cargo build --locked --release
bundle=dist/Emerald.app
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" target/Emerald.iconset
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/icon.png --out "target/Emerald.iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size*2))
    sips -z "$double" "$double" assets/icon.png --out "target/Emerald.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
# Pack the PNG representations directly so the build also works without iconutil.
python3 - "$bundle/Contents/Resources/Emerald.icns" <<'PYTHON'
from pathlib import Path
import struct
import sys

def chunk(tag, data):
    return struct.pack(">4sI", tag, len(data) + 8) + data

icons = []
for size, normal, retina in [
    (16, b"icp4", b"ic11"), (32, b"icp5", b"ic12"), (128, b"ic07", b"ic13"),
    (256, b"ic08", b"ic14"), (512, b"ic09", b"ic10"),
]:
    for tag, suffix in [(normal, ""), (retina, "@2x")]:
        png = Path(f"target/Emerald.iconset/icon_{size}x{size}{suffix}.png")
        icons.append(chunk(tag, png.read_bytes()))
Path(sys.argv[1]).write_bytes(chunk(b"icns", b"".join(icons)))
PYTHON
cp scripts/Info.plist "$bundle/Contents/"
cp target/release/emerald "$bundle/Contents/MacOS/Emerald.new"
mv "$bundle/Contents/MacOS/Emerald.new" "$bundle/Contents/MacOS/Emerald"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"

installed=/Applications/Emerald.app
if [ -L "$installed" ] || { [ -e "$installed" ] &&
    [ "$(plutil -extract CFBundleIdentifier raw "$installed/Contents/Info.plist")" != app.emerald.notebook ]; }; then
    echo "Refusing to overwrite an unrelated app at $installed" >&2
    exit 1
fi
rsync -ac --delete "$bundle/" "$installed/"
codesign --verify --strict "$installed"
echo "Installed $installed"
