#!/usr/bin/env bash
# Build mpfont for Linux (debug) and Windows (release, mingw cross) in WSL/Linux
# and copy both binaries to build/dist/. Target dir lives outside /mnt/c for speed.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/mpfont-target}"
cargo build -q
cargo build -q --release --target x86_64-pc-windows-gnu
mkdir -p build/dist
cp "$CARGO_TARGET_DIR/debug/mpfont" build/dist/mpfont
cp "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/mpfont.exe" build/dist/mpfont.exe
ls -l build/dist
