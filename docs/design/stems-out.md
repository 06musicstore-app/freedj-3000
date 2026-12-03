# Sending stems out: multichannel VST and AES67

**Status:** a decision document, 2026-12-03. Nothing built. The two outputs
are each a small change; the engine change underneath them is not, and the
cost lands entirely on the timestretcher.

## The short version

- **Both outputs are easy.** The AES67 crate is already channel-agnostic and
  [overlink.md](overlink.md) already specifies the stream (level C, 8
  channels, port 5006). nih-plug already has aux output ports and
  `process()` already receives the `AuxiliaryBuffers` we ignore.
- **The engine is the whole job.** Today the stems are summed to stereo
  *before* the stretcher, so nothing downstream can separate them again.
- **The cost is the stretcher, and it is the only reason this is a
  decision rather than a task.** One stretcher must run on 6 or 8 channels
  instead of 2. On a desktop that's free. On a Pi 4 with R3 it is not
  possible at all, and that sets a platform tier whether we want one or not.
- **Recommendation:** do it, stretch 6 channels not 8 (send the full mix
  plus N−1 stems and let the receiver derive the last one, exactly as stemd
  already does), make it opt-in so nobody pays who doesn't use it, and
  measure before promising anything about the Pi.

## 1. Why the stretcher decides this

`crates/app/src/audio.rs:2070-2075`:

```rust
// Stems: the same ranges through the stem mix, before the stretcher
// (one stretcher whatever the stems do).  Untouched when no bank is
// loaded for this track or every stem is at full.
if mixer.mix(samples, bank.as_deref(), self.stems.gains(), &ranges, &mut self.mix_buf) { ... }
```

The comment is the design: one stretcher, and the stems are collapsed into
its stereo input. The stem gains are applied in `Mixer::mix`
(`crates/app/src/stems.rs:293`) on the way in. By the time audio reaches any
output it is two channels of finished mix.

So "send stems out" is not an output feature. It means **the stems stay
separate through the stretch**, and the stretch is the most expensive thing
the deck does.

### Do not use N stretchers

The obvious move — one stretcher per stem — is the wrong one, and it fails
audibly rather than slowly. Every time-domain stretcher picks a splice point
by correlation. Given four independent instances on four different signals,
each picks its own offsets, and the stems drift against each other within a
block. A kick that was on top of a bass note arrives a few milliseconds off
it. Summed back together at the mixer, that is not the track any more.

### Use one stretcher with N channels

This already works, and the groundwork is in place:

- `Stretcher::new(engine, sample_rate, channels)` is already parameterised
  (`crates/timestretch/src/lib.rs:103`), as are all three engines.
- **WSOLA is coherent by construction.** `best_offset()`
  (`crates/timestretch/src/wsola.rs:93-120`) correlates on a *mono downmix*
  and applies the single winning offset to every channel. Add channels and
  they are spliced at identical instants. There is no phase question.
- Rubber Band (R3) and Bungee are both channel-coherent within one instance
  — that is what passing them a channel count means.

The change is therefore: carry N channels from the stem bank through the
stretcher, and sum to stereo *after* it for the deck's own output and for
`main`.

### What else is on that path

- **`Mixer::at()`** (`stems.rs:333`) is the sample-at-a-time path used by
  scrub and the jog. It returns one `f32`. It needs an N-channel sibling, or
  stems-out simply doesn't apply while scrubbing (acceptable — a mixer
  receiving a scratch per stem is not a feature anyone asked for).
- **`ResampleStage`** (`timestretch/src/lib.rs:164-178`) is still a stub —
  `process` copies its input and the rubato call is a TODO. Master Tempo off
  currently does its rate change elsewhere. Whatever fills that in has to be
  N-channel too, so it is worth knowing about before it gets written as
  stereo.
- **DVS** feeds `feed_input` with the input pair; untouched by this.

## 2. The cost, and the platform tier it creates

The only real number we have is the one in memory: **R3 timestretch is about
72% of a core on a Pi 4** for stereo. Scaling from that:

| Engine | How it scales with channels | 8ch on a Pi 4, est. |
|---|---|---|
| **R3 (Rubber Band)** | ~linear: an FFT per channel plus shared phase-lock work | ~290% of a core — **impossible** |
| **Bungee** | ~linear, ~1/6 of R3 | ~48% — tight but plausible |
| **WSOLA** | **sub-linear**: the correlation search runs once on the mono downmix whatever the channel count; only the overlap-add scales | well under Bungee — the only comfortable option |

WSOLA's sub-linearity is the interesting part and it is not a guess — it
falls out of `best_offset()` correlating a downmix. The expensive part of
WSOLA is amortised across however many channels you give it.

