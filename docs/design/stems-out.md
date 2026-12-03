# Sending stems out: multichannel VST and AES67

**Status:** a decision document, 2026-12-03. Nothing built, but the central
question is now **measured** rather than estimated — see §2. The two outputs
are each a small change; the engine change underneath them is the work.

## The short version

- **Yes, one stretcher does it.** Not "one instance per stem" — one
  instance, N channels wide. WSOLA at 8 channels costs **1.22× stereo**
  (measured), because its correlation search runs once on a mono downmix
  whatever the width and only the overlap-add scales. The stretcher cost
  objection mostly evaporates.
- **Two engines are exactly linear across their channels** (WSOLA −127 dB,
  Bungee −124 dB: float epsilon), so a stem derived by subtraction
  reconstructs perfectly. **R3 is not** (−25 dB — an audible ghost), so R3
  can send stems but can never derive one.
- **The engine is still the job.** Today the stems are summed to stereo
  *before* the stretcher, so nothing downstream can separate them.
- **Both outputs are nearly free.** `crates/aes67` is already
  channel-agnostic and [overlink.md](overlink.md) already specifies the
  stream (level C, port 5006). nih-plug already has aux output ports and
  `process()` already receives the `AuxiliaryBuffers` we ignore.
- **Decided (§11):** R3 at full quality for ordinary stereo playback,
  **Bungee when stems-out is on** — 6 channels (mix + 2 stems, third
  derived), opt-in. The engine follows the mode rather than being a global
  preference, which is how the code is already shaped.

## 1. Why the stretcher is the whole question

`crates/app/src/audio.rs:2070-2075`:

```rust
// Stems: the same ranges through the stem mix, before the stretcher
// (one stretcher whatever the stems do).  Untouched when no bank is
// loaded for this track or every stem is at full.
if mixer.mix(samples, bank.as_deref(), self.stems.gains(), &ranges, &mut self.mix_buf) { ... }
```

The comment is the design: one stretcher, stems collapsed into its stereo
input, gains applied on the way in by `Mixer::mix`
(`crates/app/src/stems.rs:293`). By the time audio reaches any output it is
two channels of finished mix.

So "send stems out" is not an output feature. It means **the stems stay
separate through the stretch** — and the stretch is the most expensive thing
the deck does, which is why this looked like a platform decision.

### One instance per stem is the wrong answer

The obvious move fails audibly rather than slowly. Every time-domain
stretcher picks its splice points by correlation. Four independent instances
on four different signals pick four different offsets, so the stems drift
against each other *within a block*: a kick that was sitting on a bass note
arrives a few milliseconds off it. Summed back at the mixer, that is not the
track any more.

### One instance, N channels, is the right answer

`Stretcher::new(engine, sample_rate, channels)` is already parameterised
(`crates/timestretch/src/lib.rs:103`), as are all three engines. And WSOLA
is structurally built for this — `best_offset()`
(`crates/timestretch/src/wsola.rs:95`) correlates a **mono downmix**:

```rust
self.mono_in.extend((0..seek + ovl).map(|f| {
    let s = &self.input[f * ch..(f + 1) * ch];
    s.iter().sum::<f32>()
}));
```

One offset is chosen per chunk and applied to every channel, so the channels
are spliced at identical instants by construction. There is no phase
question to answer, and — the useful part — **the search does not get more
expensive when you add channels.**

## 2. Measured: how the engines scale with width

`make perf` now prints this (`perf_channels::perf_channel_scaling` in
`crates/timestretch/src/lib.rs`), 4 s of decorrelated broadband audio at
0.95×, on this desktop:

| Engine | 2ch RTF | 6ch | 8ch |
|---|---|---|---|
| **WSOLA** | 0.0009 | **1.17× stereo** | **1.22× stereo** |
| **Bungee** | 0.0056 | 1.63× | 1.94× |
| **R3 (Rubber Band)** | 0.0498 | 2.89× | **3.89×** |

WSOLA is nearly flat, as the code predicts: per chunk the correlation search
is ~170 scores over the overlap window on the mono signal, which dwarfs the
per-channel crossfade and copy. Bungee is sub-linear. R3 is linear, because
an FFT engine must transform every channel and there is nothing to share.

