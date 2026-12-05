#!/usr/bin/env bash
# Does a macOS build run on a Mac with nothing installed?
#
#   tools/ci/check-macos-libs.sh OpenDeck.app | BINARY | LIBRARY.dylib
#
# A library picked up from the build machine (Homebrew's libusb, in the
# releases up to 0.3.39) works there, and stops the app from starting on
# any Mac without it. So, for every executable and library in what is given,
# each architecture of it:
#
# 1. it loads only what macOS itself has (/usr/lib, /System/Library) or
#    what is inside the .app (a path relative to it, and the file there);
# 2. nothing in it needs a newer macOS than MACOSX_DEPLOYMENT_TARGET
#    (checked when that is set);
# 3. the program starts with Homebrew's, MacPorts' and /usr/local's files
#    out of reach, as on a Mac without them (the architecture this Mac runs).
#
# Given a library instead of a program (the VST3 / CLAP plugin's dylib), only
# 1 and 2 are checked: there is nothing to start. Its loads are the ones that
# matter anyway -- a plugin that drags in Homebrew's libusb fails a DAW's scan
# on a Mac without it, exactly as the app failed to open.
set -euo pipefail
IN="${1:?usage: check-macos-libs.sh OpenDeck.app | BINARY}"
bad=0
fail() { echo "macos-libs: $*" >&2; bad=1; }

if [ -d "$IN" ]; then
  MAIN="$IN/Contents/MacOS/$(plutil -extract CFBundleExecutable raw "$IN/Contents/Info.plist")"
else
  MAIN="$IN"
fi
[ -f "$MAIN" ] || { echo "macos-libs: nothing at $MAIN" >&2; exit 1; }
# A library has no entry point, so the start test below is skipped for one.
LIB=0
file -b "$MAIN" | grep -q 'shared library' && LIB=1
[ "$LIB" = 1 ] || [ -x "$MAIN" ] || { echo "macos-libs: no program at $MAIN" >&2; exit 1; }

# a <= b, as versions.
at_most() { [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | head -1)" = "$1" ]; }

n=0
while IFS= read -r -d '' f; do
  file -b "$f" | grep -q 'Mach-O' || continue
  for arch in $(lipo -archs "$f"); do
    n=$((n + 1))
    # Captured first: a tool that fails must fail the check, not give an
    # empty list that passes.
    libs="$(otool -arch "$arch" -L "$f")"
    own="$(otool -arch "$arch" -D "$f" | tail -n +2)"   # a library lists itself
    while IFS= read -r lib; do
      [ -n "$lib" ] || continue
      [ "$lib" = "$own" ] && continue
      case "$lib" in
        /usr/lib/*|/System/Library/*) ;;
        @executable_path/*)
          [ -d "$IN" ] && [ -e "$(dirname "$MAIN")/${lib#@executable_path/}" ] || fail "$f ($arch): $lib is not in the app" ;;
        @loader_path/*)
          [ -d "$IN" ] && [ -e "$(dirname "$f")/${lib#@loader_path/}" ] || fail "$f ($arch): $lib is not in the app" ;;
        *) fail "$f ($arch) loads $lib, which a user's Mac may not have" ;;
      esac
    done < <(printf '%s\n' "$libs" | sed -n 's/^[[:space:]]\{1,\}\(.*\) (compatibility version.*/\1/p')
    if [ -n "${MACOSX_DEPLOYMENT_TARGET:-}" ]; then
      cmds="$(otool -arch "$arch" -l "$f")"
      min="$(printf '%s\n' "$cmds" | awk '/LC_BUILD_VERSION/ {b=1} b && $1=="minos" {print $2; exit} /LC_VERSION_MIN_MACOSX/ {v=1} v && $1=="version" {print $2; exit}')"
      if [ -z "$min" ]; then fail "$f ($arch): no minimum macOS found"
      elif ! at_most "$min" "$MACOSX_DEPLOYMENT_TARGET"; then fail "$f ($arch) needs macOS $min, not $MACOSX_DEPLOYMENT_TARGET"
      fi
    fi
  done
done < <(find "$IN" -type f -print0)
[ "$n" -gt 0 ] || fail "no Mach-O files in $IN"

if [ "$LIB" = 1 ]; then
  [ "$bad" -eq 0 ] || exit 1
  echo "macos-libs: ok ($n checked; a library, so not started)"
  exit 0
fi

# Start it as on a Mac without them.
CLEAN='(version 1) (allow default) (deny file-read* file-map-executable
  (subpath "/opt/homebrew") (subpath "/usr/local") (subpath "/opt/local"))'
BIN="$(cd "$(dirname "$MAIN")" && pwd -P)/$(basename "$MAIN")"
sandbox-exec -p "$CLEAN" /usr/bin/true || { echo "macos-libs: sandbox-exec does not work here" >&2; exit 1; }
if ! out="$(env -u DYLD_LIBRARY_PATH -u DYLD_FALLBACK_LIBRARY_PATH sandbox-exec -p "$CLEAN" "$BIN" --version 2>&1)"; then
  fail "$MAIN does not start without Homebrew: $(printf '%s' "$out" | head -3)"
fi

[ "$bad" -eq 0 ] || exit 1
echo "macos-libs: ok ($n checked; starts without Homebrew: $out)"
