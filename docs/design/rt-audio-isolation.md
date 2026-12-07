# Design: real-time audio isolation

WORKSTREAMS A3. How to make freedj's audio glitch-free under load — the thing
that will bite on a Pi 5 running a compositor, a busy render thread, network
Link, and (eventually) two decks, all competing for four cores.

Status, 2026-12-07 — the first four layers are **built**; this document used
to say "nothing here is implemented yet", which was true when it was written
and badly misleading afterwards. What is where:

| Layer | State | Where |
|---|---|---|
| 1. xrun counter | **built** | `AudioStats { underrun_samples, underrun_events, dropped_frames }` in `crates/app/src/audio.rs`; logged at WARN on change in `lib.rs` ("AUDIO UNDERRUN: … ring starved"); asserted zero by the steady-play tests |
| 2. `mlockall` | **built** | `audio::try_mlock()`, called first in `desktop_main`; `OPENDECK_MLOCK=0` opts out; needs the memlock limit in `deploy/pi/rt-audio` |
| 3. `SCHED_FIFO` | **built** | `audio::try_realtime()` — `audio-proc` at 20, the cpal device thread at 30; `OPENDECK_RT=0` opts out |
| 3b. Ring sizing | **built, beyond the plan** | `back_pressure_slots()` / `fill_target()` per speed, and `OPENDECK_RING_MS` for a board whose scheduler wakes the producer late |
| B3. Device + period | **built** | `--audio-device` / `--audio-period` / `--list-audio-devices` (`audio_cpal.rs`) |
| 4. CPU affinity / `isolcpus` | **not built** | no `sched_setaffinity` anywhere; boot config + a few syscalls |
| 5. PREEMPT_RT | not built | note only |

So the remaining work is layer 4, and the measurement that justifies it: the
xrun counter under a real two-player load on the Pi 5. The allocation audit
below is also still open.

The rest of this document is the original plan, cheapest and most valuable
first; read it with the table above.

## The two audio threads, and what each needs

freedj's audio path is a lock-free producer/consumer across one `rtrb` ring
buffer (`crates/app/src/audio.rs`):

- **Consumer — the cpal callback** (`build_output_stream`, `audio.rs:197`).
  This is the *hard* real-time thread: it must hand the device a full buffer
  every period or the output glitches. It only pops from the ring
  (`consumer.pop().unwrap_or(0.0)`, `:209`) — no allocation, no locks, good.
  **But cpal owns this thread**, so we do not spawn it and cannot trivially set
  its priority from our code. On PipeWire (the Pi default) it is already given
  RT priority via rtkit; on raw ALSA it inherits our scheduling.

- **Producer — `audio-proc`** (`audio.rs:175`). Runs Rubber Band R3 and fills
  the ring. This is *soft* real-time: it has ~93 ms of ring buffer as slack, so
  it does not need per-period determinism — it needs to **never be starved long
  enough to drain the ring**. Today it paces with `thread::sleep` and runs at
  normal priority; a compositor or GC-like stall on its core empties the ring
  and the consumer plays silence.

The failure mode is: producer gets preempted → ring drains → consumer's
`unwrap_or(0.0)` fills silence → click. Right now that click is **invisible** —
nothing counts it.

## Layers of defense, cheapest and most valuable first

### 1. Make glitches visible — xrun counter (do this first) — BUILT

You cannot tune what you cannot see. The consumer already detects underrun
implicitly: every `consumer.pop()` that returns `Err` while playing is a
starved sample. Count them into an `AtomicU64`, expose it in the frame log and
(later) on screen. Also count the producer's "ring full, dropped frames"
warning that already exists.

This is a few lines, needs no privilege, and turns "it glitched sometimes" into
a number that goes up. Every layer below is judged by whether it drives that
number to zero. **This is the single highest-value step and should land before
any of the OS-level work.**

### 2. Lock memory resident — `mlockall` (cheap, portable) — BUILT

A page fault in the audio path (memory paged out, then faulted back in) is a
multi-millisecond stall — a guaranteed glitch. `mlockall(MCL_CURRENT|MCL_FUTURE)`
at startup pins the process resident so the kernel never pages it out. On the Pi
this also locks the ~127 MB decoded track resident, which is what we want.

Cost: needs `RLIMIT_MEMLOCK` headroom (unlimited for the audio user, or a
`memlock` entry in `limits.conf`). One `libc::mlockall` call behind a
`#[cfg(unix)]`. No downside on a dedicated deck.

### 3. Real-time priority on the producer — `SCHED_FIFO` — BUILT

Give `audio-proc` a real-time scheduling class so the compositor and render
thread cannot preempt it for long. Modest priority — **below** the audio
callback's (rtkit uses ~88; use ~10–20 for the producer) so the true hard-RT
consumer always wins. Set it from inside the spawned thread with
`pthread_setschedparam`, or via the `thread-priority` crate.