**The practical reading:** at 8 channels R3 costs ~3.9× stereo, which is
what made this look impossible on a small board. WSOLA costs 1.22×, which
makes stems-out roughly as cheap as playing a track.

The engine ratios here (R3 ≈ 55× WSOLA, ≈ 8.9× Bungee) line up with the
earlier stereo measurements, so the scaling factors should travel to other
boards even though the absolute RTFs won't. **The per-board absolutes still
need measuring on the board** before anything goes in a changelog — this is
an x86 desktop, and the Pi numbers are the ones that decide the product.

## 3. Linearity, and why it decides the engine

The "send the mix plus N−1 stems, derive the last by subtraction" plan (§4)
only works if the stretcher is a **linear operator** across its channels:
`stretch(a + b) == stretch(a) + stretch(b)` when a and b ride in one
instance and share one splice schedule.

For WSOLA it must hold: one offset for the whole frame, then a per-channel
crossfade `a + (b − a)·t` and a copy, both affine in the sample value. Now
pinned down by `linearity::wsola_sums_across_channels`, which feeds 6
channels of mix / A / B with mix ≡ A + B and checks the output still sums:

| Engine | Worst residual at 6ch | |
|---|---|---|
| **WSOLA** | 1.19e-7 | **−127 dB** — float epsilon; exactly linear |
| **Bungee** | 1.79e-7 | **−124 dB** — also exactly linear |
| **R3** | 1.48e-2 | **−25 dB** — not linear |

Bungee being exactly linear is the pleasant surprise, and it widens the
choice: Bungee at 8ch is 1.94× stereo and can derive.

**R3's −25 dB is the decision.** A stem derived from an R3 mix carries a
ghost of the other stems 25 dB down — clearly audible on a mixer channel.
So: R3 can send stems explicitly (all N, nothing derived) at 3.9× the
stereo cost, and can never use the cheaper derived shape. That is not a
regression to fix; it is what a phase-vocoder does, and the test only
asserts WSOLA so it records the others rather than policing them.

The test exists mainly as a tripwire: if some later change introduced a
per-channel decision — a per-channel search, a limiter, a normaliser —
derived stems would quietly stop reconstructing, and the symptom would be a
ghost in someone's mixer channel, not a failure anywhere else in the suite.

## 4. Six channels, not eight

The stems sum to the mix, so send **the full mix plus N−1 stems** and let
the receiver derive the last by subtraction. stemd already does this and
advertises it: `"derived_stem": "drums"` (`crates/stemd/src/lib.rs:296`) —
drums is reconstructed as mix − harmonics − vocals.

| Shape | Channels stretched | Receiver gets |
|---|---|---|
| 4 stems | 8 | 4 stems; sums them for a mix |
| mix + 3 stems | 8 | 4 stems (one derived) and a mix it didn't have to sum |
| **mix + 2 stems (3-role)** | **6** | **3 stems (one derived) and a mix** |

For the 3-role decomposition the deck actually has from an OverCue bank,
**6 channels is the whole feature**: mix L R, harmonics L R, vocals L R,
with drums = mix − the other two, exact to float epsilon per §3. It costs
nothing but an SDP tag naming the derived stem.

With WSOLA the saving is now small in absolute terms (1.17× vs 1.22×), so
the better argument for this shape is not cost — it is that the receiver
gets the post-gain `main` *and* the pre-gain stems in one stream, which
dissolves §6.

Overlink's level C as written is 4 stems / 8 channels. It should gain a
sentence allowing mix + N−1 with the derived stem named, which makes the
3-role and 4-stem cases one stream shape at two widths.

## 5. Three stems or four?

The deck's three sources of stems don't agree:

| Source | Stems | Where |
|---|---|---|
| OverCue bank off a rekordbox USB | **3**: drums, vocal, harmonics | `crates/stems/src/lib.rs:48` |
| stemd server | **3**: drums, vocals, harmonics (drums derived) | `crates/stemd/src/lib.rs:296` |
| On-device HTDemucs | **4**: drums, bass, other, vocals | `crates/demucs/src/lib.rs:36` |
| Overlink level C as specified | **4**: drums, bass, other, vocals | `overlink.md:77` |

And the engine's own plumbing is three: `StemControl.gains: [AtomicU32; 3]`
and `Mixer.g: [f32; 3]` (`stems.rs:249`, `:274`). **The live deck is 3-stem
today whatever demucs can produce.** Four means widening those and adding a
fourth fader to the STEMS UI.

