//! The deck's sound from an AudioWorklet, in the threaded build. The
//! worklet instantiates the module on the shared memory and runs the deck's
//! processor there, a 128-frame quantum at a time on the browser's audio
//! thread: nothing on the page's thread, so drawing, loading and browsing
//! can't make it skip. (The render path takes no lock it would wait on:
//! the ring is `try_lock`ed, the rest is atomics.)

use crate::workers::{asset, STACK};
use opendeck_app::Render;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AudioContext, AudioWorkletNode, AudioWorkletNodeOptions};

/// The deck's render callback, as worklet.js holds it.
#[wasm_bindgen]
pub struct WorkletRender {
    render: Render,
    inter: Vec<f32>,
    planar: Vec<f32>,
}

#[wasm_bindgen]
impl WorkletRender {
    /// The callback the page left at `ptr` (once; worklet.js's constructor).
    pub fn unpack(ptr: u32) -> WorkletRender {
        // SAFETY: `ptr` is the Box `start` leaked for this node alone.
        *unsafe { Box::from_raw(ptr as *mut WorkletRender) }
    }

    /// Render `frames` frames; where they are in memory, left then right.
    /// Allocates only when a quantum is longer than any before it.
    pub fn process(&mut self, frames: usize) -> u32 {
        if self.inter.len() < frames * 2 { self.inter.resize(frames * 2, 0.0); self.planar.resize(frames * 2, 0.0); }
        self.render.fill(&mut self.inter[..frames * 2]);
        let (l, r) = self.planar.split_at_mut(frames);
        for i in 0..frames { l[i] = self.inter[2 * i]; r[i] = self.inter[2 * i + 1]; }
        self.planar.as_ptr() as u32
    }
}

/// What keeps the output going, filled in once the worklet is up.
pub type Keep = Rc<RefCell<Option<Box<dyn Any>>>>;

/// Start the worklet on `ctx` with `render`; where the worklet can't be
/// had, the ScriptProcessorNode with the same render.
pub fn start(ctx: AudioContext, render: Render) -> Keep {
    let keep: Keep = Rc::new(RefCell::new(None));
    let k = Rc::clone(&keep);
    wasm_bindgen_futures::spawn_local(async move {
        let render = match node(&ctx, render).await {
            Ok(node) => {
                log::info!("Web Audio at {} Hz, the deck in an AudioWorklet", ctx.sample_rate());
                *k.borrow_mut() = Some(Box::new(node));
                return;
            }
            Err((e, render)) => { log::warn!("AudioWorklet: {e:?}; a ScriptProcessorNode instead"); render }
        };
        match crate::audio::script_processor(&ctx, render) {
            Ok(held) => *k.borrow_mut() = Some(held),
            Err(e) => log::error!("no audio output: {e:#}"),
        }
    });
    keep
}

/// The worklet's node, playing; the render back on failure.
async fn node(ctx: &AudioContext, render: Render) -> Result<AudioWorkletNode, (JsValue, Render)> {
    let added = match ctx.audio_worklet() {
        Ok(w) => match w.add_module(&asset("worklet.js")) { Ok(p) => JsFuture::from(p).await.map(drop), Err(e) => Err(e) },
        Err(e) => Err(e),
    };
    if let Err(e) = added { return Err((e, render)); }
    let ptr = Box::into_raw(Box::new(WorkletRender { render, inter: Vec::new(), planar: Vec::new() }));
    let made = (|| {
        let p = js_sys::Object::new();
        js_sys::Reflect::set(&p, &"module".into(), &wasm_bindgen::module())?;
        js_sys::Reflect::set(&p, &"memory".into(), &wasm_bindgen::memory())?;
        js_sys::Reflect::set(&p, &"stack".into(), &STACK.into())?;
        js_sys::Reflect::set(&p, &"ptr".into(), &(ptr as u32).into())?;
        let opts = AudioWorkletNodeOptions::new();
        opts.set_number_of_inputs(0);
        opts.set_number_of_outputs(1);
        opts.set_output_channel_count(&js_sys::Array::of1(&2.into()));
        opts.set_processor_options(Some(&p));
        let node = AudioWorkletNode::new_with_options(ctx, "opendeck-deck", &opts)?;
        node.connect_with_audio_node(&ctx.destination())?;
        Ok::<_, JsValue>(node)
    })();
    match made {
        Ok(node) => Ok(node),
        // SAFETY: the node was not made, so nothing else took `ptr`.
        Err(e) => Err((e, unsafe { Box::from_raw(ptr) }.render)),
    }
}
