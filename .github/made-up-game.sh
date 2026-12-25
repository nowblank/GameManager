#!/usr/bin/env bash
# Makes a pretend Steam folder ($1) and pretend game data ($2) on a test machine.
set -euo pipefail
steam=$1 data=$2
mkdir -p "$steam/steamapps/common/Stardew Valley" "$data/Saves/Farm_123"
echo '"AppState" { "appid" "413150" "name" "Stardew Valley" "installdir" "Stardew Valley" }' > "$steam/steamapps/appmanifest_413150.acf"
echo made-up > "$data/default_options"
echo made-up > "$data/Saves/Farm_123/Farm_123"