Caveat — **priorities need a bounded work item**: an RT-FIFO thread that never
yields starves everything at lower priority. `audio-proc` already yields (it
sleeps when the ring is full); keep that. And audit the RT section for
unbounded blocking (see the allocation note below) so a high-priority thread
never blocks on a page fault or a mutex.

Needs privilege: `RLIMIT_RTPRIO` (via `limits.conf` `@audio ... rtprio`), or
`setcap cap_sys_nice+ep` on the binary, or joining PipeWire's rtkit. For an
appliance, the systemd unit sets `LimitRTPRIO`.

### 4. Dedicate a core — CPU isolation (the appliance step) — NOT BUILT

On a shipping deck, give the audio path a core that nothing else runs on:

- Kernel cmdline `isolcpus=3 nohz_full=3 rcu_nocbs=3` (Pi: `cmdline.txt`) walls
  off core 3 from the general scheduler.
- Pin `audio-proc` (and, where reachable, the cpal callback) to that core with
  `pthread_setaffinity_np` / a `cpuset`.
- Everything else — render, egui, wgpu, Link, decode — runs on cores 0–2.

This is what turns "usually fine" into "deterministic". It maps cleanly onto
the Pi 5's four cores, and even more cleanly once there are two decks: core 3
for both DSP producers (or one core each if we drop the compositor), cores 0–2
for UI + network. It is boot-config + a few syscalls, no code architecture
change.

### 5. PREEMPT_RT kernel (note only)

For the hardest determinism, a `PREEMPT_RT` kernel bounds worst-case scheduler
latency to tens of microseconds. Overkill until the layers above are exhausted;
recorded so the option is known. Raspberry Pi OS can run an RT kernel.

## freedj-specific work the layers assume

- **Allocation audit of the RT path.** The hard-RT consumer already allocates
  nothing. The producer allocates in two spots that matter once it is
  RT-scheduled: the end-of-track `silence` vec (`audio.rs:257,336`) and any
  RubberBand internal allocation. Rubber Band R3 in real-time mode is designed
  not to allocate after `setMaxProcessSize`; confirm we configure it that way.
  Pre-allocate the silence buffer once. `ts_out` is already reused via
  `clear()`. The goal: no allocation, no lock, no syscall in the producer's
  steady state, so RT priority is safe.
- **cpal owns the callback thread.** We influence its priority only indirectly.
  On PipeWire this is handled (rtkit). If we ever move to a raw-ALSA or JACK
  backend for lower latency, we own the callback and must set its priority and
  affinity ourselves — a reason the backend choice (below) matters.
- **Backend / device selection (WORKSTREAMS B3) — BUILT.** The default
  device grabbed whatever ALSA handed back — on the Pi that was a device which
  did **not** route through PipeWire and produced no sound. Now
  `--audio-device <name>` picks an output by a substring of its name (exact
  match first), `--audio-period <frames>` asks for a fixed period clamped to
  what the device reports, and `--list-audio-devices` prints the choices with
  their period ranges. Every path that opens a device — first open, the
  supervisor's rebuild, the wait-for-a-device loop — asks for the same one, so
  a named USB interface is still what is waited for when it is unplugged at
  boot. Still open: whether a real deck wants PipeWire, JACK or ALSA direct;
  the target is a USB interface at a low fixed period, not HDMI.

## Recommended increments

1. ~~**xrun counter** — visible glitches. No privilege.~~ **done**
2. ~~**`mlockall`** — no paging. Trivial, safe.~~ **done**
3. ~~**Device selection (B3)** — open the right output with a known period.~~
   **done**
4. **`SCHED_FIFO` on `audio-proc`** — **done**; the allocation audit is
   **still open** (the end-of-track `silence` vec, and confirming Rubber Band
   is configured not to allocate after `setMaxProcessSize`). Do that audit
   before trusting RT priority under a two-player load.
5. **`isolcpus` + affinity** — the appliance step, deterministic. Boot config
   plus `sched_setaffinity`. **Next**, and the one the Pi 5 two-deck case
   needs: core 3 for both DSP producers, 0–2 for render, Link and decode.
6. PREEMPT_RT only if 1–5 leave residual xruns.

Steps 1–2 are worth doing regardless of platform. Steps 3–5 are where the Pi
(and the eventual RP2350 appliance) earns glitch-free audio under a full UI +
two-deck load.

## How to know it worked

The xrun counter from step 1 is the measure. Baseline it on the Pi under a
realistic load — playing, pitch-bending (which loads Rubber Band), the
compositor doing 4K, Link active — and drive it to zero as the layers go in.
Pair it with the frame instrument (PERFORMANCE.md): audio isolation should not
cost frame smoothness, and a rising xrun count under load is the signal that
the next layer is needed.