**These are estimates from one stereo measurement and should not go in a
changelog.** There is already a harness for the real numbers: the
`timestretch_realtime_factor` perf guard, `make perf`, `OPENDECK_RTF_CEIL`.
Measuring 2 / 6 / 8 channels across the three engines is an afternoon and it
should happen before anything is promised.

What it means either way: **stems-out is a desktop and Pi 5 feature, and on
smaller boards it is WSOLA-only or not at all.** That is a real product
line in the sand, and it is the main thing worth deciding consciously
rather than discovering later.

**It should be opt-in.** Nobody who isn't sending stems should pay for a
wider stretcher. The stretcher is constructed with a channel count already,
so this is naturally a decision made when the output is configured, not a
runtime switch.

## 3. Six channels, not eight

This is the one place where a little cleverness buys a quarter of the cost
back, and we already use the trick elsewhere.

The stems sum to the mix. So send **the full mix plus N−1 stems** and let
the receiver derive the last one by subtraction. stemd already does exactly
this and advertises it: `"derived_stem": "drums"`
(`crates/stemd/src/lib.rs:296`) — drums is reconstructed as
mix − harmonics − vocals.

| Shape | Channels stretched | Receiver gets |
|---|---|---|
| 4 stems | 8 | 4 stems; sums them for a mix |
| mix + 3 stems | 8 | 4 stems (one derived) and a mix it didn't have to sum |
| **mix + 2 stems (3-role)** | **6** | **3 stems (one derived) and a mix** |

For the 3-role decomposition the deck actually has from an OverCue bank,
**6 channels is the whole feature** — mix L R, harmonics L R, vocals L R,
and drums = mix − the other two. That is 25% less stretching than 8 and it
costs nothing but an SDP tag saying which stem is derived.

Overlink's level C as written is 4 stems / 8 channels. It should gain a
sentence allowing mix+N−1 with the derived stem named, which also makes the
3-role and 4-stem cases the same stream shape at different widths.

## 4. Three stems or four?

The deck has three sources of stems and they do not agree:

| Source | Stems | Where |
|---|---|---|
| OverCue bank off a rekordbox USB | **3**: drums, vocal, harmonics | `crates/stems/src/lib.rs:48` |
| stemd server | **3**: drums, vocals, harmonics (drums derived) | `crates/stemd/src/lib.rs:296` |
| On-device HTDemucs | **4**: drums, bass, other, vocals | `crates/demucs/src/lib.rs:36` |
| Overlink level C as specified | **4**: drums, bass, other, vocals | `overlink.md:77` |

And the engine's own plumbing is three: `StemControl` has `gains: [AtomicU32; 3]`
and `Mixer` has `g: [f32; 3]` (`stems.rs:249`, `:274`), so **the live deck is
3-stem today regardless of what demucs can produce.** Four would mean
widening the control struct and adding a fourth fader to the STEMS UI.

**Recommendation: ship 3 (6 channels), and let the SDP's `order=` tag carry
the truth.** Overlink already has `a=x-overlink:1 role=stems
order=drums,bass,other,vocals`. Make the width and the order both come from
that tag, and a 4-stem sender is then the same code with a different list —
no second format, no silent channel pair padding a stream out to 8.

## 5. Pre-gain or post-gain?

This is the one decision that is about taste rather than cost, and it has no
clean answer.

