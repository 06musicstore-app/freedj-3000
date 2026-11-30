//! The deck's sound through Web Audio.
//!
//! In the threaded build (the page cross-origin isolated) the deck's
//! processor runs in an AudioWorklet on the browser's audio thread
//! ([`crate::worklet`]). Otherwise a `ScriptProcessorNode` asks for each
//! buffer on the page's own thread and the processor runs there
//! ([`AudioOut::runs_processor`]): one thread, no shared memory needed, but
//! a busy page can make it skip.
//!
//! Browsers start audio suspended until the page is touched, so the first
//! pointer or key press resumes it. The page has the context too
//! (`window.opendeckAudio`): it shows a TURN ON SOUND button while the
//! context isn't running (index.html), and never blocks the deck.

use anyhow::{anyhow, Result};
use opendeck_app::{AudioOut, Format, Render, RenderSource, Running};
use std::any::Any;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{AudioContext, AudioProcessingEvent};

/// Frames per ScriptProcessorNode callback: ~43 ms at 48 kHz, enough to
/// cover the page's frame and the stretching done in the callback.
const BUFFER_FRAMES: u32 = 2048;

pub struct WebAudioOut {
    ctx: Option<AudioContext>,
}

impl WebAudioOut {
    pub fn new() -> WebAudioOut {
        let opts = web_sys::AudioContextOptions::new();
        opts.set_latency_hint(&JsValue::from_str("interactive"));
        let ctx = AudioContext::new_with_context_options(&opts).map_err(|e| log::error!("no Web Audio: {e:?}")).ok();
        // For the page's button.
        if let (Some(w), Some(c)) = (web_sys::window(), &ctx) {
            let _ = js_sys::Reflect::set(&w, &"opendeckAudio".into(), c);
        }
        WebAudioOut { ctx }
    }
}

impl AudioOut for WebAudioOut {
    fn format(&self) -> Format {
        let sample_rate = self.ctx.as_ref().map_or(48_000.0, |c| c.sample_rate()) as u32;
        Format { sample_rate, channels: 2 }
    }

    fn runs_processor(&self) -> bool { true }

    fn start(self: Box<Self>, src: RenderSource) -> Result<Running> {
        let ctx = self.ctx.ok_or_else(|| anyhow!("no Web Audio in this browser"))?;
        let resume = resume_on_touch(&ctx);
        let output: Box<dyn Any> = if cfg!(target_feature = "atomics") {
            Box::new(threaded(ctx.clone(), src.render()))
        } else {
            script_processor(&ctx, src.render())?
        };
        Ok(Running::holding((ctx, output, resume)))
    }
}

#[cfg(target_feature = "atomics")]
fn threaded(ctx: AudioContext, render: Render) -> crate::worklet::Keep { crate::worklet::start(ctx, render) }
#[cfg(not(target_feature = "atomics"))]
fn threaded(_ctx: AudioContext, _render: Render) { unreachable!("no AudioWorklet without the threaded build") }

/// `render` played by a ScriptProcessorNode on the page's thread; what
/// keeps it going.
pub fn script_processor(ctx: &AudioContext, mut render: Render) -> Result<Box<dyn Any>> {
    let node = ctx
        .create_script_processor_with_buffer_size_and_number_of_input_channels_and_number_of_output_channels(BUFFER_FRAMES, 0, 2)
        .map_err(|e| anyhow!("ScriptProcessorNode: {e:?}"))?;
    let mut inter = vec![0f32; BUFFER_FRAMES as usize * 2];
    let (mut left, mut right) = (vec![0f32; BUFFER_FRAMES as usize], vec![0f32; BUFFER_FRAMES as usize]);
    let on_audio = Closure::<dyn FnMut(AudioProcessingEvent)>::new(move |ev: AudioProcessingEvent| {
        let Ok(buf) = ev.output_buffer() else { return };
        let n = buf.length() as usize;
        if inter.len() < n * 2 { inter.resize(n * 2, 0.0); left.resize(n, 0.0); right.resize(n, 0.0); }
        render.fill(&mut inter[..n * 2]);
        for i in 0..n { left[i] = inter[2 * i]; right[i] = inter[2 * i + 1]; }
        let _ = buf.copy_to_channel(&mut left[..n], 0);
        let _ = buf.copy_to_channel(&mut right[..n], 1);
    });
    node.set_onaudioprocess(Some(on_audio.as_ref().unchecked_ref()));
    node.connect_with_audio_node(&ctx.destination()).map_err(|e| anyhow!("connect: {e:?}"))?;
    log::info!("Web Audio at {} Hz, {BUFFER_FRAMES}-frame ScriptProcessorNode buffers", ctx.sample_rate());
    Ok(Box::new((node, on_audio)))
}

/// Audio starts suspended until the page is touched: resume it then.
fn resume_on_touch(ctx: &AudioContext) -> Closure<dyn FnMut()> {
    let resume = {
        let ctx = ctx.clone();
        Closure::<dyn FnMut()>::new(move || {
            if ctx.state() != web_sys::AudioContextState::Running { let _ = ctx.resume(); }
        })
    };
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        // The release as well as the press: Safari takes a tap's end, not
        // its start, as leave to play.
        for ev in ["pointerdown", "pointerup", "touchend", "click", "keydown"] {
            let _ = doc.add_event_listener_with_callback(ev, resume.as_ref().unchecked_ref());
        }
    }
    resume
}
