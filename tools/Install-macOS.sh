#!/bin/bash
# Install the verified local build. Keep the previous bundle for rollback.
set -euo pipefail
cd "$(dirname "$0")/.."
parent="$HOME/Library/Input Methods"
dest="$parent/ModianWubi.app"
id=com.joiky.inputmethod.ModianWubi
bundle_id() { plutil -extract CFBundleIdentifier raw "$1/Contents/Info.plist"; }
if [[ -L "$dest" || ( -e "$dest" && "$(bundle_id "$dest")" != "$id" ) ]]; then
    echo "Refusing to replace an unrelated file at $dest" >&2
    exit 1
fi
mkdir -p "$parent"
unpack=$(mktemp -d "$parent/.modian.XXXXXX")
incoming="$unpack/ModianWubi.app"
ditto -x -k dist/ModianWubi-macOS.zip "$unpack"
[[ "$(bundle_id "$incoming")" == "$id" ]]
codesign --verify --deep --strict "$incoming"
if [[ -d "$dest" ]]; then
    backup=$(mktemp -d dist/backup.XXXXXX)
    ditto -c -k --keepParent "$dest" "$backup/ModianWubi.app.zip"
    echo "Backup: $backup/ModianWubi.app.zip"
    dist/register --stop "$dest"
    mv "$dest" "$unpack/previous"
fi
if mv "$incoming" "$dest" && codesign --verify --strict --deep "$dest" && dist/register "$dest"; then
    if [[ -d "$unpack/previous" ]]; then
        # A signed archive of the old version is retained outside Input Methods.
        rm -rf "$unpack/previous"
    fi
    rmdir "$unpack"
    echo "Installed $dest"
else
    if [[ -e "$dest" ]]; then mv "$dest" "$unpack/failed"; fi
    if [[ -d "$unpack/previous" ]]; then
        mv "$unpack/previous" "$dest"
        dist/register "$dest"
    fi
    echo "Installation failed. Staging files retained in $unpack" >&2
    exit 1
fi
