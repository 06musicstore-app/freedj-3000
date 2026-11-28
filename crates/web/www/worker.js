// A Web Worker for the threaded build's background jobs (crates/web/src/
// workers.rs). It instantiates the page's module on the page's shared
// memory, then runs jobs until the page goes. The page sends the glue's URL
// (the same build as its own) and its build stamp, kept here for jobs that
// start workers of their own.
self.onmessage = async ({ data }) => {
  globalThis.opendeckGlue = data.glue;
  globalThis.opendeckBuild = data.build;
  const glue = await import(data.glue);
  glue.initSync({ module: data.module, memory: data.memory, thread_stack_size: data.stack });
  glue.worker_entry(data.ptr);
};
