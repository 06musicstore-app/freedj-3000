//! The log. On the page's thread a line goes to the page's console; from a
//! worker or the AudioWorklet (the threaded build) it is sent to the page
//! and written there, marked `[worker]`, because a worker's console is a
//! separate one that most tools never see, and every track load and split
//! runs on a worker.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;
use wasm_bindgen::JsCast;

static TO_PAGE: OnceLock<Sender<(log::Level, String)>> = OnceLock::new();

struct Logger;
static LOGGER: Logger = Logger;

fn on_page() -> bool { js_sys::global().dyn_into::<web_sys::Window>().is_ok() }

fn write(level: log::Level, line: &str) {
    let v = wasm_bindgen::JsValue::from_str(line);
    match level {
        log::Level::Error => web_sys::console::error_1(&v),
        log::Level::Warn => web_sys::console::warn_1(&v),
        _ => web_sys::console::info_1(&v),
    }
}

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Info }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) { return; }
        let line = r.args().to_string();
        if on_page() { return write(r.level(), &line); }
        match TO_PAGE.get() {
            Some(tx) if tx.send((r.level(), format!("[worker] {line}"))).is_ok() => {}
            _ => write(r.level(), &line),
        }
    }

    fn flush(&self) {}
}

/// Set up the log, on the page's thread, before anything logs.
pub fn init() {
    let (tx, rx) = channel();
    let _ = TO_PAGE.set(tx);
    if log::set_logger(&LOGGER).is_ok() { log::set_max_level(log::LevelFilter::Info); }
    wasm_bindgen_futures::spawn_local(drain(rx));
}

/// Write what the workers sent, a few times a second.
async fn drain(rx: Receiver<(log::Level, String)>) {
    loop {
        for (level, line) in rx.try_iter() { write(level, &line); }
        let p = js_sys::Promise::new(&mut |resolve, _| {
            if let Some(w) = web_sys::window() { let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 100); }
        });
        let _ = wasm_bindgen_futures::JsFuture::from(p).await;
    }
}
