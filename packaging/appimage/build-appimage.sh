#!/usr/bin/env bash
# Builds freeXplorer-rs as an AppImage for the machine it runs on, into dist/.
#
#   packaging/appimage/build-appimage.sh              build the programs, then the AppImage
#   BIN_DIR=some/dir packaging/appimage/build-appimage.sh   use programs that are built already
#
# It needs cargo, curl and sha256sum. appimagetool and the AppImage runtime are downloaded at the
# versions below and checked before they are used.
set -euo pipefail

APPIMAGETOOL_VERSION=1.9.1
RUNTIME_VERSION=20251108

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

arch="$(uname -m)"
case "$arch" in
    x86_64)
        tool_sum=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
        runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
        ;;
    aarch64)
        tool_sum=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
        runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
        ;;
    *)
        echo "There is no AppImage for $arch, only for x86_64 and aarch64." >&2
        exit 1
        ;;
esac

version="${VERSION:-$(awk -F'"' '/^\[workspace\.package\]/ { w = 1; next } /^\[/ { w = 0 }
    w && /^version = / { print $2; exit }' Cargo.toml)}"
work="${CARGO_TARGET_DIR:-$root/target}/appimage"
appdir="$work/AppDir"
tools="$work/tools"

if [[ -z "${BIN_DIR:-}" ]]; then
    cargo build --locked --release -p freexplorer-rs -p freexplorer-rs-gui -p fx_platform
    BIN_DIR="${CARGO_TARGET_DIR:-$root/target}/release"
fi

# fetch <url> <file> <sha256>
fetch() {
    if [[ ! -f "$2" ]] || ! echo "$3  $2" | sha256sum --check --status; then
        curl --fail --location --proto '=https' --output "$2" "$1"
        echo "$3  $2" | sha256sum --check --quiet
    fi
}
mkdir -p "$tools"
tool="$tools/appimagetool-$APPIMAGETOOL_VERSION-$arch"
runtime="$tools/runtime-$RUNTIME_VERSION-$arch"
fetch "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-$arch.AppImage" \
    "$tool" "$tool_sum"
fetch "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-$arch" \
    "$runtime" "$runtime_sum"
chmod +x "$tool"

rm -rf "$appdir"
install -Dm755 packaging/appimage/AppRun "$appdir/AppRun"
for program in freexplorer-rs-gui freexplorer-rs freexplorer-rs-helper; do
    install -Dm755 "$BIN_DIR/$program" "$appdir/usr/bin/$program"
done
install -Dm644 packaging/freexplorer-rs-gui.desktop "$appdir/usr/share/applications/freexplorer-rs-gui.desktop"
install -Dm644 packaging/freexplorer-rs-gui.desktop "$appdir/freexplorer-rs-gui.desktop"
install -Dm644 crates/fx-gui/assets/icon.png "$appdir/usr/share/icons/hicolor/256x256/apps/freexplorer-rs.png"
install -Dm644 crates/fx-gui/assets/icon.png "$appdir/freexplorer-rs.png"
ln -s freexplorer-rs.png "$appdir/.DirIcon"
install -Dm644 LICENSE "$appdir/usr/share/licenses/freexplorer-rs/LICENSE"
install -Dm644 THIRD-PARTY.txt "$appdir/usr/share/licenses/freexplorer-rs/THIRD-PARTY.txt"

mkdir -p dist
name="freeXplorer-rs-$version-$arch.AppImage"
# appimagetool is an AppImage itself; this way it also runs where there is no FUSE
ARCH="$arch" "$tool" --appimage-extract-and-run --no-appstream --runtime-file "$runtime" "$appdir" "dist/$name"
(cd dist && sha256sum "$name" > "$name.sha256")
echo "Built dist/$name"
