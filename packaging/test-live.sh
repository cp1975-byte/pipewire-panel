#!/bin/bash
# Tries every action against a disposable PipeWire. Meant for CI: it starts its own sound
# server in a temporary folder, so do not run it on a computer you are using.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
if [ -z "${PANEL_INNER:-}" ]; then
    cargo test --no-run --locked
    exec env PANEL_INNER=1 dbus-run-session -- "$0"
fi
XDG_RUNTIME_DIR=$(mktemp -d)
XDG_STATE_HOME=$(mktemp -d)
export XDG_RUNTIME_DIR XDG_STATE_HOME
start() {
    pipewire & sleep 1
    wireplumber & sleep 1
    pipewire-pulse & sleep 2
}
stop() {
    pkill -x pipewire-pulse || true
    pkill -x wireplumber || true
    pkill -x pipewire || true
    sleep 2
}
trap stop EXIT
start
pactl load-module module-null-sink sink_name=panel_a
pactl load-module module-null-sink sink_name=panel_b
cargo test --locked -- --ignored --exact pw::tests::live_actions
stop
start
cargo test --locked -- --ignored --exact pw::tests::live_saved_defaults
