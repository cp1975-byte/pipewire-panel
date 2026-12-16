#!/bin/sh
# Turns dist/bin/* into packages in dist/. Needs nfpm, appimagetool, cargo and python3.
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
machine=$(uname -m)
case $machine in
    x86_64) ARCH=amd64 ;;
    aarch64) ARCH=arm64 ;;
    *) echo "unsupported machine: $machine" >&2; exit 1 ;;
esac
export VERSION ARCH

python3 -I packaging/third-party-licenses.py > dist/THIRD-PARTY-LICENSES.txt

export BIN=dist/bin/pipewire-panel-glibc
for format in deb rpm archlinux; do
    nfpm package -f packaging/nfpm.yaml -p "$format" -t dist/
done
if [ -f dist/bin/pipewire-panel-musl ]; then
    BIN=dist/bin/pipewire-panel-musl nfpm package -f packaging/nfpm.yaml -p apk -t dist/
fi

# Plain archive, laid out like /usr.
name=pipewire-panel-$VERSION-linux-$machine
tree=dist/tree/$name
rm -rf dist/tree
install -Dm755 "$BIN" "$tree/bin/pipewire-panel"
install -Dm644 packaging/pipewire-panel.desktop "$tree/share/applications/pipewire-panel.desktop"
install -Dm644 packaging/pipewire-panel.png "$tree/share/icons/hicolor/256x256/apps/pipewire-panel.png"
install -Dm644 LICENSE "$tree/share/licenses/pipewire-panel/LICENSE"
install -Dm644 dist/THIRD-PARTY-LICENSES.txt "$tree/share/doc/pipewire-panel/THIRD-PARTY-LICENSES.txt"
tar -C dist/tree --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"

# AppImage: one file that runs on any distribution.
dir=dist/tree/AppDir
install -Dm755 "$BIN" "$dir/usr/bin/pipewire-panel"
install -Dm644 packaging/pipewire-panel.desktop "$dir/pipewire-panel.desktop"
install -Dm644 packaging/pipewire-panel.png "$dir/pipewire-panel.png"
install -Dm644 LICENSE "$dir/usr/share/licenses/pipewire-panel/LICENSE"
install -Dm644 dist/THIRD-PARTY-LICENSES.txt "$dir/usr/share/doc/pipewire-panel/THIRD-PARTY-LICENSES.txt"
ln -s usr/bin/pipewire-panel "$dir/AppRun"
ARCH=$machine appimagetool --no-appstream "$dir" "dist/PipeWire_Panel-$VERSION-$machine.AppImage"
rm -rf dist/tree
ls -l dist
