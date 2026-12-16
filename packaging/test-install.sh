#!/bin/sh
# Runs inside a clean container: installs the package the way a person would, then opens
# the window on a virtual screen and checks that it draws.
set -eu
cd "$(dirname "$0")/.."
run=pipewire-panel
if [ "${1:-}" = appimage ]; then
    apt-get update -q >/dev/null
    apt-get install -yq xvfb libgl1-mesa-dri libgl1 libegl1 libxkbcommon-x11-0 libxcursor1 libxi6 libx11-xcb1 >/dev/null
    cp dist/*.AppImage /tmp/panel.AppImage
    chmod +x /tmp/panel.AppImage
    export APPIMAGE_EXTRACT_AND_RUN=1
    run=/tmp/panel.AppImage
elif command -v apt-get >/dev/null; then
    apt-get update -q >/dev/null
    apt-get install -yq ./dist/*.deb >/dev/null
    apt-get install -yq xvfb libgl1-mesa-dri >/dev/null
elif command -v dnf >/dev/null; then
    dnf install -yq ./dist/*.rpm >/dev/null
    dnf install -yq xorg-x11-server-Xvfb mesa-dri-drivers >/dev/null
elif command -v zypper >/dev/null; then
    zypper -nq install --allow-unsigned-rpm ./dist/*.rpm >/dev/null
    zypper -nq install xorg-x11-server-Xvfb Mesa-dri >/dev/null
elif command -v pacman >/dev/null; then
    pacman -Syu --noconfirm >/dev/null
    pacman -U --noconfirm ./dist/*.pkg.tar.zst >/dev/null
    pacman -S --noconfirm xorg-server-xvfb mesa >/dev/null
elif command -v apk >/dev/null; then
    apk add -q --allow-untrusted ./dist/*.apk
    apk add -q xvfb mesa-dri-gallium
fi
$run --version
for tool in pw-metadata pw-link pw-top pactl; do
    [ "${1:-}" = appimage ] || command -v $tool
done
Xvfb :99 -screen 0 1280x1024x24 >/dev/null 2>&1 &
sleep 2
DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 timeout 120 $run --screenshot /tmp/shot.png
size=$(wc -c < /tmp/shot.png)
echo "window drawn: $size bytes"
[ "$size" -gt 5000 ]
