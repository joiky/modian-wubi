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
verify_status=0
if mv "$incoming" "$dest" && codesign --verify --strict --deep "$dest" && dist/register "$dest"; then
    # Verify in a separate process after macOS has had time to ask for consent.
    dist/register --wait "$dest" || verify_status=$?
else
    verify_status=1
fi
# EX_TEMPFAIL (75) keeps the signed bundle available in Keyboard Settings.
if [[ $verify_status != 0 && $verify_status != 75 ]]; then
    if [[ -e "$dest" ]]; then mv "$dest" "$unpack/failed"; fi
    if [[ -d "$unpack/previous" ]]; then
        mv "$unpack/previous" "$dest"
        dist/register "$dest"
    fi
    echo "Installation failed. Staging files retained in $unpack" >&2
    exit 1
fi
if [[ -d "$unpack/previous" ]]; then
    # A signed archive of the old version is retained outside Input Methods.
    rm -rf "$unpack/previous"
fi
rmdir "$unpack"
if [[ $verify_status != 0 ]]; then
    exit "$verify_status"
fi
echo "Installed $dest"
echo "点右上角的输入法图标，选择「墨点五笔」。选中后，图标为中心带圆点的墨圈。"
