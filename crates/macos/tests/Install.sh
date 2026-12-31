#!/bin/bash
# Exercise the real installer with a disposable home and a fake registration
# service. Never register a test bundle or touch the user's input sources.
set -euo pipefail
cd "$(dirname "$0")/../../.."
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export HOME="$root/home"
dest="$HOME/Library/Input Methods/ModianWubi.app"
mkdir -p "$root"/{tools,dist,ModianWubi.app/Contents/MacOS}
cp tools/Install-macOS.sh "$root/tools/"
cp crates/macos/Info.plist "$root/ModianWubi.app/Contents/"
cd "$root"
echo 'int main(void) { return 0; }' | clang -x c - -o ModianWubi.app/Contents/MacOS/ModianWubi
cat > dist/register <<'EOF'
#!/bin/bash
set -eu
[[ ${!#} == "$HOME/Library/Input Methods/ModianWubi.app" ]] || exit 1
case "$1" in
    --stop) echo stop >> events ;;
    --wait) echo verify >> events; exit "$VERIFY_RESULT" ;;
    *) echo register >> events ;;
esac
EOF
chmod +x dist/register

package() {
    plutil -replace CFBundleVersion -string "$1" ModianWubi.app/Contents/Info.plist
    codesign --force --sign - ModianWubi.app
    ditto -c -k --keepParent ModianWubi.app dist/ModianWubi-macOS.zip
}
install_case() {
    local rc=0
    : > events
    VERIFY_RESULT=$1 bash tools/Install-macOS.sh > install.log 2>&1 || rc=$?
    [[ $rc == "$1" && $(plutil -extract CFBundleVersion raw "$dest/Contents/Info.plist") == "$2" ]]
    [[ $(paste -sd ' ' events) == "$3" ]]
    if [[ $rc == 0 ]]; then
        grep -q '^Installed ' install.log
    elif grep -q '^Installed ' install.log; then
        echo "Installer reported success before activation" >&2
        exit 1
    fi
}

package 1
install_case 75 1 "register verify"
package 2
install_case 1 1 "stop register verify register"
install_case 0 2 "stop register verify"
echo "Installer consent, rollback and upgrade checks passed"
