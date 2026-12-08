# Design: the dual deck (two layers, one screen)

Status: **built, experimental** (2026-12-07). `opendeck a.mp3 --deck-b b.mp3`.
Related: [`player-crate.md`](player-crate.md) (option 2, "the dual-layer
deck"), [`rt-audio-isolation.md`](rt-audio-isolation.md) (device selection,
which this uses for `--audio-device-b`).

## What it is

Two whole decks in one process behind one window. Each layer is a complete
`DeckApp` made by the same `build()` as a single deck: its own track, audio
thread and stretcher, transport, cues, loops, and Link player. One layer at a
time has the screen; its waveform is the main one, and the screen's controls,
the on-screen jog and the keyboard drive it. The other plays on behind and is
drawn in the CDJ-3000 skin's WAVEFORM view, the stacked strip above the main
waveform, labelled with its letter, title and tempo. **TAB** flips.

**Up to four layers** (2026-12-07, Dan: "let's play with 4 decks in the
flip"): `--deck-c` and `--deck-d` add layers C and D. TAB goes on to the
next layer, Shift+TAB back, F1-F4 straight to one; on a pad L1 goes on
and SELECT + L1 back (the left shoulder, under the finger that isn't on the
jog stick; Dan, on the R36). The layer shown behind is the one
you flipped from, not a fixed one: flipping back and forth between two shows
each the other, which is the outgoing and incoming pair of Overdeck's deck
flip. Each layer claims its own Link player number (a two-to-four-player
rig on its own: with every layer taken, a real player on a mixed network
has 4 - layers numbers left). Each holds its whole track in RAM, about 127
MB for six minutes; the ring mode of
[`paged-track.md`](paged-track.md) is what makes four fit a 1 GB
handheld.

It is a deck, not a mixer: the layers go out as two decks do, each to its own
sound card (`--audio-device-b`) or both to one, where the sound server sums
them. There is no crossfader and no level control between them.

## How the flip works

The player-crate plan says two players in one screen needs phase 0 (lifting
the engine out of `DeckApp`). It does not, for this: the *screen* can move
instead of the *deck*. `DeckApp` already holds its screen as separable parts,
and a flip (`DeckApp::take_screen`) moves them as one unit:

- the window, with its egui-winit input state;
- the renderer (wgpu surface, pipelines, waveform textures);
- the egui context;
- the faceplate sprites baked in that context (`chrome`).

They must move together. An egui context numbers its textures from 0 and the
renderer knows them by those numbers, so one layer's context drawing into the
other's renderer painted its cover art where the jog's sprite was (seen in
the first build). And a new egui-winit state restarts its clock, which egui
asserts against when the context has seen later times (the second build
panicked on the second flip). The context's memory (the meter slot's view,
scroll positions) therefore belongs to the screen, which is right.

The receiving layer then pushes its own track into the renderer (waveform,
RGB colours, stem detail, colour mode) through the setters a load already
uses, and starts its playhead where it is heard. A flip takes 25–40 ms.

The layer behind has no window, so `DualDeck::about_to_wait` gives it a
`background_tick` (its event channel, a load in progress, DVS) at least every
50 ms. Its audio runs on its own threads regardless.

## The strip

The WAVEFORM view already drew a Link player's waveform from a
`remotewave::WaveData` fetched from that player's dbserver. The layer behind
builds the same record from its own analysis, with the same functions that
serve it over Link (`opendeck_mediaserver::{waveform_blobs, three_band,
rgb_waveforms, grid_beats}`), cached until the track, its waveform or its
grid changes, with a fresh playhead each frame (`DeckApp::peer_view`). No
network is involved. Two gates in the meter slot are relaxed for it
(`DeckSnapshot::layer_peer`): the strip is drawn even when this layer is Link
master, and even with nobody on the network.

## Link: two players, one address

Each layer is a full Link player with its own number (as Denon's dual-layer
decks are). Both default to AUTO and the claim logic separates them (4 and 5
in testing, about 8 s after start); `--player N` gives A its number and B the
next. That is the right model: a DJM can put the layers on two channels, which
is what dual output is for.

