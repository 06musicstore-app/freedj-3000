//! MiniBPM in Rust: a line-for-line port of `vendor/MiniBpm.cpp`
//! (`estimateTempoOfSamples` and the BPM range), for builds with no C++ to
//! link the original into (the browser).  Same arithmetic, in the same
//! types and order, so it gives the same tempo: `port_tests` checks it
//! against the C++ wherever both are built.
//!
//! ```text
//! MiniBPM
//! A fixed-tempo BPM estimator for music audio
//! Copyright 2012-2025 Particular Programs Ltd.
//!
//! This program is free software; you can redistribute it and/or
//! modify it under the terms of the GNU General Public License as
//! published by the Free Software Foundation; either version 2 of the
//! License, or (at your option) any later version.
//! ```
//!
//! The method, from the original: overlapping frames short enough for good
//! time resolution; per frame, a spectral-difference sum of the low band
//! (to ~550 Hz) and of one high bin (~9 kHz), and the frame's RMS;
//! autocorrelate each over the whole track, unity-normalised, and sum them
//! weighted 1 / 0.5 / 0.1; drag a comb filter over the plausible lags
//! (beats-per-bar multiples); weight toward 120-130 BPM; take the peak and
//! refine it.

use std::f64::consts::PI;

/// `Autocorrelation::bpmToLag`.
fn bpm_to_lag(bpm: f64, hops_per_sec: f64) -> i32 { ((60.0 / bpm) * hops_per_sec + 0.5) as i32 }
/// `Autocorrelation::lagToBpm`.
fn lag_to_bpm(lag: f64, hops_per_sec: f64) -> f64 { (60.0 * hops_per_sec) / lag }

/// `Autocorrelation::acfUnityNormalised`: the first `m` lags of `input`'s
/// autocorrelation, each over its overlap, scaled to a maximum of 1.
fn acf_unity_normalised(input: &[f64], m: usize, out: &mut [f64]) {
    let n = input.len();
    for i in 0..m {
        out[i] = 0.0;
        for j in i..n { out[i] += input[j] * input[j - i]; }
    }
    let mut max = 0.0;
    for i in 0..m {
        out[i] /= (n - i) as f64;
        if out[i] > max { max = out[i]; }
    }
    if max > 0.0 {
        for o in out.iter_mut().take(m) { *o /= max; }
    }
}

/// `FourierFilterbank`: the windowed DFT bins between two frequencies.
struct Filterbank {
    sin: Vec<Vec<f64>>,
    cos: Vec<Vec<f64>>,
}

impl Filterbank {
    fn new(n: i32, fs: f64, fmin: f64, fmax: f64) -> Filterbank {
        // As the original: int(floor(n * fmin) / fs), int(ceil(n * fmax) / fs).
        let binmin = ((n as f64 * fmin).floor() / fs) as i32;
        let binmax = ((n as f64 * fmax).ceil() / fs) as i32;
        let bins = binmax - binmin + 1;
        let twopi = PI * 2.0;
        let (mut sin, mut cos) = (Vec::new(), Vec::new());
        for i in 0..bins {
            let bin = i + binmin;
            let delta = (twopi * bin as f64) / n as f64;
            let (mut s, mut c) = (Vec::with_capacity(n as usize), Vec::with_capacity(n as usize));
            for j in 0..n {
                let angle = j as f64 * delta;
                let win = 0.5 - 0.5 * (twopi * j as f64 / n as f64).cos();
                s.push(angle.sin() * win);
                c.push(angle.cos() * win);
            }
            sin.push(s);
            cos.push(c);
        }
        Filterbank { sin, cos }
    }

    fn output_size(&self) -> usize { self.sin.len() }

    fn forward_magnitude(&self, input: &[f64], mag: &mut [f64]) {
        for i in 0..self.sin.len() {
            let (mut real, mut imag) = (0.0, 0.0);
            for (x, c) in input.iter().zip(&self.cos[i]) { real += x * c; }
            for (x, s) in input.iter().zip(&self.sin[i]) { imag += x * s; }
            mag[i] = (real * real + imag * imag).sqrt();
        }
    }
}

