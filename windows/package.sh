#!/usr/bin/env bash
# Builds out/GameManager.exe on Linux. It needs the package gcc-mingw-w64-x86-64.
# The same code gives the very same file, so a build can be compared with the one the checks have opened.
set -euo pipefail
cd "$(dirname "$0")/.."
home=${CARGO_HOME:-$HOME/.cargo}
export RUSTFLAGS="--remap-path-prefix=$home=cargo --remap-path-prefix=$PWD=code -C link-arg=-Wl,--no-insert-timestamp"
cargo build --release --locked -p gm-windows --target x86_64-pc-windows-gnu
mkdir -p out
cp target/x86_64-pc-windows-gnu/release/GameManager.exe out/
sha256sum out/GameManager.exe
