# rubato 0.15.0, vendored with one fix

Upstream: https://crates.io/crates/rubato/0.15.0 (MIT, see LICENSE.txt). Copied
unchanged except `src/windows.rs`, where the window's scale factor computes
`npoints.pow(2)` and `npoints.pow(3)` in `usize`. On a 32-bit target
(wasm32, the browser build) `npoints.pow(3)` overflows past ~1625 points,
which every FFT resampler we make (`audio.rs`, `RESAMPLE_CHUNK`) exceeds:
a debug build panics, a release build wraps and gets a wrong filter for
any track at another rate than the deck's.

The fix computes the powers in f64. They are exact in f64 below 2^53, so
each value still rounds once into the sample type, as the usize did: on a
64-bit target the output is bit-for-bit what it was.

Used through `[patch.crates-io]` in the workspace Cargo.toml. Drop this
when moving to a rubato that no longer computes them in usize: rubato 5.1.0
no longer has this code at all (checked 2026-11-28), so nothing to report
upstream; moving there is its own API migration (0.15 → 5.x).
