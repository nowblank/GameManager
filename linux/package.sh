#!/usr/bin/env bash
# Builds the Linux program and packs it as out/GameManager-linux.tar.gz.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked -p gm-linux
mkdir -p out
box=$(mktemp -d)
mkdir "$box/GameManager"
install -m 755 target/release/GameManager-linux "$box/GameManager/GameManager"
install -m 644 THIRD-PARTY-NOTICES.md "$box/GameManager/"
tar -czf out/GameManager-linux.tar.gz -C "$box" --owner=0 --group=0 GameManager
rm -r "${box:?}"
