#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --locked --release
bundle=dist/Emerald.app
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" target/Emerald.iconset
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/icon.png --out "target/Emerald.iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size*2))
    sips -z "$double" "$double" assets/icon.png --out "target/Emerald.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns target/Emerald.iconset -o "$bundle/Contents/Resources/Emerald.icns"
cp scripts/Info.plist "$bundle/Contents/"
cp target/release/emerald "$bundle/Contents/MacOS/Emerald.new"
mv "$bundle/Contents/MacOS/Emerald.new" "$bundle/Contents/MacOS/Emerald"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
