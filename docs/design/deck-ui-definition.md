# Drawing a mirrored deck: handshake, state, UI definitions

**Status:** design exploration, 2026-11-30. Nothing here is built and most of
it is undecided. It sits on top of [Overlink](overlink.md) (audio plus a
timeline). The question it answers: when Overdeck mirrors a deck, **how does
it know what that deck's screen should look like?**

## 1. The problem

A mirror needs two things: the deck's **state** (track, playhead, cues,
what's on screen) and a **way to draw it**.

- **A freedj deck mirroring a freedj deck** is the easy case. Both sides
  have the same skins and the same renderer. The receiver only needs the
  state and the name of the skin the sender is showing.
- **A deck someone else builds**, say another developer adding Overlink to
  an XDJ-1000, is the hard one. Overdeck can't know its screen in advance.
  Either it draws a **generic deck**, or the deck **tells it** when it
  connects: what it is, what state it can report, and maybe what its
  screen looks like.

So everything below hangs on a **handshake**. Without one, a mirror can
only be generic.

## 2. Two channels

Overlink v0 is all UDP multicast, which suits audio and the timeline:
time-critical, loss is tolerable, and the next packet restates everything.
A handshake and screen state are the opposite: they're per receiver and
must not be lost (a missed "menu opened" leaves the mirror wrong until the
next change). So:

| Channel | Carries | Transport |
|---|---|---|
| **Media** (Overlink v0) | audio, timeline | UDP multicast, as now |
| **Control** (new) | handshake, state changes, the UI definition, commands back | **TCP**, one connection per receiver |

A sender with a control channel names its port in its SDP:

```
a=x-overlink:1 role=main player=2 timeline=5008 control=5010
```

No `control=` means no handshake: the receiver draws the generic mirror
(§4, tier 0).

## 3. The handshake

On connect, each side sends one message.

**Deck → receiver: `hello`**

| Field | Example | |
|---|---|---|
| `protocol` | 1 | Overlink control version |
| `deck` | `{vendor: "example-dev", model: "XDJ-1000 Overlink", software: "0.4.1"}` | for display and logs, never for behaviour |
| `player` | 2 | Link player number, as in the SDP |
| `skins` | `["freedj/cdj3000@1", "freedj/xdj1000mk2@1"]` | skins it can be drawn with that the receiver may have built in, best first |
| `definition` | `{hash: "sha256:…", size: 18_422}` or none | its own UI definition (§6), fetched only if wanted |
| `state` | `["core", "cues", "loop", "browse", "x.example-dev.fx"]` | the state sections it reports (§5) |
| `commands` | `["play", "cue", "hot_cue", "browse_move", "load"]` | what it will accept back (§7), possibly none |
| `screens` | `["playback", "browse"]` | the screens it has |

**Receiver → deck: `welcome`**

| Field | |
|---|---|
| `protocol` | the version both will use (the lower) |
| `skin` | the one picked from `skins`, or none |
| `want_definition` | true if it has none of the skins and will draw from the definition |
| `state` | the sections it wants (a tile showing only the waveform needs `core` and nothing else) |
| `commands` | true if this receiver will send commands, and so the deck may want to ask its user |

Then the deck sends a full snapshot of the sections asked for, and only
changes after that. Over TCP, nothing is lost or reordered, so changes need
no sequence numbers. A reconnect starts over with `hello`.

**Encoding:** length-prefixed messages, each a map (CBOR is the obvious
choice: compact, self-describing, a library on every platform, MCUs
included). The **timeline stays binary UDP**. The control channel never
carries anything time-critical, so its latency only shows in menus and
lists.

## 4. Three tiers of drawing

The receiver picks the best one it can:

| Tier | When | Looks like |
|---|---|---|
| **2. Known skin** | `hello.skins` names one the receiver has built in | exactly the deck: freedj mirroring freedj, or a deck that chose to look like one |
| **1. Described** | no known skin, but a `definition` | the deck's own screen, drawn from its definition |
| **0. Generic** | no handshake, no definition, or a definition the receiver can't draw | a plain mirror: waveform, playhead, beat, BPM, pitch, PLAY / CUE, hot cues, the track's title and art |

