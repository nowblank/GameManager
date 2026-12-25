#!/usr/bin/env bash
# Builds the Mac app for both kinds of Mac and packs it as out/GameManager-mac.zip. Runs on a Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=11.0
for kind in aarch64 x86_64; do
  cargo build --release --locked -p gm-mac --target "$kind-apple-darwin"
done
mkdir -p out
box=$(mktemp -d)
app="$box/Game Manager.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/GameManager" target/{aarch64,x86_64}-apple-darwin/release/GameManager-mac
cp mac/Info.plist "$app/Contents/"
cp mac/icon.icns THIRD-PARTY-NOTICES.md "$app/Contents/Resources/"
# Signed without a paid Apple account. A Mac still asks about it the first time, but it does run.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
rm -f out/GameManager-mac.zip
ditto -c -k --keepParent "$app" out/GameManager-mac.zip
rm -r "${box:?}"
