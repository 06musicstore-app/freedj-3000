//! The browser's stem model, in the threaded build: HTDemucs in ONNX Runtime
//! Web on WebGPU (www/stems.js), behind the deck's [`PlatformModel`].
//!
//! A split runs on a Web Worker like any job (separate.rs: chunking,
//! normalising, crossfading), and each 7.8 s chunk goes through
//! [`WebSeparator`]: the spectrogram is made there, in Rust, exactly as
//! Demucs makes it (opendeck-demucs's `spec`); the model runs on the page's
//! thread, where WebGPU and the JS runtime are, asked through a channel the
//! worker waits on (a worker may block; the page never does); and the
//! frequency branch comes back through the inverse STFT, added to the time
//! branch, as `HTDemucs.forward` ends.
//!
//! The model downloads when STEMS is turned on (the MENU says how big first)
//! and is kept in the browser's Cache Storage, so it is fetched once.

use opendeck_app::{Fetch, PlatformModel, Separator};
use opendeck_demucs::spec;
use realfft::num_complex::Complex32;
use realfft::RealFftPlanner;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

/// HTDemucs's fixed chunk: 7.8 s at 44.1 kHz.
const SEG: usize = 343_980;
/// What the 21 pieces come to (www/stems.js `TOTAL_BYTES`).
const DOWNLOAD_BYTES: u64 = 125_881_245;

type Branches = Result<(Vec<f32>, Vec<f32>), String>;

/// What the page's thread is asked to do.
enum Ask {
    Fetch,
    /// A line for the page's console (a worker's own console is out of
    /// view of most tools).
    Note(String),
    Run { mix: Vec<f32>, mag: Vec<f32>, reply: Sender<Branches> },
}

pub struct WebStems {
    state: Arc<Mutex<Fetch>>,
    asked: AtomicBool,
    tx: Sender<Ask>,
    /// The last chunk's time, ms (0: none yet), so the next split's first
    /// run is aimed as close ahead of the playhead as the rest.
    chunk_ms: Arc<AtomicU64>,
}

impl WebStems {
    /// The model, served from the page's thread (call it there).
    pub fn start() -> Arc<WebStems> {
        let (tx, rx) = channel();
        let state = Arc::new(Mutex::new(Fetch::Idle));
        wasm_bindgen_futures::spawn_local(serve(rx, Arc::clone(&state)));
        Arc::new(WebStems { state, asked: AtomicBool::new(false), tx, chunk_ms: Arc::new(AtomicU64::new(0)) })
    }
}

impl PlatformModel for WebStems {
    fn download_bytes(&self) -> u64 { DOWNLOAD_BYTES }

    fn fetch(&self) {
        // Again after a failure (no network then); once otherwise.
        let failed = matches!(self.state(), Fetch::Failed(_));
        if self.asked.swap(true, Ordering::SeqCst) && !failed { return; }
        if matches!(self.state(), Fetch::Ready) { return; }
        let _ = self.tx.send(Ask::Fetch);
    }

    fn state(&self) -> Fetch { self.state.lock().map(|s| s.clone()).unwrap_or(Fetch::Idle) }

    fn separator(&self) -> anyhow::Result<Box<dyn Separator>> {
        Ok(Box::new(WebSeparator { tx: self.tx.clone(), planner: RealFftPlanner::new(), checked: false, chunk_ms: Arc::clone(&self.chunk_ms) }))
    }
}

/// One split's separator, on the split's worker.
struct WebSeparator {
    tx: Sender<Ask>,
    planner: RealFftPlanner<f32>,
    /// The first chunk's stems were checked against its mix (the log).
    checked: bool,
    chunk_ms: Arc<AtomicU64>,
}

impl Separator for WebSeparator {
    fn segment(&self) -> usize { SEG }

