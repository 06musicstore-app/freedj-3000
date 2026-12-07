#!/usr/bin/env bash
# Package the R36 build as a PortMaster-style zip: unzip it into the SD
# card's ports/ folder (ports/OpenDeck.sh + ports/opendeck/).
#
#   deploy/pi/cross/build.sh r36 && deploy/r36/package.sh   # → target/r36/opendeck-r36.zip
set -euo pipefail
cd "$(dirname "$0")/../.."
bin=target/r36/aarch64-unknown-linux-gnu/release/opendeck-stripped
[ -f "$bin" ] || { echo "no $bin — run deploy/pi/cross/build.sh r36 first" >&2; exit 1; }
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/opendeck/music"
install -m 755 deploy/r36/OpenDeck.sh "$stage/OpenDeck.sh"
install -m 755 "$bin" "$stage/opendeck/opendeck"
cp deploy/r36/README.md "$stage/opendeck/README.md"
cp COPYING "$stage/opendeck/COPYING" 2>/dev/null || true
out="$PWD/target/r36/opendeck-r36.zip"
rm -f "$out"
(cd "$stage" && zip -qr "$out" OpenDeck.sh opendeck)
ls -la "$out"