- **Pre-gain** (what `overlink.md:85` currently specifies — "`stems` adds up
  to `main` before gain"): the mixer gets raw separation and owns the
  blend. This is the useful thing for a mixer. But the deck's STEMS screen
  then shows faders that do nothing to what's being sent, which is a lie on
  the hardware.
- **Post-gain:** the mixer gets what you actually hear, split up. The STEMS
  UI stays honest. But the receiver can no longer bring back a stem you
  faded out, which is most of the reason to send stems at all.

**Recommendation: pre-gain, and make the deck say so.** When stems-out is
live, the STEMS screen should indicate the faders are bypassed — a label, a
dimmed row, something. The spec should carry a sentence explaining *why*
pre-gain, so nobody "fixes" it later.

A third option exists — send both, pre-gain stems and the post-gain mix —
and that is in fact what §3's "mix + N−1 stems" shape gives you for free:
`main` is post-gain and post-OUTPUT GAIN as it always was, the stems are
pre-gain. The receiver picks. That is a good enough answer that it probably
settles the question.

## 6. AES67: nearly free

`crates/aes67` does not hardcode stereo anywhere load-bearing:

- `rtp::packet()` takes interleaved `&[f32]` of any width (`rtp.rs:10`)
- `sdp.rs:54` writes `a=rtpmap:96 L24/48000/<channels>` from
  `SdpConfig.channels`
- `audio_aes67.rs` already sizes its buffer `fpp * ch` from
  `StreamConfig.channels`
- `AudioOut::format()` already reports `channels` through to the engine

The literal `2`s are defaults (`stream.rs:148`, and the env parsing in
`audio_aes67.rs`). Adding a second stream on port 5006 with its own channel
count is a new `Stream` plus a second `RenderSource`, not protocol work.

**Bandwidth and MTU:**

| Channels | Payload @1 ms | On the wire | Rate |
|---|---|---|---|
| 2 | 288 B | ~346 B | 2.8 Mbit/s |
| 6 | 864 B | ~922 B | 7.4 Mbit/s |
| 8 | 1152 B | ~1210 B | 9.7 Mbit/s |
| 16 | 2304 B | — | **over MTU; needs 0.25 ms ptime** |

So **8 channels is the ceiling at 1 ms**, which is also where AES67's own
receiver requirements land (1, 2 and 8 channels per stream are the counts a
receiver must handle), and what Dante in AES67 mode actually accepts — its
AES67 receivers are typically restricted to 8ch/48k multicast. Six is
comfortably inside all of that.

A deck sending main + 6ch stems is ~10 Mbit/s. Four such decks is ~40
Mbit/s: gigabit, as `overlink.md:195-199` already says.

## 7. VST3 and CLAP: standard work

`crates/plugin/src/lib.rs:321` is a single layout:

```rust
const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
    main_input_channels: NonZeroU32::new(2),
    main_output_channels: NonZeroU32::new(2),
    ..AudioIOLayout::const_default()
}];
```

and `process()` takes `_aux: &mut AuxiliaryBuffers` and ignores it
(`lib.rs:340`). nih-plug has what's needed:
`AudioIOLayout::aux_output_ports: &'static [NonZeroU32]` plus `PortNames`
(`audio_setup.rs:28`), which become VST3 aux output buses and CLAP aux
ports.

`AUDIO_IO_LAYOUTS` is an array because the host picks from it, so offer two
shapes:

1. **Named aux stereo pairs** (`aux_output_ports: &[new_nonzero_u32(2); 3]`,
   named drums / vocals / harmonics) — what Bitwig and Reaper's pin
   connector want.
2. **One wide main bus** (6 or 8 channels) — what Reaper is happiest with;
   you just get that many track channels.

Host reality: Reaper and Bitwig both handle this well. Live's multi-output
plugin handling is the weakest of the three and is where the bug reports
will come from.

Note this plugs into the existing multi-instance story
([[plugin-multi-deck]]): each OpenDeck instance is one deck, so a host with
four instances and stems-out on each is sixteen to thirty-two channels of
stretching in one process. The opt-in matters more here than anywhere.

## 8. Is this a mixer feature?

No — and worth saying out loud given the deck-only rule. Sending stems on
separate channels is output routing. It does not add EQ, filter, gain or
crossfade to freedj; it means something downstream is the mixer, which is
the correct division. The pre-gain decision in §5 is the one place this
gets close to the line, and the answer there (the deck's faders stop
affecting the stems stream) moves *away* from the deck being a mixer, not
toward it.

## 9. Order of work

1. **Measure first.** 2 / 6 / 8 channels × R3 / Bungee / WSOLA through the
   existing `make perf` RTF harness, on desktop, Pi 5 and Pi 4. Half a day,
   and it decides §2 for us instead of us guessing. Everything below is
   worth doing only if the numbers say so.
2. **The engine: N channels through one stretcher.** The real work. The
   stem bank to the stretcher without `Mixer::mix` collapsing it, sum to
   stereo after, opt-in on a channel count. Plus an N-channel `Mixer::at`
   or an explicit "stems-out is bypassed while scrubbing".
3. **AES67 level C.** A second `Stream` on 5006 from the new wide render
   source, `order=` and the derived stem in the SDP tag. Small, once (2)
   exists.
4. **Spec update.** `overlink.md` §5: allow mix + N−1 with a named derived
   stem, allow 6 channels, and write down *why* pre-gain.
5. **Plugin layouts.** Two entries in `AUDIO_IO_LAYOUTS`, write the aux
   buffers in `process()`, named ports.
6. **Four stems**, if ever: widen `StemControl`/`Mixer` from 3 to 4 and add
   the fader. Independent of all the above, and only worth it once
   on-device HTDemucs splitting is something people actually run.

## Open questions for Dan

1. **Is the Pi 4 tier acceptable?** If stems-out means "desktop, Pi 5, or
   WSOLA only", is that fine, or does it need to work everywhere, in which
   case WSOLA becomes the only engine and R3 is off the table for this
   feature permanently?
2. **Which output first?** AES67 is the one with a spec already written and
   a real receiver (Overdeck). The plugin is the one you can test in Reaper
   in an afternoon with no network. The engine work is identical for both.
3. **3 or 4 stems** (§4) — I'd ship 3 at 6 channels and let `order=` carry
   the width.
4. **Pre-gain** (§5) — I'd take pre-gain plus the post-gain `main`, and
   label the STEMS screen when it's live.