    /// The last chunk's time; a second before any (a GPU's ~0.9 s, not a
    /// CPU's 2 s guess).
    fn chunk_hint(&self) -> Option<f64> {
        let ms = self.chunk_ms.load(Ordering::Relaxed);
        Some(if ms == 0 { 1.0 } else { ms as f64 / 1000.0 })
    }

    fn run(&mut self, mix: &[f32], out: &mut [f32]) -> anyhow::Result<()> {
        let t0 = js_sys::Date::now();
        anyhow::ensure!(mix.len() == 2 * SEG && out.len() == 8 * SEG, "chunk of {} / {} samples", mix.len(), out.len());
        let (fq, t) = (spec::BINS, spec::frames(SEG));
        // The spectrogram, complex as channels (ch0 re, ch0 im, ch1 re,
        // ch1 im), channel-major as the model takes it: [4, F, T].
        let mut mag = vec![0f32; 4 * fq * t];
        for c in 0..2 {
            let z = spec::spec(&mix[c * SEG..(c + 1) * SEG], &mut self.planner);
            for f in 0..fq {
                for tt in 0..t {
                    let v = z[f * t + tt];
                    mag[((2 * c) * fq + f) * t + tt] = v.re;
                    mag[((2 * c + 1) * fq + f) * t + tt] = v.im;
                }
            }
        }
        let (reply, rx) = channel();
        self.tx.send(Ask::Run { mix: mix.to_vec(), mag, reply }).map_err(|_| anyhow::anyhow!("the page's model is gone"))?;
        let (x, xt) = rx.recv().map_err(|_| anyhow::anyhow!("the page's model is gone"))?.map_err(|e| anyhow::anyhow!("stem model: {e}"))?;
        anyhow::ensure!(x.len() == 16 * fq * t && xt.len() == 8 * SEG, "model output {} / {} values", x.len(), xt.len());
        // Each stem and channel: the frequency branch [4 stems, 4, F, T]
        // through the inverse STFT, plus the time branch [4, 2, SEG].
        let mut zc = vec![Complex32::new(0.0, 0.0); fq * t];
        for s in 0..4 {
            for c in 0..2 {
                let (re, im) = ((s * 4 + 2 * c) * fq, (s * 4 + 2 * c + 1) * fq);
                for f in 0..fq {
                    for tt in 0..t { zc[f * t + tt] = Complex32::new(x[(re + f) * t + tt], x[(im + f) * t + tt]); }
                }
                let w = spec::ispec(&zc, t, SEG, &mut self.planner);
                let o = &mut out[(s * 2 + c) * SEG..(s * 2 + c + 1) * SEG];
                let b = &xt[(s * 2 + c) * SEG..(s * 2 + c + 1) * SEG];
                for i in 0..SEG { o[i] = w[i] + b[i]; }
            }
        }
        self.chunk_ms.store((js_sys::Date::now() - t0).max(1.0) as u64, Ordering::Relaxed);
        if !self.checked {
            self.checked = true;
            let _ = self.tx.send(Ask::Note(format!("stems: first chunk, the stems sum to the mix within {:.1} dB", residual_db(mix, out))));
        }
        Ok(())
    }
}

/// How far the four stems' sum is from the mix, dB (more negative is
/// closer): a check that the model's two branches were put back together
/// at the right scale. Demucs's stems sum to well under -20 dB of the mix.
fn residual_db(mix: &[f32], stems: &[f32]) -> f64 {
    let (mut e, mut m) = (0f64, 0f64);
    for c in 0..2 {
        for i in 0..SEG {
            let x = mix[c * SEG + i] as f64;
            let sum: f64 = (0..4).map(|s| stems[(s * 2 + c) * SEG + i] as f64).sum();
            e += (x - sum).powi(2);
            m += x * x;
        }
    }
    10.0 * (e.max(1e-20) / m.max(1e-20)).log10()
}