/// `ACFCombFilter::getContributingRange`.
fn contributing_range(lag: i32, multiple: i32) -> (i32, i32) {
    if multiple == 1 { return (lag, 1); }
    let base = (lag * multiple - multiple / 4).max(0);
    (base, multiple / 4 + multiple / 2)
}

/// `ACFCombFilter::filter`: each lag in `[min, max]`, the mean of the peaks
/// around it and its beats-per-bar multiples.
fn comb_filter(beats_per_bar: i32, min: i32, max: i32, acf: &[f64]) -> Vec<f64> {
    let len = acf.len() as i32;
    (0..=max - min).map(|i| {
        let lag = min + i;
        let (mut sum, mut n, mut multiple) = (0.0, 0, 1);
        loop {
            let (base, count) = contributing_range(lag, multiple);
            if base + count > len { break; }
            let mut peak = 0.0;
            for j in base..base + count {
                if j == base || acf[j as usize] > peak { peak = acf[j as usize]; }
            }
            sum += peak;
            n += 1;
            multiple = if multiple == 1 { beats_per_bar } else { multiple * 2 };
        }
        if n != 0 { sum / n as f64 } else { sum }
    }).collect()
}

/// `ACFCombFilter::refine`: the lag's tempo, interpolated at its peak and
/// those of its multiples that are nearly as strong.
fn refine(beats_per_bar: i32, lag: i32, acf: &[f64], hops_per_sec: f64) -> f64 {
    let len = acf.len() as i32;
    let (mut multiple, mut interpolated, mut overall) = (1, lag as f64, 0.0);
    while multiple <= 16 {
        let (base, count) = contributing_range(lag, multiple);
        if base + count > len { break; }
        let (mut peak, mut pix) = (0.0, 0i32);
        let mut j = base;
        while j < len {
            if acf[j as usize] > peak { peak = acf[j as usize]; pix = j; }
            else if j >= base + count { break; }
            j += 1;
        }
        if peak > overall * 0.9 {
            let mut loc = pix as f64;
            if pix > 0 && pix + 1 < len {
                let (a, b, c) = (acf[pix as usize - 1], acf[pix as usize], acf[pix as usize + 1]);
                if b > a && b > c {
                    let d = a - 2.0 * b + c;
                    if d != 0.0 { loc += ((a - c) / d) / 2.0; }
                }
            }
            interpolated = loc / multiple as f64;
            if peak > overall { overall = peak; }
        }
        multiple = if multiple == 1 { beats_per_bar } else { multiple * 2 };
    }
    lag_to_bpm(interpolated, hops_per_sec)
}

/// MiniBPM's estimator, as `vendor/MiniBpm.h`'s `MiniBPM` is used here.
pub struct MiniBpm {
    sample_rate: f32,
    min_bpm: f64,
    max_bpm: f64,
    beats_per_bar: i32,
}

impl MiniBpm {
    pub fn new(sample_rate: f32) -> Self {
        MiniBpm { sample_rate, min_bpm: 55.0, max_bpm: 190.0, beats_per_bar: 4 }
    }

    pub fn set_bpm_range(&mut self, min: f64, max: f64) {
        self.min_bpm = min;
        self.max_bpm = max;
    }

    /// The tempo of mono `samples`, or `None` where it finds none (the
    /// original returns 0).
    pub fn estimate_tempo(&mut self, samples: &[f32]) -> Option<f64> {
        let bpm = self.estimate(samples);
        if bpm > 0.0 { Some(bpm) } else { None }
    }