**Recommendation: ship 3 (6 channels), and let the SDP's `order=` tag carry
the truth.** Overlink already has `a=x-overlink:1 role=stems
order=drums,bass,other,vocals`. Make width and order both come from that
tag and a 4-stem sender is the same code with a longer list — no second
format, and no silent channel pair padding a stream out to 8.

## 6. Pre-gain or post-gain?

- **Pre-gain** (what `overlink.md:85` specifies — "`stems` adds up to `main`
  before gain"): the mixer gets raw separation and owns the blend. Useful.
  But the deck's STEMS screen then shows faders that don't affect what is
  being sent, which is a lie on the hardware.
- **Post-gain:** the mixer gets what you hear, split up. The UI stays
  honest. But the receiver can't bring back a stem you faded out, which is
  most of the point.

**This mostly answers itself in the §4 shape:** `main` is post-gain and
post-OUTPUT GAIN as it always was, the stems are pre-gain, both in one
stream, and the receiver picks. Worth saying in the spec *why*, so nobody
"fixes" it later. The remaining nicety is that the STEMS screen should
indicate the faders are bypassed while stems-out is live.

## 7. AES67: nearly free

`crates/aes67` doesn't hardcode stereo anywhere load-bearing:

- `rtp::packet()` takes interleaved `&[f32]` of any width (`rtp.rs:10`)
- `sdp.rs:54` writes `a=rtpmap:96 L24/48000/<channels>` from `SdpConfig.channels`
- `audio_aes67.rs` already sizes its buffer `fpp * ch` from `StreamConfig.channels`
- `AudioOut::format()` already reports `channels` through to the engine

The literal `2`s are defaults (`stream.rs:148`, and the env parsing). A
second stream on port 5006 is a new `Stream` plus a wider `RenderSource`,
not protocol work.

| Channels | Payload @1 ms | On the wire | Rate |
|---|---|---|---|
| 2 | 288 B | ~346 B | 2.8 Mbit/s |
| 6 | 864 B | ~922 B | 7.4 Mbit/s |
| 8 | 1152 B | ~1210 B | 9.7 Mbit/s |
| 16 | 2304 B | — | **over MTU; needs the 0.25 ms ptime** |

**8 channels is the ceiling at 1 ms ptime**, which is also where AES67's own
receiver requirements land (1, 2 and 8 per stream) and what Dante in AES67
mode accepts — its AES67 receivers are typically restricted to 8ch/48k
multicast. Six sits comfortably inside all of that. A deck sending main +
6ch stems is ~10 Mbit/s; four such decks ~40 Mbit/s, so gigabit, as
`overlink.md:195-199` already says.

## 8. VST3 and CLAP: standard work

`crates/plugin/src/lib.rs:321` is a single layout, 2 in / 2 out, and
`process()` takes `_aux: &mut AuxiliaryBuffers` and ignores it (`:340`).
nih-plug has what's needed: `AudioIOLayout::aux_output_ports: &'static
[NonZeroU32]` plus `PortNames` (`audio_setup.rs:28`), which become VST3 aux
output buses and CLAP aux ports.

`AUDIO_IO_LAYOUTS` is an array because the host picks from it, so offer two:

1. **Named aux stereo pairs** (`aux_output_ports: &[new_nonzero_u32(2); 3]`,
   named drums / vocals / harmonics) — what Bitwig and Reaper's pin
   connector want.
2. **One wide main bus** (6 or 8 channels) — what Reaper is happiest with.

Reaper and Bitwig both handle this well; Live's multi-output plugin handling
is the weakest of the three and is where the bug reports will come from.

This compounds with multi-instance ([[plugin-multi-deck]]): a host with four
instances and stems-out on each is 24–32 channels of stretching in one
process. At WSOLA's 1.22× that is fine; at R3's 3.89× it is not. Another
reason the engine choice and the opt-in matter.

## 9. Is this a mixer feature?

No, and worth saying given the deck-only rule. Stems on separate channels is
output routing: it adds no EQ, filter, gain or crossfade to freedj, it means
something downstream is the mixer. The pre-gain decision in §6 is the only
place this gets near the line, and its answer — the deck's faders stop
affecting the stems stream — moves *away* from the deck being a mixer.

## 10. Order of work

1. **The engine: N channels through one stretcher.** The real work. Carry
   the stem bank to the stretcher without `Mixer::mix` collapsing it, sum to
   stereo after for the deck's own output and `main`, opt-in on a channel
   count. Plus either an N-channel `Mixer::at` (`stems.rs:333`, the
   sample-at-a-time path the jog and scrub use) or an explicit "stems-out is
   bypassed while scrubbing" — a mixer receiving a per-stem scratch is not a
   feature anyone asked for.
2. **AES67 level C.** A second `Stream` on 5006 from the wide render source;
   `order=` and the derived stem in the SDP tag. Small, once (1) exists.
3. **Spec update.** `overlink.md` §5: allow mix + N−1 with a named derived
   stem, allow 6 channels, record why pre-gain.
4. **Plugin layouts.** Two entries in `AUDIO_IO_LAYOUTS`, write the aux
   buffers in `process()`, named ports.
5. **Measure on the boards.** The scaling factors in §2 are from a desktop;
   the Pi 4 and Pi 5 absolutes decide what ships where. `make perf` prints
   it on whatever it runs on.
6. **Four stems**, if ever: widen `StemControl`/`Mixer` from 3 to 4 and add
   the fader. Independent of all the above, and only worth it once on-device
   HTDemucs splitting is something people run.

### Also on that path

- **`ResampleStage`** (`timestretch/src/lib.rs:164-178`) is still a stub —
  `process` copies its input and the rubato call is a TODO. Whatever fills
  it in has to be N-channel, or this gets blocked again later.
- **DVS** feeds `feed_input` with the input pair; untouched by this.

## 11. Decided: the engine follows the mode

**Dan, 2026-12-03: R3 at full quality for ordinary stereo playback; Bungee
when stems-out is on.** So the engine is not a global preference any more,
it is a function of the mode — which is exactly how the code is already
shaped, since `Stretcher::new(engine, sample_rate, channels)` picks the
engine at the moment the channel count is known.

Why it holds together:

- **Nothing is given up on the stereo path.** R3 stays, and it is already
  at maximum quality: `REALTIME_R3_OPTIONS`
  (`crates/timestretch/src/rubberband_sys.rs:27`) is `ENGINE_FINER |
  PITCH_HIGH_CONSISTENCY | CHANNELS_TOGETHER | TRANSIENTS_CRISP |
  PHASE_LAMINAR | THREADING_NEVER`. There is no higher setting to reach for.
- **Bungee is the right second engine, not a compromise.** It derives
  exactly (−124 dB, §3) and costs 1.94× stereo at 8ch (§2), and it is the
  better-sounding of the two cheap engines.
- **It dissolves the pending blind A/B.** Choosing a single global engine
  was a prerequisite for nothing after all: both can ship, each where it
  fits.

Three things that follow:

1. **`OPENDECK_STRETCH` needs a precedence rule.** With stems-out on and
   `OPENDECK_STRETCH=rubberband`, stems-out should win and say so in the
   log — the alternative is 3.9× the cost *and* no derived stem, which is
   nobody's intent.
2. **Turning stems-out on changes the sound of `main` too**, because the
   engine changed under it. That is more defensible than it first looks:
   when you are sending stems, the mixer is making the sound, and `main`
   may not even be in use. Worth a log line rather than a warning.
3. **Bungee at 6ch rules out one-core boards for stems-out.** Bungee stereo
   already "takes most of the CPU" on a Zero W by
   `wsola.rs`'s own account, so 1.63× that is not available there. WSOLA
   stays the escape hatch — it also derives exactly, so the only thing lost
   is stretch quality. Not worth building until somebody asks.

## Open questions for Dan

1. **Which output first?** AES67 has a spec written and a real receiver
   (Overdeck). The plugin you can test in Reaper in an afternoon with no
   network. The engine work is identical for both.
2. **3 or 4 stems** (§5) — I'd ship 3 at 6 channels and let `order=` carry
   the width.
3. **Unrelated but found on the way:** `OPTION_FORMANT_PRESERVED` is the one
   R3 quality flag we don't set. It does nothing for time-stretching, but it
   is exactly the flag for pitch-shifted vocals — so it may be worth a
   listen on KEY SHIFT, which moves up to an octave. Independent of
   everything above.