/// The page's side: takes the asks in order, one at a time (never two
/// model runs at once), between frames.
async fn serve(rx: Receiver<Ask>, state: Arc<Mutex<Fetch>>) {
    let set = |s: Fetch| { if let Ok(mut g) = state.lock() { *g = s; } };
    let module = match import(&crate::workers::asset("stems.js")).await {
        Ok(m) => m,
        Err(e) => { log::warn!("stems: no stem model here: {e}"); set(Fetch::Unsupported); return; }
    };
    if matches!(call(&module, "cached", &[]).await.map(|v| v.as_bool()), Ok(Some(true))) {
        log::info!("stems: the stem model is in the browser's cache");
        set(Fetch::Ready);
    }
    loop {
        let ask = match rx.try_recv() {
            Ok(a) => a,
            Err(std::sync::mpsc::TryRecvError::Empty) => { sleep(15).await; continue; }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
        };
        match ask {
            Ask::Fetch => {
                set(Fetch::Downloading { got: 0, total: DOWNLOAD_BYTES });
                let st = Arc::clone(&state);
                let progress = Closure::<dyn FnMut(f64, f64)>::new(move |got: f64, total: f64| {
                    if let Ok(mut g) = st.lock() { *g = Fetch::Downloading { got: got as u64, total: total as u64 }; }
                });
                let t0 = js_sys::Date::now();
                match call(&module, "download", &[progress.as_ref().clone()]).await {
                    Ok(_) => { log::info!("stems: stem model downloaded in {:.1} s", (js_sys::Date::now() - t0) / 1000.0); set(Fetch::Ready); }
                    Err(e) => { log::warn!("stems: stem model download: {e}"); set(Fetch::Failed(e)); }
                }
            }
            Ask::Note(line) => log::info!("{line}"),
            Ask::Run { mix, mag, reply } => {
                let mix = js_sys::Float32Array::from(&mix[..]);
                let mag = js_sys::Float32Array::from(&mag[..]);
                let got = match call(&module, "run", &[mix.into(), mag.into()]).await {
                    Ok(r) => branch(&r, "x").and_then(|x| branch(&r, "xt").map(|xt| (x, xt))),
                    Err(e) => Err(e),
                };
                let _ = reply.send(got);
            }
        }
    }
}

/// `r[name]` as a Float32Array, copied out.
fn branch(r: &JsValue, name: &str) -> Result<Vec<f32>, String> {
    js_sys::Reflect::get(r, &name.into()).ok()
        .and_then(|v| v.dyn_into::<js_sys::Float32Array>().ok())
        .map(|a| a.to_vec())
        .ok_or_else(|| format!("the model returned no {name}"))
}

/// `import(url)`: the module, once it has loaded.
async fn import(url: &str) -> Result<JsValue, String> {
    // Against the page's address: a bare import() here would resolve
    // against the glue module's folder (pkg-mt/).
    let f = js_sys::Function::new_with_args("u", "return import(new URL(u, globalThis.location.href).href)");
    let p = f.call1(&JsValue::NULL, &url.into()).map_err(err)?;
    JsFuture::from(js_sys::Promise::from(p)).await.map_err(err)
}

/// `module[name](...args)`, awaited.
async fn call(module: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, String> {
    let f: js_sys::Function = js_sys::Reflect::get(module, &name.into()).map_err(err)?.dyn_into().map_err(|_| format!("stems.js has no {name}"))?;
    let a = js_sys::Array::new();
    for v in args { a.push(v); }
    let r = f.apply(&JsValue::NULL, &a).map_err(err)?;
    match r.dyn_into::<js_sys::Promise>() {
        Ok(p) => JsFuture::from(p).await.map_err(err),
        Err(v) => Ok(v),
    }
}

fn err(e: JsValue) -> String {
    js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()).unwrap_or_else(|| format!("{e:?}"))
}

/// A pause on the page's event loop.
async fn sleep(ms: i32) {
    let p = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() { let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms); }
    });
    let _ = JsFuture::from(p).await;
}
