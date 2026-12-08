//! A seek lands on the timeline of a decode from the top: what a deck that
//! keeps only parts of a track decoded (and decodes the rest again on demand)
//! stands on.  Fixtures: synthetic tone + noise, 44.1 kHz stereo.

use opendeck_decode::open_decoder;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name) }

fn decode_all(path: &Path) -> (Vec<f32>, usize) {
    let mut d = open_decoder(path).unwrap();
    let ch = d.channels() as usize;
    let (mut v, mut buf) = (Vec::new(), vec![0f32; 4096 * ch]);
    loop { let n = d.decode(&mut buf).unwrap(); if n == 0 { break } v.extend_from_slice(&buf[..n * ch]); }
    (v, ch)
}

/// `frames` frames from `target`, decoded after a seek to `preroll` frames
/// before it (the samples between are decoded and dropped).
fn decode_at(path: &Path, target: u64, preroll: u64, frames: usize) -> Vec<f32> {
    let mut d = open_decoder(path).unwrap();
    let ch = d.channels() as usize;
    let actual = d.seek(target.saturating_sub(preroll)).unwrap();
    assert!(actual <= target, "landed at {actual}, past {target}");
    let skip = (target - actual) as usize * ch;
    let (mut got, mut buf) = (Vec::new(), vec![0f32; 4096 * ch]);
    while got.len() < skip + frames * ch {
        let n = d.decode(&mut buf).unwrap(); if n == 0 { break } got.extend_from_slice(&buf[..n * ch]);
    }
    got.drain(..skip.min(got.len()));
    got.truncate(frames * ch);
    got
}

fn targets(frames: usize) -> Vec<u64> {
    // The top, inside an MP3's encoder delay, on and off packet boundaries.
    let mut t = vec![0, 1, 500, 1104, 1105, 1106, 1152, 4096, 44_100];
    t.extend((1..12).map(|k| (frames as u64 - 20_000) * k / 12 + k * 331));
    t
}

#[test]
fn an_mp3_seek_with_a_preroll_is_sample_exact() {
    // MP3 keeps its encoder delay (rekordbox's timeline); the format's seeks
    // do not, so they are shifted by it.  The pre-roll fills the bit
    // reservoir and the filter bank's overlap.
    let p = fixture("seek_noise.mp3");
    let (full, ch) = decode_all(&p);
    for t in targets(full.len() / ch) {
        let got = decode_at(&p, t, 4096, 4096);
        let want = &full[t as usize * ch..(t as usize + 4096) * ch];
        assert_eq!(got.len(), want.len(), "at {t}");
        let diff = got.iter().zip(want).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(diff < 1e-6, "at frame {t}: off by {diff}");
    }
}

#[test]
fn a_flac_seek_is_sample_exact() {
    let p = fixture("seek_noise.flac");
    let (full, ch) = decode_all(&p);
    for t in targets(full.len() / ch) {
        let got = decode_at(&p, t, 0, 2048);
        assert_eq!(got, full[t as usize * ch..(t as usize + 2048) * ch], "at frame {t}");
    }
}

#[test]
fn an_aac_seek_with_a_preroll_lands_on_the_same_frame() {
    // Aligned to the frame, but not bit-exact: the decoder's noise
    // substitution draws its noise afresh after a seek.  The level matches.
    let p = fixture("seek_noise.m4a");
    let (full, ch) = decode_all(&p);
    let n = 2048;
    for t in targets(full.len() / ch).into_iter().filter(|t| *t > 0) {
        let got = decode_at(&p, t, 4096, n);
        let at = |o: i64| -> f32 {
            let s = (t as i64 + o) as usize * ch;
            got.iter().zip(&full[s..s + n * ch]).map(|(a, b)| (a - b).powi(2)).sum()
        };
        let best = (-64i64..=64).filter(|o| t as i64 + o >= 0).min_by(|a, b| at(*a).total_cmp(&at(*b))).unwrap();
        assert_eq!(best, 0, "at frame {t}: best match {best:+} frames away");
        let energy: f32 = full[t as usize * ch..(t as usize + n) * ch].iter().map(|x| x * x).sum();
        let got_energy: f32 = got.iter().map(|x| x * x).sum();
        assert!((got_energy / energy - 1.0).abs() < 0.1, "at frame {t}: level {got_energy} against {energy}");
    }
}
