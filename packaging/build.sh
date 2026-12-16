#!/bin/sh
# Builds the program inside a container: "glibc" in almalinux:8 (old C library, so the
# result runs on nearly every distribution) or "musl" in rust:alpine (Alpine Linux).
set -eu
kind=$1
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target/$kind"
if [ "$kind" = glibc ]; then
    dnf install -y -q gcc binutils >/dev/null
    curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal
    . "$HOME/.cargo/env"
else
    apk add -q musl-dev gcc binutils
    export RUSTFLAGS="-C target-feature=-crt-static"
fi
cargo build --release --locked
mkdir -p dist/bin
cp "$CARGO_TARGET_DIR/release/pipewire-panel" "dist/bin/pipewire-panel-$kind"
strip "dist/bin/pipewire-panel-$kind"
