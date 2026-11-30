//! Background jobs on Web Workers, in the threaded build (wasm atomics, the
//! page cross-origin isolated). Each worker instantiates the same module on
//! the same shared memory, so a job is the very closure the deck spawned:
//! a track load decodes and analyses there and sends its result down the
//! deck's channel, and the page's thread only draws.
//!
//! [`Spawn`] promises what a thread per job gives (a job never waits behind
//! another: a load may wait on a job it started), so a job goes to an idle
//! worker if one is free and to a new worker if not; a worker that finishes
//! waits for the next. The page's thread never blocks: it only sends. A job
//! may spawn too (a worker starts a worker; worker.js carries the page's
//! glue URL and build over).

use opendeck_app::Spawn;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::*;

type Job = Box<dyn FnOnce() + Send>;

/// Each worker's stack: Rust's own default for a thread.
pub const STACK: u32 = 2 << 20;

/// What a worker shares: the queue it takes jobs from, and the count of
/// workers waiting on it.
struct Shared {
    jobs: Mutex<Receiver<Job>>,
    idle: AtomicUsize,
}

pub struct Workers {
    tx: Sender<Job>,
    shared: Arc<Shared>,
    started: AtomicUsize,
}

impl Workers {
    /// A pool with `warm` workers started ahead of the first job.
    pub fn new(warm: usize) -> Workers {
        let (tx, rx) = channel();
        let w = Workers { tx, shared: Arc::new(Shared { jobs: Mutex::new(rx), idle: AtomicUsize::new(0) }), started: AtomicUsize::new(0) };
        for _ in 0..warm {
            // A warm worker counts as idle from the start: its first job
            // waits in the queue until it is up.
            w.shared.idle.fetch_add(1, Ordering::SeqCst);
            if let Err(e) = w.start_worker() { w.shared.idle.fetch_sub(1, Ordering::SeqCst); log::warn!("worker: {e:?}"); }
        }
        w
    }

    fn start_worker(&self) -> Result<(), JsValue> {
        let opts = web_sys::WorkerOptions::new();
        opts.set_type(web_sys::WorkerType::Module);
        opts.set_name(&format!("opendeck-job-{}", self.started.fetch_add(1, Ordering::Relaxed)));
        let worker = web_sys::Worker::new_with_options(&asset("worker.js"), &opts)?;
        let ptr = Box::into_raw(Box::new(Arc::clone(&self.shared))) as u32;
        let msg = js_sys::Object::new();
        js_sys::Reflect::set(&msg, &"module".into(), &wasm_bindgen::module())?;
        js_sys::Reflect::set(&msg, &"memory".into(), &wasm_bindgen::memory())?;
        js_sys::Reflect::set(&msg, &"glue".into(), &glue_url().into())?;
        js_sys::Reflect::set(&msg, &"build".into(), &build().into())?;
        js_sys::Reflect::set(&msg, &"stack".into(), &STACK.into())?;
        js_sys::Reflect::set(&msg, &"ptr".into(), &ptr.into())?;
        worker.post_message(&msg)?;
        // The worker runs for the page's life; nothing holds it but itself.
        std::mem::forget(worker);
        Ok(())
    }
}

impl Spawn for Workers {
    fn spawn(&self, name: &str, job: Job) -> std::io::Result<()> {
        // Take an idle worker if there is one; else start one for this job.
        let idle = &self.shared.idle;
        let mut n = idle.load(Ordering::SeqCst);
        let had_idle = loop {
            if n == 0 { break false; }
            match idle.compare_exchange(n, n - 1, Ordering::SeqCst, Ordering::SeqCst) { Ok(_) => break true, Err(now) => n = now }
        };
        if !had_idle {
            // The new worker takes this job (or another queued one) first.
            self.start_worker().map_err(|e| std::io::Error::other(format!("{e:?}")))?;
        }
        log::debug!("job {name}{}", if had_idle { "" } else { " (new worker)" });
        self.tx.send(job).map_err(|_| std::io::Error::other("job queue closed"))
    }
}

/// A worker's life, called by worker.js once the module is up on the shared
/// memory: take jobs until the page goes. Blocking is allowed here.
#[wasm_bindgen]
pub fn worker_entry(ptr: u32) {
    // SAFETY: `ptr` is the Box start_worker leaked for this worker alone.
    let shared = unsafe { Box::from_raw(ptr as *mut Arc<Shared>) };
    loop {
        let job = match shared.jobs.lock() {
            Ok(rx) => match rx.recv() { Ok(j) => j, Err(_) => return },
            Err(_) => return,
        };
        job();
        shared.idle.fetch_add(1, Ordering::SeqCst);
    }
}

/// The glue module's URL, as the page loaded it (index.html sets it).
pub fn glue_url() -> String {
    js_sys::Reflect::get(&js_sys::global(), &"opendeckGlue".into()).ok().and_then(|v| v.as_string())
        .unwrap_or_else(|| asset("pkg-mt/opendeck_web.js"))
}

/// A file beside the page, stamped with the page's build as the glue is,
/// so a worker or worklet never loads a stale copy.
pub fn asset(name: &str) -> String {
    let build = build();
    if build.is_empty() { format!("./{name}") } else { format!("./{name}?v={build}") }
}

/// The page's build stamp (the commit, from CI; empty locally).
fn build() -> String {
    js_sys::Reflect::get(&js_sys::global(), &"opendeckBuild".into()).ok().and_then(|v| v.as_string()).unwrap_or_default()
}
