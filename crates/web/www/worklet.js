// The deck's processor on the browser's audio thread (crates/web/src/
// worklet.rs): the page's module instantiated on the page's shared memory,
// rendering each 128-frame quantum. A worklet can't import() at run time,
// so the glue's URL is written here; CI stamps __BUILD__ with the commit,
// as in index.html, so it is always the page's own build.
import "./worklet-polyfill.js";
import { initSync, WorkletRender } from "./pkg-mt/opendeck_web.js?v=__BUILD__";

class DeckProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    const { module, memory, stack, ptr } = options.processorOptions;
    initSync({ module, memory, thread_stack_size: stack });
    this.memory = memory;
    this.render = WorkletRender.unpack(ptr);
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    const n = out[0].length;
    const at = this.render.process(n);
    // The memory may have grown since the last quantum: view it afresh.
    const both = new Float32Array(this.memory.buffer, at, n * 2);
    out[0].set(both.subarray(0, n));
    if (out[1]) out[1].set(both.subarray(n));
    return true;
  }
}

registerProcessor("opendeck-deck", DeckProcessor);
