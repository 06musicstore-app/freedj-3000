// The browser's stem model (crates/web/src/stems.rs drives it): HTDemucs,
// Meta's 4-stem model, exported for ONNX Runtime Web on WebGPU in mixed
// precision and cut into 21 pieces of 10-30 ms of GPU work each, so the deck
// keeps drawing while a track splits. monteslu/htdemucs-web-onnx on Hugging
// Face (MIT, like Demucs; htdemucs by Alexandre Defossez et al., Meta AI).
//
// - download(): fetches the pieces once, checks each against its pinned
//   SHA-256, and keeps them in the browser's Cache Storage, so a later visit
//   has them at once (cached()).
// - run(mix, mag): one 7.8 s chunk: the waveform and its spectrogram in, the
//   frequency and time branches out (the deck does the STFTs, stems.rs).

const REV = "a4a57cc0cf707e5b9a3e6ad3c2c4b21fcbe608c1";
const BASE = `https://huggingface.co/monteslu/htdemucs-web-onnx/resolve/${REV}/`;
const ORT = "https://cdn.jsdelivr.net/npm/onnxruntime-web@1.31.1/dist/";
const CACHE = `opendeck-stems-${REV.slice(0, 12)}`;

// htdemucs_split_manifest.json at REV, with each piece's size and SHA-256.
const PIECES = [
 {
  "file": "htdemucs_p00.onnx",
  "bytes": 28110,
  "sha256": "dc981b294afd05180890334d7a1994bd01af049c828634f5e9589c996baf9342",
  "inputs": [
   "mag",
   "mix"
  ],
  "outputs": [
   "/Div_1_output_0",
   "/Unsqueeze_1_output_0",
   "/Unsqueeze_2_output_0",
   "/Unsqueeze_3_output_0",
   "/Unsqueeze_output_0",
   "/encoder.0/dconv/Add_output_0"
  ]
 },
 {
  "file": "htdemucs_p01.onnx",
  "bytes": 16551977,
  "sha256": "a3dbe16bfa14cc438bc9906e7949658794d4df8a23260815d4ebc7bbaa0e2cba",
  "inputs": [
   "/encoder.0/dconv/Add_output_0"
  ],
  "outputs": [
   "/Add_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p02.onnx",
  "bytes": 293808,
  "sha256": "2dd65ec05b6d1b3eba32394b7c39c3081d7086542373a5011e01a414b4f8504e",
  "inputs": [
   "/Add_2_output_0"
  ],
  "outputs": [
   "/encoder.1/Mul_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p03.onnx",
  "bytes": 6207085,
  "sha256": "e306ad650ef8f41c34f5c68b0f25fbc2d9944ebecc810dddfd00e96f9370bf82",
  "inputs": [
   "/encoder.1/Mul_2_output_0"
  ],
  "outputs": [
   "/crosstransformer/Reshape_5_output_0",
   "/encoder.2/Mul_2_output_0",
   "/encoder.3/Mul_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p04.onnx",
  "bytes": 21052,
  "sha256": "b67b06ddbacdce6d25f3c2390018b1c3cac81124e85e99abeaab223b7a5ea4bd",
  "inputs": [
   "/Div_1_output_0"
  ],
  "outputs": [
   "/tencoder.0/dconv/Add_output_0"
  ]
 },
 {
  "file": "htdemucs_p05.onnx",
  "bytes": 36401,
  "sha256": "72800f59b4897a8d4768ae89a60712c24c3b35528348b6d3298a53cceed1df2a",
  "inputs": [
   "/tencoder.0/dconv/Add_output_0"
  ],
  "outputs": [
   "/tencoder.0/Mul_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p06.onnx",
  "bytes": 293435,
  "sha256": "3a13a16ba15a5a6b1afb99597ab4dc72333d002d634964017244b46fec14be7d",
  "inputs": [
   "/tencoder.0/Mul_2_output_0"
  ],
  "outputs": [
   "/tencoder.1/Mul_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p07.onnx",
  "bytes": 6205601,
  "sha256": "745602c473ea3887e483fd2ced4ed191356294c9591d0cf595c9cf048c81ebf1",
  "inputs": [
   "/tencoder.1/Mul_2_output_0"
  ],
  "outputs": [
   "/crosstransformer/Transpose_6_output_0",
   "/tencoder.2/Mul_2_output_0",
   "/tencoder.3/Mul_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p08.onnx",
  "bytes": 16789948,
  "sha256": "9885a20cd42090b0033c2dc9be4f236b15e930896d0040caf684f0600402e0a0",
  "inputs": [
   "/crosstransformer/Reshape_5_output_0",
   "/crosstransformer/Transpose_6_output_0"
  ],
  "outputs": [
   "/crosstransformer/layers.0/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.0/norm_out/Transpose_1_output_0",
   "Transpose_token_200_out0",
   "Transpose_token_206_out0"
  ]
 },
 {
  "file": "htdemucs_p09.onnx",
  "bytes": 12663168,
  "sha256": "c477f4ce84e2a936effab2a2c6260dba42a4062e02fddeb5f18afe1d2c757615",
  "inputs": [
   "/crosstransformer/layers.0/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.0/norm_out/Transpose_1_output_0",
   "Transpose_token_200_out0",
   "Transpose_token_206_out0"
  ],
  "outputs": [
   "/crosstransformer/layers.1/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.1/norm_out/Transpose_1_output_0",
   "Transpose_token_203_out0",
   "Transpose_token_209_out0"
  ]
 },
 {
  "file": "htdemucs_p10.onnx",
  "bytes": 12656234,
  "sha256": "56cc39a9bb812a5cd4daefe0a0d903dc7b752866d88694b4e7063dcf764a6060",
  "inputs": [
   "/crosstransformer/layers.1/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.1/norm_out/Transpose_1_output_0",
   "Transpose_token_203_out0",
   "Transpose_token_209_out0"
  ],
  "outputs": [
   "/crosstransformer/layers.2/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.2/norm_out/Transpose_1_output_0",
   "Transpose_token_212_out0",
   "Transpose_token_218_out0"
  ]
 },
 {
  "file": "htdemucs_p11.onnx",
  "bytes": 12663251,
  "sha256": "6bbb50b8afe31ea1dce6c9c2a5025d5dd35a05331841eeeade983ac443b21e09",
  "inputs": [
   "/crosstransformer/layers.2/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.2/norm_out/Transpose_1_output_0",
   "Transpose_token_212_out0",
   "Transpose_token_218_out0"
  ],
  "outputs": [
   "/crosstransformer/layers.3/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.3/norm_out/Transpose_1_output_0",
   "Transpose_token_215_out0",
   "Transpose_token_221_out0"
  ]
 },
 {
  "file": "htdemucs_p12.onnx",
  "bytes": 12655956,
  "sha256": "857583f4618a255f675cb146aef3276cf3aca682a0df34c05c2913ef6197ed50",
  "inputs": [
   "/crosstransformer/layers.3/norm_out/Transpose_1_output_0",
   "/crosstransformer/layers_t.3/norm_out/Transpose_1_output_0",
   "Transpose_token_215_out0",
   "Transpose_token_221_out0"
  ],
  "outputs": [
   "/Reshape_2_output_0",
   "/crosstransformer/layers_t.4/norm_out/Add_output_0"
  ]
 },
 {
  "file": "htdemucs_p13.onnx",
  "bytes": 22007636,
  "sha256": "a72774f04ee131596066c9768f430f8671e85635a44b56972310e368a3a5f71b",
  "inputs": [
   "/Reshape_2_output_0",
   "/crosstransformer/layers_t.4/norm_out/Add_output_0",
   "/encoder.3/Mul_2_output_0",
   "/tencoder.3/Mul_2_output_0"
  ],
  "outputs": [
   "/decoder.0/Mul_2_output_0",
   "/tdecoder.0/Mul_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p14.onnx",
  "bytes": 5149584,
  "sha256": "90542229d4662c01e428282838d1b39b840dfce7f2081a4ac5157e7b6fd3b6e3",
  "inputs": [
   "/decoder.0/Mul_2_output_0",
   "/encoder.2/Mul_2_output_0",
   "/tdecoder.0/Mul_2_output_0",
   "/tencoder.2/Mul_2_output_0"
  ],
  "outputs": [
   "/decoder.1/Mul_2_output_0",
   "/tdecoder.1/Mul_2_output_0"
  ]
 },
 {
  "file": "htdemucs_p15.onnx",
  "bytes": 884773,
  "sha256": "e46d3a24d84627ed85b13328a07e2717a9ddfdfb7fe8e318739d08db022b97c3",
  "inputs": [
   "/Add_2_output_0",
   "/decoder.1/Mul_2_output_0",
   "/encoder.1/Mul_2_output_0"
  ],
  "outputs": [
   "/decoder.3/Add_output_0"
  ]
 },
 {
  "file": "htdemucs_p16.onnx",
  "bytes": 441716,
  "sha256": "1f4acdec85a277613cc7929d4f51601ce0a58bee5f77034f437192b7a8db0d66",
  "inputs": [
   "/tdecoder.1/Mul_2_output_0",
   "/tencoder.0/Mul_2_output_0",
   "/tencoder.1/Mul_2_output_0"
  ],
  "outputs": [
   "/tdecoder.3/Add_output_0"
  ]
 },
 {
  "file": "htdemucs_p17.onnx",
  "bytes": 184145,
  "sha256": "396a306a69ab388eb4b6773106c10862bb3249808109144c2d8e9b49c1d28988",
  "inputs": [
   "/decoder.3/Add_output_0"
  ],
  "outputs": [
   "/decoder.3/dconv/Add_output_0"
  ]
 },
 {
  "file": "htdemucs_p18.onnx",
  "bytes": 43437,
  "sha256": "488d9cb2672cb1211a719a9170c76eef1cf1d278d832f8a756ce4cfa85836346",
  "inputs": [
   "/Unsqueeze_1_output_0",
   "/Unsqueeze_output_0",
   "/decoder.3/dconv/Add_output_0"
  ],
  "outputs": [
   "x"
  ]
 },
 {
  "file": "htdemucs_p19.onnx",
  "bytes": 73203,
  "sha256": "331d197571f917b752416592b3cc776ede027a87258adf461d65bfd5753db327",
  "inputs": [
   "/tdecoder.3/Add_output_0"
  ],
  "outputs": [
   "/tdecoder.3/dconv/Add_output_0"
  ]
 },
 {
  "file": "htdemucs_p20.onnx",
  "bytes": 30725,
  "sha256": "b7acdfcda80ca8d1f23768af12ec8b93d5b46d5f3918629859380ee5d864777e",
  "inputs": [
   "/Unsqueeze_2_output_0",
   "/Unsqueeze_3_output_0",
   "/tdecoder.3/dconv/Add_output_0"
  ],
  "outputs": [
   "xt"
  ]
 }
];
const OUTPUTS = { freq: "x", time: "xt" };
export const TOTAL_BYTES = 125881245;

// Piece 0's input normalisation overflows in fp16 on the WebGPU provider;
// these nodes run on the CPU (the model card's list; ONNX Runtime Web 1.31
// honours it, 1.23 did not).
const CPU_NODES = ["/ReduceMean", "/Sub", "/Pow", "/ReduceMean_1", "/Clip", "/Sqrt", "/Add", "/Div",
                   "/ReduceMean_2", "/Sub_1", "/Pow_1", "/ReduceMean_3", "/Clip_1", "/Sqrt_1", "/Add_1", "/Div_1"];
const SEG = 343980, BINS = 2048, FRAMES = 336;

const hex = (buf) => [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");

async function stored(cache, p) {
  const r = await cache.match(BASE + p.file);
  return r && Number(r.headers.get("content-length")) === p.bytes ? r : null;
}

/// Every piece already in Cache Storage.
export async function cached() {
  try {
    const cache = await caches.open(CACHE);
    for (const p of PIECES) if (!(await stored(cache, p))) return false;
    return true;
  } catch { return false; }
}

/// Fetch what is missing; progress(got, total) as it comes. Throws on a
/// network failure or a piece that is not the pinned one.
export async function download(progress) {
  const cache = await caches.open(CACHE);
  let got = 0;
  for (const p of PIECES) {
    if (await stored(cache, p)) { got += p.bytes; progress(got, TOTAL_BYTES); continue; }
    const res = await fetch(BASE + p.file);
    if (!res.ok) throw new Error(`${p.file}: HTTP ${res.status}`);
    const reader = res.body.getReader();
    const parts = [];
    let n = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      parts.push(value); n += value.byteLength;
      progress(got + n, TOTAL_BYTES);
    }
    const bytes = new Uint8Array(n);
    let at = 0;
    for (const v of parts) { bytes.set(v, at); at += v.byteLength; }
    if (n !== p.bytes) throw new Error(`${p.file}: ${n} bytes, expected ${p.bytes}`);
    const sum = hex(await crypto.subtle.digest("SHA-256", bytes));
    if (sum !== p.sha256) throw new Error(`${p.file}: SHA-256 ${sum}, expected ${p.sha256}`);
    await cache.put(BASE + p.file, new Response(bytes, { headers: { "content-type": "application/octet-stream", "content-length": String(n) } }));
    got += n;
  }
  progress(TOTAL_BYTES, TOTAL_BYTES);
}

let ort = null, sessions = null;

async function load() {
  if (sessions) return;
  ort = await import(ORT + "ort.webgpu.min.mjs");
  ort.env.wasm.wasmPaths = ORT;
  ort.env.wasm.numThreads = 1;      // ONNX Runtime's own threads would be workers from another origin
  ort.env.logLevel = "warning";
  const cache = await caches.open(CACHE);
  const made = [];
  for (let i = 0; i < PIECES.length; i++) {
    const r = await stored(cache, PIECES[i]);
    if (!r) throw new Error(`${PIECES[i].file} is not downloaded`);
    const bytes = new Uint8Array(await r.arrayBuffer());
    const ep = i === 0 ? [{ name: "webgpu", forceCpuNodeNames: CPU_NODES }] : ["webgpu"];
    made.push(await ort.InferenceSession.create(bytes, { executionProviders: ep, graphOptimizationLevel: "all", preferredOutputLocation: "gpu-buffer" }));
  }
  sessions = made;
}

const pause = (ms) => new Promise((r) => setTimeout(r, ms));

/// One chunk: mix [1, 2, SEG] and mag [1, 4, BINS, FRAMES] in; the
/// frequency branch x [1, 4, 4, BINS, FRAMES] and time branch xt
/// [1, 4, 2, SEG] out. After each piece it lets the GPU finish and the page
/// draw a frame, so the split never holds the deck's frames up.
export async function run(mix, mag) {
  await load();
  const map = { mix: new ort.Tensor("float32", mix, [1, 2, SEG]), mag: new ort.Tensor("float32", mag, [1, 4, BINS, FRAMES]) };
  const owned = [];
  try {
    for (let i = 0; i < sessions.length; i++) {
      const feeds = {};
      for (const name of PIECES[i].inputs) feeds[name] = map[name];
      const res = await sessions[i].run(feeds);
      for (const [k, v] of Object.entries(res)) { map[k] = v; owned.push(v); }
      await ort.env.webgpu?.device?.queue.onSubmittedWorkDone();
      await pause(1);
    }
    return { x: await map[OUTPUTS.freq].getData(), xt: await map[OUTPUTS.time].getData() };
  } finally {
    for (const v of owned) v.dispose?.();
  }
}
