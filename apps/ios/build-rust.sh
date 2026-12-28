#!/bin/sh
# Builds the Rust core and its Swift bindings. Xcode runs this before compiling.
set -eu
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
[ -n "${RUSTUP_TOOLCHAIN:-}" ] || export RUSTUP_TOOLCHAIN=stable-aarch64-apple-darwin

case "${PLATFORM_NAME:-iphonesimulator}" in
    iphoneos) target=aarch64-apple-ios ;;
    iphonesimulator) target=aarch64-apple-ios-sim ;;
    *) echo "Unsupported platform: $PLATFORM_NAME" >&2; exit 1 ;;
esac
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"

# Xcode points SDKROOT at iOS, which breaks build scripts that run on the Mac.
env -u SDKROOT cargo build --locked --release -p emerald-ios --target "$target"
lib=../../target/$target/release/libemerald_ios.a

new=$(mktemp -d)
trap 'rm -r "$new"' EXIT
env -u SDKROOT -u IPHONEOS_DEPLOYMENT_TARGET cargo run --quiet --locked -p emerald-ios --features bindgen \
    --bin uniffi-bindgen -- generate --library "$lib" --language swift --no-format --out-dir "$new"
mv "$new/emerald_iosFFI.modulemap" "$new/module.modulemap"
mkdir -p Generated
# Unchanged files keep their dates, so Xcode does not recompile them.
rsync -c "$new"/* Generated/

if [ -n "${BUILT_PRODUCTS_DIR:-}" ]; then
    mkdir -p "$BUILT_PRODUCTS_DIR"
    rsync -c "$lib" "$BUILT_PRODUCTS_DIR/"
fi
