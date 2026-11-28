//! Write a synthetic timecode record (our own synthesis of the format the
//! decoder reads, not a recording of anyone's record) as 16-bit stereo WAV,
//! for feeding a deck's DVS input without a turntable: Overdeck's
//! `render_input`, or an interface's loopback.
//!
//!   cargo run -p opendeck-timecode --example tc_synth -- out.wav [seconds] [speed] [rate] [at_ms]
//!
//! Defaults: 10 s at 1.0 (33⅓ forward), 48 kHz, from 100 s into the record.
use opendeck_timecode::{decoder::synth::Signal, vinyl::START_MS, Format};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let path = a.get(1).expect("usage: tc_synth <out.wav> [seconds] [speed] [rate] [at_ms]");
    let arg = |i: usize, d: f64| a.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
    let (secs, speed, rate, at_ms) = (arg(2, 10.0), arg(3, 1.0), arg(4, 48_000.0) as u32, arg(5, 100_000.0));
    let mut sig = Signal::new(Format::SeratoVinyl, rate, START_MS as f64 + at_ms);
    let mut pcm = Vec::new();
    sig.render(speed, (secs * rate as f64) as usize, &mut pcm);
    let data = (pcm.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());          // PCM
    b.extend_from_slice(&2u16.to_le_bytes());          // stereo
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in pcm { b.extend_from_slice(&s.to_le_bytes()); }
    std::fs::write(path, b).expect("write");
    eprintln!("{path}: {secs} s at {speed}x, {rate} Hz");
}