Tier 0 must always work and must look good. It's what a level A sender (audio
only, state from Link) and every deck in its first version gets. It's also
the fallback when anything above fails, so it's the first thing to build.

**For the XDJ-1000 developer** this means:

- **No work:** they send AES67 and get tier 0 from Link state, accurate at
  each beat.
- **Add the timeline:** they get tier 0, accurate to the sample.
- **Add the handshake and `core` state:** the mirror shows exactly what
  the deck reports.
- **Add a definition:** the mirror looks like their screen.

Or they can claim a freedj skin (`freedj/xdj1000mk2@1`) if their screen is
close enough. Every step is optional and each one pays off on its own.

## 5. The state schema

Named sections. A deck reports the ones it has. Field names are fixed
within a section, so any receiver can draw any deck's `core`.

| Section | Fields (sketch) |
|---|---|
| `core` | track (title, artist, art hash, length, key, Link slot and id), bpm, pitch %, tempo range, master tempo, playing, cued, reverse, slip, sync, master, the deck's own clock time (a remaining / elapsed readout) |
| `grid` | beat grid (or "fetch from Link"), first beat, bar phase |
| `waveform` | "fetch from Link" or the data itself (detail + overview, the band encoding named) |
| `cues` | memory cues and hot cues: position, colour, name, loop length |
| `loop` | in, out, active, beat length |
| `browse` | the list on screen: title, rows (text columns, art hash), cursor, scroll, path |
| `menu` | the menu on screen: rows, values, cursor |
| `pads` | pad mode, each pad's colour and lit state |
| `stems` | each stem's level, mute, solo, ready |
| `x.<vendor>.<name>` | anything else, as free key / value data. Only drawn by a definition that names it |

Positions are not in the state: they come from the timeline, which is
sample-accurate. The state names what's on screen, the timeline says where
the playhead is.

Waveforms and grids are large. A Link deck already serves them over
dbserver, so `waveform: link` tells the receiver to fetch them the way
FOLLOW does today. A deck that isn't on Link sends them once per track.

## 6. The UI definition

What a deck sends so that a receiver that has never seen it can draw it.

**Data, not code.** It has to be drawable by an Overdeck panel, a Pi, a
browser, or a microcontroller behind a round jog LCD. It must not be able
to stall or crash the receiver, and it's small. If a player one day needs
more than the format can say, the WASM mods in [mods.md](mods.md) are the
escape hatch, not this.

**Shape (a sketch, not a format):**

```toml
[definition]
name    = "XDJ-1000 Overlink"
version = 3
palette = { bg = "#000000", accent = "#e8a33c", text = "#ffffff" }
fonts   = ["sha256:…"]          # fetched like art, by hash

[[screen]]
id     = "playback"
when   = "not browse.open and not menu.open"
layout = "full"                 # also "tile", "round": one block each
aspect = "16:9"                 # drawn in 0..1 units, letterboxed to the host's size

  [[screen.widget]]
  kind = "waveform_detail"      # native: drawn by the receiver from the timeline
  rect = [0.0, 0.55, 1.0, 0.30]
  bands = "3band"

  [[screen.widget]]
  kind = "text"
  rect = [0.02, 0.02, 0.6, 0.06]
  bind = "core.track.title"
  size = 0.05

  [[screen.widget]]
  kind = "readout"
  rect = [0.75, 0.02, 0.23, 0.08]
  bind = "core.bpm"
  format = "{:.1}"

  [[screen.widget]]
  kind = "pad_row"
  rect = [0.0, 0.88, 1.0, 0.12]
  bind = "cues.hot[0..4]"
  tap  = "hot_cue"              # a command, sent back only if commands are on (§7)
```

