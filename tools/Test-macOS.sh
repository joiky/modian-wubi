#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0
cargo build --release --locked -p modian-macos --features samples
mkdir -p build/native
clang -O3 -fobjc-arc -DMD_TESTING -Wall -Wextra -Werror \
    crates/macos/tests/Native.m crates/macos/tests/Gallery.m crates/macos/main.m crates/macos/Panel.m \
    "${CARGO_TARGET_DIR:-target}/release/libmodian_macos.a" -framework Cocoa -framework InputMethodKit \
    -framework CoreText -framework Carbon -framework UniformTypeIdentifiers -o build/native/test
build/native/test "$@"
if [[ $# == 0 ]]; then
    bash crates/macos/tests/Install.sh
fi