1. **One socket per port** (`prodj::share_ports`, called by `run_dual`
   only). Bound separately, a peer's unicast to our address (a CDJ-3000's
   status, a master handoff, a media query) reached whichever layer's socket
   the kernel picked. Now layer A's listener owns each port's socket and
   hands every packet to both layers' handlers, which already tell their own
   traffic from the other's by player number and sender port (as two
   OpenDecks on one machine do). With one deck `share_ports` is never called
   and `prodj::spawn` is the per-player listener it always was. Test:
   `prodj::shared_port_tests`; live, a single-deck peer on `lo` and the dual
   deck each saw the other's players (4, 5 and 1).
2. **One media server per address.** Layer A's dbserver/NFS library is
   shared with B (`DUAL_LIBRARY`, set before B is built so B's first load is
   served too); B starts no server of its own (`Config::second_layer`). Both
   loaded tracks are rows in it. Caveat: the dbserver's MENU_AVAILABLE reply
   names layer A's player number for either.
3. Two of the four usual player numbers go to one box.

## Not yet

- Controllers: those mapped to deck A follow the screen (`DualDeck::
  route_controls`: A's Deck/Ui events go to B while B is in front);
  controls mapped to deck B (a two-deck controller's B side) still drive B.
  Their LEDs show the deck they are wired to, not the front one.
- The layer behind does not show its loop in the strip (`active_loop`).
- On the iPad and phone there is no TAB; a touch control is needed.

## On the SDL renderer (handhelds)

`sdl_backend::run` drives a `Layers`: one deck, or the `DualDeck`.
`take_screen` moves an SDL host (its event pump, canvas and egui state) as
it moves a winit window. TAB flips, and on a game controller L1 does; the loop never sleeps past 50 ms so the layer behind gets
its tick. Under `OPENDECK_BARE_SCREEN` on a square panel the layer behind
is in the WAVEFORM strip and the readouts below are the front layer's.

## On a handheld's panel

Under `OPENDECK_BARE_SCREEN` on a panel taller than 16:9, the layer behind
is also in the panel under the screen (the WAVEFORM strip keeps it, for
CDJ-3000 users), drawn by the
renderer's second slot (`Renderer::set_peer`, `Viewports::peer`): the same
shader / CPU rasteriser as the main waveform, fed the layer's own columns
(`DualDeck::feed_peer` → `PeerKey::Local`). On one deck the same panel shows
a Link player, its detail turned back into columns
(`remotewave::peer_wave`). The flip resets the slot (`take_screen`). Where
that player's playhead comes from (position packets, or its beats on older
players) is in `docs/reference/remote-playhead.md`.

## Found on the way

- The Link strip (a real player's waveform) draws the 20-byte detail header
  as waveform: `dbserver::Client::waveform_detail` returns header + entries
  and the strip indexes from byte 0, so in BLUE colour mode a remote player's
  strip is 20 entries (133 ms) late. The 3-band and RGB modes read stripped
  ANLZ entries and are not affected. The local strip has no header.
- PLAY from a paused cue sometimes starts with one underrun of ~40 ms of
  silence (2 of 5 single-deck runs): a late start, not a click. Not caused by
  the dual deck; it was its startup underrun (A playing while B decoded) that
  was, and A now starts only once both are built.

## Testing

Headless, with `OPENDECK_SCRIPT` (the script moves with the screen):

```sh
OPENDECK_LINK_IFACE=lo OPENDECK_DVS=off \
OPENDECK_SCRIPT="5:shot=a.png; 6:layer; 7:play; 9:jog=4x40; 11:shot=b.png; 12:layer; 14:shot=a2.png; 15:layer; 16:layer; 18:quit" \
opendeck a.mp3 --deck-b b.mp3
```

Unit tests: `dual_deck_tests` (the view, its caching and playhead, the label,
a flip with no window), `remotewave::local_wave_data_is_what_a_player_would_send`,
`devscript::parses_layer`.
