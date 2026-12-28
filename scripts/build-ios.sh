#!/bin/sh
# Generates the Xcode project and checks that the app and its tests compile for a device.
set -eu
cd "$(dirname "$0")/../apps/ios"
PLATFORM_NAME=iphoneos sh build-rust.sh
xcodegen generate --quiet
xcodebuild -quiet -project Emerald.xcodeproj -scheme Emerald -destination 'generic/platform=iOS' \
    -derivedDataPath ../../target/ios build-for-testing CODE_SIGNING_ALLOWED=NO
echo "Built. Open apps/ios/Emerald.xcodeproj to run it."
