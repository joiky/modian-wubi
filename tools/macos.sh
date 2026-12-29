#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist
case "${1:-build}" in
    install|build) ;;
    *) echo "Usage: $0 [build|install]" >&2; exit 2 ;;
esac
export MACOSX_DEPLOYMENT_TARGET=12.0
cargo build --locked --release -p modian-macos -p modian-studio
# Cloud-synced folders can add FinderInfo attributes that invalidate signing.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/ModianWubi.app"
contents="$app/Contents"
helper="$contents/Helpers/ModianSettings.app"
out="${CARGO_TARGET_DIR:-target}/release"
mkdir -p "$contents/MacOS" "$contents/Resources" "$helper/Contents/MacOS" "$helper/Contents/Resources"
cp crates/macos/Info.plist "$contents/"
cp LICENSE data/*.txt "$contents/Resources/"
sips -s format png -z 18 18 assets/brand.ico --out "$contents/Resources/Menu.png"
sips -s format icns assets/app.ico --out "$contents/Resources/App.icns"
cp "$contents/Resources/App.icns" "$helper/Contents/Resources/"
cp crates/macos/Settings-Info.plist "$helper/Contents/Info.plist"
link_input_method() {
    local arch=$1 artifacts=$2 binary=$3
    clang -arch "$arch" -O3 -fobjc-arc -Wall -Wextra -Werror \
        crates/macos/main.m crates/macos/Panel.m crates/macos/Settings.m "$artifacts/libmodian_macos.a" \
        -framework Cocoa -framework InputMethodKit -framework CoreText -framework Carbon \
        -framework UniformTypeIdentifiers -Wl,-dead_strip -o "$binary"
}

ime="$contents/MacOS/ModianWubi"
settings="$helper/Contents/MacOS/ModianSettings"
host=$(uname -m)
if [[ ${MODIAN_UNIVERSAL:-0} == 1 ]]; then
    # Build the second architecture in a separate directory so a host build
    # and a universal build can share the native release artifacts.
    if [[ "$host" == x86_64 ]]; then
        arch=arm64
        target=aarch64-apple-darwin
    else
        arch=x86_64
        target=x86_64-apple-darwin
    fi
    cargo build --locked --release --target "$target" --target-dir build/mac-universal \
        -p modian-macos -p modian-studio
    other="build/mac-universal/$target/release"
    link_input_method "$host" "$out" "$stage/native"
    link_input_method "$arch" "$other" "$stage/other"
    lipo -create "$stage/native" "$stage/other" -output "$ime"
    lipo -create "$out/ModianWubi" "$other/ModianWubi" -output "$settings"
    lipo "$ime" -verify_arch x86_64 arm64
    lipo "$settings" -verify_arch x86_64 arm64
else
    link_input_method "$host" "$out" "$ime"
    cp "$out/ModianWubi" "$settings"
fi
clang -O2 -fobjc-arc crates/macos/register.m -framework Carbon -framework Cocoa -o dist/register
codesign --force --sign - "$helper"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
ditto -c -k --keepParent "$app" "$stage/ModianWubi-macOS.zip"
mv "$stage/ModianWubi-macOS.zip" dist/ModianWubi-macOS.zip
if [[ ${1:-build} == install ]]; then
    bash tools/Install-macOS.sh
fi