**Widgets:**
- **Native**, drawn by the receiver and driven by the timeline. These are
  why mirrors stay in time with the audio:
  - waveform detail and overview;
  - playhead and beat grid;
  - phase meter;
  - jog ring;
  - beat counter;
  - remaining / elapsed time.
- **Plain:**
  - text and readout;
  - list (browse, menu);
  - pad and pad_row;
  - meter;
  - image (by hash);
  - box and line;
  - icon from a small fixed set.

Layout is rectangles in 0..1 units, one block per form factor (full, tile,
round), and a screen is chosen by a `when` condition over the state. No
flexbox, no scripting: a CDJ screen is fixed rectangles anyway.

**Caching:** a definition is named by its content hash. A receiver keeps the
ones it has seen, so after the first connection `hello` costs one hash
compare.

**Fidelity:** a freedj skin is native code and pixel-exact (it has to match
the real players). A definition will be close but not exact. That's the
reason for tier 2: decks we draw natively stay native, and definitions are
for decks we don't. Moving freedj's own skins onto definitions is only
worth it if the format turns out good enough to keep them exact. Don't
plan on it.

## 7. Commands back

A mirror can be a remote control: tapping a hot cue on Overdeck's screen
fires it on the deck. That's the "pixels plus touches" remote, without the
pixels.

- **The deck lists** in `hello` what it accepts. An empty list makes it a
  pure mirror.
- **Commands are ODP-shaped verbs** (`play`, `cue`, `hot_cue n`,
  `browse_move ±n`, `load`), not raw touches, so they mean the same thing
  on every deck.
- **Off by default on both sides:**
  - a booth deck mirrored by someone else's Overdeck must not take orders
    from it unless its user said so;
  - a mirror that sends commands says so in `welcome`, so the deck can
    show it.

## 8. Who draws: freedj or Overdeck?

Today a mirror slot is a freedj plugin instance with FOLLOW, drawing into
the display contract. That stays right for tier 2: freedj has the skins.

For tiers 0 and 1 the drawing only needs the state, the timeline and the
widget set, not a deck engine. So there are two options:

- **(a) The freedj plugin draws all three tiers.** One renderer, but every
  mirror costs a plugin instance (audio thread, Link stack, renderer).
- **(b) A shared crate** (`deckui`: the state schema, the widget set, the
  definition renderer, tier 0) used by both freedj and Overdeck's panel, so
  Overdeck can draw a tier 0 or 1 mirror with no plugin.

(b) fits the Pi better and keeps one renderer. It also bends Overdeck's
rule that it never learns what a deck is, though only as far as a generic
deck. **Not decided.** (a) first is fine, since it needs no new crate
boundary to prove the idea.

## 9. Order of work

1. **Tier 0 in freedj FOLLOW**, from Link state plus the Overlink timeline.
   No handshake. It proves the generic look and is useful at once (any
   AES67 or Overlink deck).
2. **The control channel and the handshake**, freedj to freedj, tier 2
   only:
   - `hello` names the skin;
   - state sections `core`, `cues`, `loop`, `browse`, `menu`;
   - the mirror draws the sender's actual screen.
3. **Hand the handshake to the XDJ developer** at that point. It's the
   piece they need to identify their deck and report `core`. Agree the
   state schema with them before freezing it.
4. **The definition format (tier 1)**, shaped by a real outside deck rather
   than guessed. Start with the widgets their screen needs.
5. **Commands back**, once mirrors are trusted.

## 10. Open questions

- **Encoding.** CBOR over TCP is the working assumption. JSON would be
  easier for an outside developer to debug.
- **Fixed vs extensible core.** Is the `core` section fixed by us, or
  versioned and grown with outside decks?
- **Definitions per deck or per model.** Can a deck change its definition
  mid-session (a mode switch), or does it switch between screens it
  declared up front?
- **Discovery without SAP.** Does a deck that sends no AES67 (state only,
  audio by cable) advertise its control channel some other way, such as
  mDNS `_overlink._tcp`?
- **The renderer.** Where tier 0's renderer lives (§8), and whether
  Overdeck ever draws decks itself.
