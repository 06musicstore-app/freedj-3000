//! Does a seek land on the same samples as decoding from the top?
//! `cargo run -p opendeck-decode --example seek_exact -- FILE [preroll_frames]`
use opendeck_decode::open_decoder;
use std::path::Path;

fn all(path: &Path) -> (Vec<f32>, usize) {
    let mut d = open_decoder(path).unwrap();
    let ch = d.channels() as usize;
    let mut v = Vec::new();
    let mut buf = vec![0f32; 4096 * ch];
    loop { let n = d.decode(&mut buf).unwrap(); if n == 0 { break } v.extend_from_slice(&buf[..n * ch]); }
    (v, ch)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = Path::new(&args[1]);
    let preroll: u64 = args.get(2).map(|s| s.parse().unwrap()).unwrap_or(0);
    let (full, ch) = all(path);
    let frames = full.len() / ch;
    println!("{}: {frames} frames, {ch} ch", path.display());
    let mut worst = 0f32;
    let mut off_worst = 0i64;
    for k in 1..20u64 {
        let target = frames as u64 * k / 21 + k * 977;
        let mut d = open_decoder(path).unwrap();
        let from = target.saturating_sub(preroll);
        let actual = d.seek(from).unwrap();
        // decode from `actual`, skip to target
        let mut got = Vec::new();
        let mut buf = vec![0f32; 4096 * ch];
        while got.len() / ch < (target - actual.min(target)) as usize + 8192 {
            let n = d.decode(&mut buf).unwrap(); if n == 0 { break } got.extend_from_slice(&buf[..n * ch]);
        }
        let skip = (target.saturating_sub(actual)) as usize * ch;
        let a = &got[skip.min(got.len())..];
        let b = &full[target as usize * ch..];
        let n = a.len().min(b.len()).min(8192 * ch);
        let diff = (0..n).map(|i| (a[i] - b[i]).abs()).fold(0f32, f32::max);
        // best alignment offset within ±3000 frames, by first-1024 frame error
        let mut best = (0i64, f32::MAX);
        for o in -3000i64..=3000 {
            let bs = target as i64 + o; if bs < 0 { continue }
            let bs = bs as usize * ch; if bs + 1024 * ch > full.len() || a.len() < 1024 * ch { continue }
            let e: f32 = (0..1024 * ch).map(|i| (a[i] - full[bs + i]).abs()).sum();
            if e < best.1 { best = (o, e); }
        }
        if diff > worst { worst = diff; off_worst = best.0; }
        println!("target {target:>9} from {from:>9} actual {actual:>9} maxdiff {diff:.6} best-offset {:+} err {:.4}", best.0, best.1);
    }
    println!("WORST maxdiff {worst:.6} (offset {off_worst:+})");
}
