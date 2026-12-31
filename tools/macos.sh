#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0

build_register() {
    mkdir -p dist
    clang -O2 -fobjc-arc -Wall -Wextra -Werror crates/macos/register.m \
        -framework Carbon -framework Cocoa -o dist/register
}

menu_agent_pid() {
    local pid
    pid=$(/usr/bin/pgrep -u "$UID" -x TextInputMenuAgent) || return 1
    [[ $pid =~ ^[0-9]+$ ]] || return 1
    [[ $(/bin/ps -p "$pid" -o comm=) == "/System/Library/CoreServices/TextInputMenuAgent.app/Contents/MacOS/TextInputMenuAgent" ]] || return 1
    printf '%s\n' "$pid"
}

case "${1:-build}" in
    install|build) ;;
    verify|activate)
        if [[ ! -x dist/register || crates/macos/register.m -nt dist/register ||
              crates/macos/InputSource.h -nt dist/register ]]; then
            build_register
        fi
        installed="$HOME/Library/Input Methods/ModianWubi.app"
        if [[ $1 == verify ]]; then
            exec dist/register --verify "$installed"
        fi
        codesign --verify --strict --deep "$installed"
        dist/register "$installed"
        exec dist/register --wait "$installed" ;;
    refresh-menu)
        # Explicit repair only. Never restart system services during an upgrade.
        if ! old=$(menu_agent_pid); then
            echo "未找到当前账户唯一的输入法菜单服务。请在「系统设置 → 键盘 → 文字输入 → 输入法 → 编辑…」检查「在菜单栏显示输入法菜单」。" >&2
            exit 1
        fi
        /bin/kill -TERM "$old"
        for ((i=0; i<50; i++)); do
            if current=$(menu_agent_pid) && [[ "$current" != "$old" ]]; then
                echo "输入法菜单服务已重新启动。请在普通文本框中打开右上角的输入法菜单。"
                exit 0
            fi
            /bin/sleep 0.1
        done
        echo "未能确认输入法菜单服务已恢复。" >&2
        exit 1 ;;
    *) echo "Usage: $0 [build|install|verify|activate|refresh-menu]" >&2; exit 2 ;;
esac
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
mkdir -p "$contents/Resources/zh-Hans.lproj"
cp crates/macos/zh-Hans.lproj/InfoPlist.strings "$contents/Resources/zh-Hans.lproj/"
cp LICENSE data/*.txt "$contents/Resources/"
# Keep the input menu's 1x and 2x template representations intact.
menu_icon=$(plutil -extract tsInputMethodIconFileKey raw "$contents/Info.plist")
cp "assets/$menu_icon" "$contents/Resources/"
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
build_register
codesign --force --sign - "$helper"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
ditto -c -k --keepParent "$app" "$stage/ModianWubi-macOS.zip"
mv "$stage/ModianWubi-macOS.zip" dist/ModianWubi-macOS.zip
if [[ ${1:-build} == install ]]; then
    bash tools/Install-macOS.sh
fi
