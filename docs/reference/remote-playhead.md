# Where another player's playhead is

OpenDeck draws other players' waveforms (the handheld's incoming panel, the
WAVEFORM strip, a FOLLOW deck), so it needs to know where in its track each
of them is, many times a second. Pro DJ Link tells you this two different
ways depending on the player. This page covers both, and the mistake made
with the second one.

## What a player sends

| Packet | Port | Who sends it | How often | What it says |
|---|---|---|---|---|
| **Absolute Position** (type 0x0b, 60 bytes) | 50001, **unicast** to every device that has announced | CDJ-3000 only | ~33 a second while a track is loaded | the playhead in ms, the pitch, the track length |
| **Beat** (type 0x28) | 50001, broadcast | every player, while playing | on every beat line | the beat's place in the bar (1–4), the BPM, the pitch. **No beat number.** |
| **Status** (CDJ status, type 0x0a) | 50002 | every player | every ~200 ms | PLAY/pause, pitch, master, and the **beat number** (counted from 1; 0 = before the first beat) |

What that means:

- **CDJ-3000:** the position packet gives the playhead directly. Run it on at
  its pitch from when the packet arrived, and smooth it for drawing.
- **Older players** (XDJ-1000MK2, CDJ-2000NXS2, …) send no position. What
  you have:
  - the status says *which* beat it is on, but the status arrives on its
    own 200 ms timer, so it doesn't tell you *where inside* that beat;
  - the beat packet tells you *when* a beat line was crossed, but not which
    beat it was.

  You need both, plus the track's beat grid (from the player's database,
  as for the waveform), to get a playhead.

Players also disagree about the beat number around a beat line. An
XDJ-1000MK2's status moves to beat *n* with *n*'s beat packet. A CDJ-3000
(firmware 3.22) moves it halfway through beat *n−1*, naming the nearest
beat. So the beat number in any single status can be off by one.

## How OpenDeck does it

`follow::FollowClock` (`crates/app/src/follow.rs`), written for FOLLOW and
now also used by the incoming panel:

1. **Beat packet:** put the playhead on the next beat's line in the grid,
   at the moment the packet arrived. That is the one moment the position is
   known exactly. Lost packets count: if two beats have gone by, it moves two.
2. **Between beats:** run on at the player's pitch.
3. **Status:** take PLAY/pause from it. Use its beat number only to catch a
   *jump* (a cue, a search, a beat jump, a loop). It counts as a jump only
   when two statuses in a row disagree with the clock by more than the
   off-by-one above, and only from a status in the first half of a beat,
   where every player names the same beat.
4. **Bar position:** each status's beat number and place in the bar vote on
   how this player's numbering lines up with bars. With that settled, a beat
   packet's place in the bar identifies its beat exactly.

`follow::Smooth` is what gets drawn. It runs on every frame at the pitch and
is pulled gently (150 ms time constant) toward the clock, so the few ms a
beat packet corrects by don't jerk the waveform. A jump of more than 300 ms
is taken at once.

Who uses which:

| View | CDJ-3000 (position packets) | Older player (beats only) |
|---|---|---|
| FOLLOW deck (`follow_target`) | position, unless the track is beats-only | `FollowClock` |
| Handheld incoming panel (`DeckApp::link_peer`) | position + `RemoteWave::smooth_playhead` | `FollowClock` + `follow::Smooth` (since 2a95e2a) |
| Link WAVEFORM strip (meter slot) | position | not drawn (no position) |

A position packet more than 1 s old counts as absent, so a CDJ-3000 that
stops sending them falls back to the beat clock.

## The mistake (fixed in 2a95e2a, 2026-12-07)

The first version of the incoming panel (653e653) placed an XDJ like this:

    playhead = time of (status's beat) in the grid + (time since that status)

That treats each status as if it arrived exactly as its beat began. It
doesn't: the status is on a 200 ms timer, the beat (at 128 BPM) lasts
469 ms, and a status can come anywhere inside it. Every status therefore
pulled the estimate back to the start of the beat it named. That is up to a
whole beat behind, and it happened five times a second. The 0.4 s smoother
dragged the waveform back and forth towards each new wrong target, so on the
R36 the incoming XDJ's waveform visibly lurched and slowed. Dan: "the way
the incoming data is drawn looks kinda janky".

FOLLOW had already solved this (beat packets for timing, statuses only for
jumps), so the panel now uses the same clock. The test
`follow::tests::an_incoming_xdj_scrolls_smoothly_from_its_beats` covers it:
a 128 BPM XDJ with beat packets on the beat and statuses every 200 ms, 70 ms
out of step with them. Drawn at 60 fps, the playhead never goes backwards
and stays within 25 ms of the music.

**Lesson:** a status packet's beat number says *which* beat, never *when*.
Timing comes only from a beat packet or a position packet.

## Still open

- Fixed after bd07bb7: the handheld re-rasterised the incoming waveform at
  the playhead's fractional position (at most 30 times a second, then every
  frame). Each raster binned the track's columns into pixels differently, so
  the peaks changed shape as it scrolled ("waving"). It now goes through the
  whole-pixel scroll cache the deck's own waveform uses
  (`waveform_cpu::draw_wave_cached`): each frame is the last one moved by
  whole pixels, and only the columns that entered are drawn, so it is cheaper
  too. Test: `an_incoming_waveform_scrolls_by_whole_pixels_and_keeps_its_shape`.
  `RUST_LOG=incoming=debug` logs the clock and the drawn playhead each frame.
  Don't leave it on: written to the SD card, it caused 100 ms stalls.
- The WAVEFORM strip could use `FollowClock` too, to show an XDJ's waveform
  there.
