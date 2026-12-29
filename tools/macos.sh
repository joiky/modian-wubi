#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist
# Cloud-synced folders can add FinderInfo attributes that invalidate signing.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/ModianWubi.app"
dest="$HOME/Library/Input Methods/ModianWubi.app"
case "${1:-build}" in
    install|build) ;;
    *) echo "Usage: $0 [build|install]" >&2; exit 2 ;;
esac
cargo build --locked --release -p modian-macos
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp crates/macos/Info.plist "$contents/"
cp LICENSE data/*.txt "$contents/Resources/"
sips -s format png -z 18 18 assets/brand.ico --out "$contents/Resources/Menu.png"
sips -s format icns assets/app.ico --out "$contents/Resources/App.icns"
clang -O2 -fobjc-arc crates/macos/main.m crates/macos/Panel.m crates/macos/Settings.m "${CARGO_TARGET_DIR:-target}/release/libmodian_macos.a" \
    -framework Cocoa -framework InputMethodKit -framework QuartzCore -o "$contents/MacOS/ModianWubi"
clang -O2 -fobjc-arc crates/macos/register.m -framework Carbon -framework Foundation -o dist/register
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" dist/ModianWubi-macOS.zip
if [[ ${1:-build} == install ]]; then
    if [[ -e "$dest" ]]; then
        echo "Already installed at $dest. Move the old app aside before reinstalling." >&2
        exit 1
    fi
    mkdir -p "$(dirname "$dest")"
    ditto "$app" "$dest"
    codesign --verify --strict "$dest"
    dist/register "$dest"
fi
