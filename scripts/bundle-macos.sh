#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ -z "${RUSTUP_TOOLCHAIN:-}" ] && [ "$(uname -m)" = arm64 ] &&
    rustup toolchain list | grep -q '^stable-aarch64-apple-darwin'; then
    export RUSTUP_TOOLCHAIN=stable-aarch64-apple-darwin
fi
cargo build --locked --release -p emerald
bundle=dist/Emerald.app
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp Emerald.icns "$bundle/Contents/Resources/"
cp apps/macos/Info.plist "$bundle/Contents/"
cp target/release/emerald "$bundle/Contents/MacOS/Emerald.new"
mv "$bundle/Contents/MacOS/Emerald.new" "$bundle/Contents/MacOS/Emerald"
# Keychain ties access to the signature. An ad hoc one changes with every build and prompts again.
identity=$(security find-identity -v -p codesigning | awk '/Apple Development|Developer ID Application/ {print $2; exit}')
[ -n "$identity" ] || echo "No signing certificate: Keychain will ask for access after each build" >&2
codesign --force --sign "${identity:--}" "$bundle"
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

command=$HOME/.local/bin/emerald
if [ -e "$command" ] && ! grep -q "$installed" "$command"; then
    echo "Skipped the CLI: $command belongs to something else" >&2
    exit 0
fi
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\nexec %s/Contents/MacOS/Emerald cli "$@"\n' "$installed" > "$command"
chmod 755 "$command"
echo "Installed $command"
