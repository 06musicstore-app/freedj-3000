#!/usr/bin/env bash
# Package the R36 build as a PortMaster-style zip: unzip it into the SD
# card's ports/ folder (ports/OpenDeck.sh + ports/opendeck/).
#
#   deploy/pi/cross/build.sh r36 && deploy/r36/package.sh   # → target/r36/opendeck-r36.zip
set -euo pipefail
cd "$(dirname "$0")/../.."
bin=target/r36/aarch64-unknown-linux-gnu/release/opendeck-stripped
[ -f "$bin" ] || { echo "no $bin — run deploy/pi/cross/build.sh r36 first" >&2; exit 1; }
mkdir -p target/r36 && stage=$(mktemp -d "$PWD/target/r36/stage.XXXX")   # under the repo: snap Docker cannot see /tmp
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/opendeck/music"
install -m 755 deploy/r36/OpenDeck.sh "$stage/OpenDeck.sh"
install -m 755 deploy/r36/Terminal.sh "$stage/Terminal.sh"
install -m 755 deploy/r36/UsbLink.sh "$stage/UsbLink.sh"
install -m 755 "$bin" "$stage/opendeck/opendeck"
cp deploy/r36/README.md deploy/r36/PLATFORM.md deploy/r36/settings.env.example "$stage/opendeck/"
cp COPYING "$stage/opendeck/COPYING" 2>/dev/null || true
# A fallback runtime: the build's own glibc 2.31, libstdc++, ALSA and SDL, for
# a device whose OS has no 64-bit glibc (or an older one).  The launcher uses
# the OS's libraries when the binary runs on them, these otherwise.
mkdir -p "$stage/opendeck/lib/sdl"
docker run --rm -u "$(id -u):$(id -g)" -v "$stage/opendeck/lib":/out opendeck-cross-r36 sh -c '
  for l in ld-linux-aarch64.so.1 libc.so.6 libm.so.6 libpthread.so.0 libdl.so.2 librt.so.1 libgcc_s.so.1 libstdc++.so.6; do
    cp -L /usr/aarch64-linux-gnu/lib/$l /out/; done
  cp -L /usr/lib/aarch64-linux-gnu/libasound.so.2 /out/
  cp -L /opt/sdl-aarch64/lib/libSDL2-2.0.so.0 /out/sdl/'
chmod 755 "$stage/opendeck/lib/ld-linux-aarch64.so.1"
# The tree as it goes on the card, for copying straight onto one.
rm -rf target/r36/port && mkdir -p target/r36/port && cp -r "$stage/." target/r36/port/
out="$PWD/target/r36/opendeck-r36.zip"
rm -f "$out"
(cd "$stage" && zip -qr "$out" OpenDeck.sh Terminal.sh UsbLink.sh opendeck)
ls -la "$out"