    fn estimate(&self, samples: &[f32]) -> f64 {
        // The block holds ~6 bins up to 550 Hz; computed in float, as the
        // original (m_inputSampleRate is a float, the rest ints).
        const LF_MAX: i32 = 550;
        let block = ((self.sample_rate * 6.0) / LF_MAX as f32) as i32;
        let step = block / 2;
        if block <= 0 { return 0.0; }
        let fs = self.sample_rate as f64;
        let lf = Filterbank::new(block, fs, 0.0, LF_MAX as f64);
        let hf = Filterbank::new(block, fs, 9000.0, 9001.0);

        // processInputBlock over every whole block, a step apart.
        let (mut lfdf, mut hfdf, mut rmss) = (Vec::new(), Vec::new(), Vec::new());
        let mut input = vec![0.0f64; block as usize];
        let mut frame = vec![0.0f64; lf.output_size().max(hf.output_size())];
        let mut lfprev = vec![0.0f64; lf.output_size()];
        let mut hfprev = vec![0.0f64; hf.output_size()];
        let specdiff = |a: &[f64], b: &[f64]| a.iter().zip(b).fold(0.0, |t, (x, y)| t + (x * x - y * y).abs().sqrt());
        let mut i = 0usize;
        while i + (block as usize) < samples.len() {
            for (d, s) in input.iter_mut().zip(&samples[i..]) { *d = *s as f64; }
            let mut rms = 0.0;
            for x in &input { rms += x * x; }
            rmss.push((rms / block as f64).sqrt());
            let n = lf.output_size();
            lf.forward_magnitude(&input, &mut frame[..n]);
            lfdf.push(specdiff(&frame[..n], &lfprev));
            lfprev.copy_from_slice(&frame[..n]);
            let n = hf.output_size();
            hf.forward_magnitude(&input, &mut frame[..n]);
            hfdf.push(specdiff(&frame[..n], &hfprev));
            hfprev.copy_from_slice(&frame[..n]);
            i += step as usize;
        }
        self.finish(&lfdf, &hfdf, &rmss, step)
    }

    fn finish(&self, lfdf: &[f64], hfdf: &[f64], rms: &[f64], step: i32) -> f64 {
        // Float, then widened: the original divides a float by an int.
        let hops_per_sec = (self.sample_rate / step as f32) as f64;
        let df_len = lfdf.len() as i32;

        // No use for any lag beyond 4 bars at the minimum BPM.
        let bar_pm = self.min_bpm / (4 * self.beats_per_bar) as f64;
        let mut acf_len = bpm_to_lag(bar_pm, hops_per_sec);
        while acf_len > df_len { acf_len /= 2; }
        if acf_len <= 0 { return 0.0; }
        let m = acf_len as usize;

        let mut acf = vec![0.0f64; m];
        let mut temp = vec![0.0f64; m];
        acf_unity_normalised(lfdf, m, &mut temp);
        for i in 0..m { acf[i] += temp[i]; }
        acf_unity_normalised(hfdf, m, &mut temp);
        for i in 0..m { acf[i] += temp[i] * 0.5; }
        acf_unity_normalised(rms, m, &mut temp);
        for i in 0..m { acf[i] += temp[i] * 0.1; }

        let minlag = bpm_to_lag(self.max_bpm, hops_per_sec);
        let maxlag = bpm_to_lag(self.min_bpm, hops_per_sec);
        if acf_len < maxlag { return 0.0; }   // not enough data

        let mut cf = comb_filter(self.beats_per_bar, minlag, maxlag, &acf);
        // unityNormalise: to [0, 1] over its range.
        let (mut max, mut min) = (0.0, 0.0);
        for (i, &v) in cf.iter().enumerate() {
            if i == 0 || v > max { max = v; }
            if i == 0 || v < min { min = v; }
        }
        if max > min { for v in cf.iter_mut() { *v = (*v - min) / (max - min); } }

        // Perceptual weighting: prefer middling tempi.
        for (i, v) in cf.iter_mut().enumerate() {
            let bpm = lag_to_bpm((minlag + i as i32) as f64, hops_per_sec);
            let centre = 130.0;
            let weight = if bpm < centre { 1.0 - ((centre - bpm).abs() / 100.0).powf(2.4) }
                         else { 1.0 - ((centre - bpm).abs() / 80.0).powf(2.4) };
            *v *= weight.max(0.0);
        }

        // The strongest local peak (a multimap's last among equals), refined.
        let mut best: Option<(f64, usize)> = None;
        for i in 1..cf.len().saturating_sub(1) {
            if cf[i] > cf[i - 1] && cf[i] > cf[i + 1] && best.is_none_or(|(v, _)| cf[i] >= v) {
                best = Some((cf[i], i));
            }
        }
        let Some((_, i)) = best else { return 0.0 };
        refine(self.beats_per_bar, minlag + i as i32, &acf, hops_per_sec)
    }
}
