# Paged track: a deck that never holds the whole track

Status: **in progress** (2026-12-07). Phases 1 (sample-exact seeks) and 2
(the `Pcm` seam, track ids) are built; the rest is the plan. Dan: "I want to
make it so we don't have to load the whole track into ram", and "we need
the option to use a ring buffer and not load the whole track".

## The option

`OPENDECK_TRACK_BUFFER=whole|ring` (and a MENU setting later).

- **whole** (the default, as today): the track decoded whole.
- **ring**: a window of decoded audio around the playhead, read on through
  the file as the deck plays, plus a small window (about 1.5 s) at the cue,
  each hot cue and memory cue and the loop, so those stay instant as on a
  CDJ. Only a needle search into audio not yet decoded waits for a decode.

The pages below are how the ring is held: the window around the playhead
is the run of pages from a little behind it to well ahead, moving with it.

## Why

A deck keeps its whole track decoded, as interleaved f32: about 127 MB for
six minutes of 44.1 kHz stereo, plus about a third of that again in copies
while it loads. That is fine on a desktop or an iPad. It is not fine on a
1 GB handheld (the R36) with two decks, let alone four, nor on a Pi Zero.

A CDJ does not hold the track either. It reads from the stick around the
playhead and keeps what the cue, hot cues and loop need close to hand.

This is not the output ring. The ring between the stretcher and the sound
card stays as it is (decided 2026-11-28); it holds about
20-30 ms of output, not the track.

## The shape

- **Pages.** The track is a table of fixed pages (`PAGE_FRAMES` = 32 768
  frames, 0.74 s at 44.1 kHz, 256 KB of stereo f32). A page is decoded,
  or not there. Positions stay what they are today: absolute interleaved
  sample indices, so cues, loops, Link positions and clamps do not change.
- **The source stays.** The compressed file stays open (or, for a LINK or
  NFS track, in RAM, which it already is while it loads). A page is decoded
  again from it whenever it is wanted.
- **A pager thread per deck** keeps pages resident around what the deck can
  reach without warning:
  - the playhead: about 20 s ahead and 5 s behind, more ahead at high speed,
    the other way in reverse or SLIP REV, and the slip shadow;
  - the cue, every hot cue and memory cue, the loop (in and out), and the
    point BEAT JUMP and the needle would land on next.
  Anything else is evicted, least recently used first, under a budget per
  deck (`OPENDECK_TRACK_MB`, about 48 MB by default on a small board).
- **A miss waits.** The processor already waits at the decode frontier of a
  streaming load (`complete` false: sleep 2 ms, try again). A page that is
  not resident is the same case, and the processor asks the pager for it
  first. A needle search into cold audio is heard after one page decode
  (a few ms on a desktop, tens of ms on a small board), which is what a CDJ
  does too. Hot cues, the cue and loops never miss.
- **Load** stays the streaming load. `Prep::stream` decodes from the top as
  now and feeds the waveform, auto cue, beat and key analysis, but stores
  pages into the table instead of one growing `Vec`: the ones in the budget
  stay, the others are dropped once analysed. No more whole-buffer copies
  per `Grow`.

## What has to be true first: seeks land exactly (phase 1, built)

A page decoded after a seek must hold exactly the samples a decode from the
top holds at the same place, or the beat grid, the cues and the join
between two pages drift or click. Measured with
`crates/decode/examples/seek_exact.rs` on an 8.8-minute MP3, then a
2-minute cut of it in each format, 19 targets each:

| format | as found | after the fix | note |
|---|---|---|---|
| WAV, AIFF | exact | exact | |
| FLAC | exact | exact | |
| MP3 | +1105 frames off | **exact** with a 4096-frame pre-roll | we keep the encoder delay (rekordbox's timeline); Symphonia's seeks do not. `seek` now shifts by it. The pre-roll fills the bit reservoir. |
| AAC (m4a) | right frame | right frame, level matches | not bit-exact: noise substitution draws new noise after a seek; inaudible |
| Ogg Vorbis | +1024 frames off | +1024 frames off | not yet understood; Ogg stays whole-track |

`crates/decode/tests/seek.rs` holds this for MP3 (exact), FLAC (exact) and
AAC (aligned, same level).

So pages are decoded with a 4096-frame pre-roll, and a track pages only if
its format seeks exactly (WAV, AIFF, FLAC, MP3, AAC). Ogg, and anything
that fails, plays as today, whole.

## What else stands in the way (from a survey of every reader)

1. **The buffer's address is the track's identity.** Stems
   (`StemBank::is_for`, a `Weak` pointer compare) and DVS (`buf_id`) tell
   tracks apart by the `Arc<Vec<f32>>`. A track gets an id instead.
2. **Readers index a slice.** The processor's block read, scrub, slip,
   reverse, the stems mixer (`Mixer::at`) and DVS (4-point Hermite at any
   spot, on the audio thread) all take `&[f32]`. They go through a `Pcm`
   reader: `read(start, out) -> resident samples`, `at(i) -> Option<f32>`.
3. **Sample rate.** A track at another rate than the deck goes through a
   stateful resampler; a page decoded on its own would not join its
   neighbour exactly. Such tracks stay whole until pages carry their own
   resampler run-in (a pre-roll at the file rate does it).
4. **Stems.** On-device Demucs normalises over the whole track, aligns
   against a whole mono copy, and the bank of stems is whole-length i16
   (more than the track itself). Stems are off on the small boards; with
   stems on, the track stays whole for now. Paging stems is a later step.
5. **DVS ABS** lands anywhere at once on the audio thread. The pager
   follows the record's position like a playhead; a needle drop into cold
   audio is silent for one page decode.
6. **Startup paths.** The launch track (`AudioHandle::open`, analysis at
   startup) decodes and analyses outside `Prep::stream`. It moves onto the
   same load path.
7. **AUTO CUE switched on later** re-scans from 0; the loader already finds
   the first sound, so it keeps it.

## Phases

1. Exact seeks (built): `seek` shifts MP3 by its encoder delay; tests per
   format.
2. A `Pcm` type in place of `Arc<Vec<f32>>`, with only the whole-track
   backend, and a track id (built, `crates/app/src/pcm.rs`). It reads as a
   slice for now. The stems bank and DVS know the track by its id, which a
   streaming load keeps as it grows the buffer (they compared buffer
   addresses, which change at every grow).
3. Ring mode: the readers that run while the deck plays (the processor's
   block read, scrub, slip, reverse, the stems mix, DVS) read through
   `Pcm` instead of a slice; the paged backend and the pager, behind
   `OPENDECK_TRACK_BUFFER=ring`, for formats
   that seek exactly and tracks at the deck's rate. Tests: a deck plays,
   seeks, hot-cues, loops, reverses, slips across page edges and its output
   matches the whole-track deck sample for sample (MP3/FLAC/WAV).
4. Default on where memory is short (R36, Pi Zero, any board under 2 GB);
   measure memory and misses on the R36 with `rt_budget`.
5. Later: stems on pages, Ogg, other-rate tracks.
