#!/usr/bin/env bash
# Build the browser version's two builds into crates/web/www:
#
#   pkg     one thread: the plain build, for a page that isn't cross-origin
#           isolated (stable Rust)
#   pkg-mt  threaded: background jobs on Web Workers and the sound in an
#           AudioWorklet, on one shared memory (wasm atomics; nightly Rust,
#           since std must be rebuilt with them)
#
# index.html picks one when the page loads. `make web` and CI both run this.
#
#   crates/web/build.sh [--dev|--release]
#
# Needs rustup (with the wasm32 target on both toolchains, and rust-src on
# the nightly: `rustup toolchain install $NIGHTLY --component rust-src
# --target wasm32-unknown-unknown`) and wasm-pack.
set -euo pipefail
cd "$(dirname "$0")/../.."
PROFILE="${1:---release}"
# A dated nightly, so a build today and one next month are the same build.
NIGHTLY="${OPENDECK_NIGHTLY:-nightly-2026-11-28}"
TARGET="${CARGO_TARGET_DIR:-$PWD/target}"
unset CARGO_TARGET_DIR

# rustup's toolchains, first on PATH: a Homebrew cargo ahead of them has no
# wasm32 target. Their lib/ for rust-lld on macOS (it aborts without).
sysroot() { rustup run "$1" rustc --print sysroot; }

echo "== pkg (one thread)" >&2
S="$(sysroot stable)"
PATH="$S/bin:$PATH" DYLD_FALLBACK_LIBRARY_PATH="$S/lib" CARGO_TARGET_DIR="$TARGET/wasm" \
  wasm-pack build crates/web --target web "$PROFILE" --out-dir www/pkg --no-typescript

echo "== pkg-mt (threaded)" >&2
# Atomics for shared memory; the memory imported (the page makes it, the
# workers and worklet are handed it) with a 2 GiB ceiling (4 GiB can fail
# to reserve on a phone); the TLS exports wasm-bindgen sets each thread up
# with.
S="$(sysroot "$NIGHTLY")"
RUSTFLAGS="-C target-feature=+atomics,+bulk-memory,+mutable-globals \
 -C link-arg=--shared-memory -C link-arg=--import-memory -C link-arg=--max-memory=2147483648 \
 -C link-arg=--export=__wasm_init_tls -C link-arg=--export=__tls_size \
 -C link-arg=--export=__tls_align -C link-arg=--export=__tls_base" \
PATH="$S/bin:$PATH" DYLD_FALLBACK_LIBRARY_PATH="$S/lib" CARGO_TARGET_DIR="$TARGET/wasm-mt" \
  wasm-pack build crates/web --target web "$PROFILE" --out-dir www/pkg-mt --no-typescript \
  -- -Z build-std=std,panic_abort
