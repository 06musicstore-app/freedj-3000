//! MiniBPM, the fixed-tempo BPM estimator (Particular Programs, GPL-2.0+):
//! [`MiniBpm`] is its Rust port ([`port`]), on every platform.
//!
//! The original C++ (`vendor/`) is kept to check the port against: with the
//! `original` feature (test builds turn it on) it is compiled and wrapped as
//! [`original::MiniBpm`], and `port_tests` requires the same tempo from
//! both.  Normal builds compile no C++.

pub mod port;
pub use port::MiniBpm;

/// The original C++ MiniBPM, through FFI (the `original` feature).
#[cfg(minibpm)]
pub mod original {
    use std::ffi::c_int;

    #[repr(C)]
    pub struct MiniBpmHandle {
        _private: [u8; 0],
    }

    extern "C" {
        pub fn minibpm_new(sample_rate: f32) -> *mut MiniBpmHandle;
        pub fn minibpm_free(h: *mut MiniBpmHandle);
        pub fn minibpm_set_bpm_range(h: *mut MiniBpmHandle, min: f64, max: f64);
        pub fn minibpm_estimate_tempo_of_samples(h: *mut MiniBpmHandle, samples: *const f32, nsamples: c_int) -> f64;
    }

    /// Safe wrapper around the C++ MiniBPM.
    pub struct MiniBpm {
        ptr: *mut MiniBpmHandle,
    }

    // A single-threaded estimator, only ever touched from one thread.
    unsafe impl Send for MiniBpm {}

    impl MiniBpm {
        pub fn new(sample_rate: f32) -> Self {
            let ptr = unsafe { minibpm_new(sample_rate) };
            assert!(!ptr.is_null(), "minibpm_new returned null");
            Self { ptr }
        }

        pub fn set_bpm_range(&mut self, min: f64, max: f64) {
            unsafe { minibpm_set_bpm_range(self.ptr, min, max) }
        }

        /// The tempo of mono `samples`, or `None` where it finds none.
        pub fn estimate_tempo(&mut self, samples: &[f32]) -> Option<f64> {
            let bpm = unsafe { minibpm_estimate_tempo_of_samples(self.ptr, samples.as_ptr(), samples.len() as c_int) };
            if bpm > 0.0 { Some(bpm) } else { None }
        }
    }

    impl Drop for MiniBpm {
        fn drop(&mut self) { unsafe { minibpm_free(self.ptr) } }
    }
}

/// The port against the original, on the same audio: the same tempo.
#[cfg(all(test, minibpm))]
mod port_tests {
    use super::{original::MiniBpm, port};

    /// A deterministic pseudo-random sequence (an LCG), so the tests need no crate.
    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
    }

    /// `secs` of a drum pattern at `bpm`: a decaying low thump on each beat,
    /// hats between, a bass note, and noise under it all.
    fn pattern(bpm: f64, sr: u32, secs: f64, seed: u32) -> Vec<f32> {
        let mut seed = seed;
        let n = (secs * sr as f64) as usize;
        let beat = 60.0 / bpm * sr as f64;
        (0..n).map(|i| {
            let t = i as f64 / beat;
            let into = (t - t.floor()) * beat / sr as f64;          // seconds into the beat
            let kick = (-into * 30.0).exp() * (2.0 * std::f64::consts::PI * (55.0 + 90.0 * (-into * 40.0).exp()) * into).sin();
            let off = ((t + 0.5) - (t + 0.5).floor()) * beat / sr as f64;
            let hat = (-off * 120.0).exp() * noise(&mut seed) as f64 * 0.3;
            let bass = 0.15 * (2.0 * std::f64::consts::PI * 41.2 * i as f64 / sr as f64).sin();
            (0.8 * kick + hat + bass + 0.02 * noise(&mut seed) as f64) as f32
        }).collect()
    }

    fn both(samples: &[f32], sr: f32, range: Option<(f64, f64)>) -> (Option<f64>, Option<f64>) {
        let mut c = MiniBpm::new(sr);
        let mut r = port::MiniBpm::new(sr);
        if let Some((lo, hi)) = range { c.set_bpm_range(lo, hi); r.set_bpm_range(lo, hi); }
        (c.estimate_tempo(samples), r.estimate_tempo(samples))
    }

    #[test]
    fn the_port_finds_the_tempo_the_original_does() {
        let mut checked = 0;
        for (i, &bpm) in [86.0, 100.0, 118.5, 124.0, 128.0, 132.0, 140.0, 150.0, 174.0].iter().enumerate() {
            for (sr, range) in [(44_100u32, None), (48_000, Some((60.0, 200.0)))] {
                let pcm = pattern(bpm, sr, 30.0, 7 + i as u32);
                let (c, r) = both(&pcm, sr as f32, range);
                let (c, r) = (c.expect("the original finds a tempo"), r.expect("the port finds a tempo"));
                assert!((c - r).abs() < 1e-6, "{bpm} BPM at {sr} Hz: original {c}, port {r}");
                checked += 1;
            }
        }
        assert_eq!(checked, 18);
    }

    #[test]
    fn the_port_agrees_on_noise_and_on_too_little_audio() {
        let mut seed = 1;
        let noise: Vec<f32> = (0..44_100 * 20).map(|_| noise(&mut seed)).collect();
        let (c, r) = both(&noise, 44_100.0, None);
        match (c, r) {
            (Some(c), Some(r)) => assert!((c - r).abs() < 1e-6, "noise: original {c}, port {r}"),
            (c, r) => assert_eq!(c.is_some(), r.is_some(), "noise: original {c:?}, port {r:?}"),
        }
        let short = pattern(128.0, 44_100, 1.0, 3);
        assert_eq!(both(&short, 44_100.0, None), (None, None), "a second of audio: no tempo from either");
        assert_eq!(both(&[], 44_100.0, None), (None, None));
    }
}
