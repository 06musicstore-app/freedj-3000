# AES67 output: the deck on the network, no sound card

**Status:** first pass built (`crates/aes67`, `crates/app/src/audio_aes67.rs`),
2026-11-30. Tested on loopback against GStreamer's L24 receiver and against a
PTP master in a test; not yet against a real AES67 mixer or grandmaster.

## Why

A deck that plays straight into a networked mixer (Dante in AES67 mode, a
Ravenna console, a PipeWire host) needs no audio interface and no cable: one
ethernet port carries Link and the audio. It is also the first half of
Overbridge-style mirroring: once decks send AES67, a plugin host can take a
deck's actual audio off the network beside its Link data (see Overdeck's
`docs/plans/05-real-decks.md`). The Discord report of AES67 from an XDJ-1000
is the same idea from the other side.

## What it sends

- **Audio:** RTP (RFC 3550), payload type 96, L24 (24-bit big-endian PCM),
  48 kHz, stereo, 1 ms packets (48 frames, 300 bytes): the AES67 defaults
  every receiver must take.
- **Where:** a multicast group, by default `239.69.c.d:5004`, with `c.d` taken
  from the interface's address so two decks never share a group; or any
  unicast host.
- **Discovery:** SAP (RFC 2974) to `239.255.255.255:9875` every 5 s and at
  once when the clock changes, with an SDP naming the stream
  (`OpenDeck <host>` by default), `a=ptime:1`, `a=mediaclk:direct=0` and the
  reference clock: `ts-refclk:ptp=IEEE1588-2008:<grandmaster>:<domain>` when
  locked, `ts-refclk:localmac=<mac>` when free. Withdrawn (SAP delete) on exit.
- **QoS:** DSCP AF41 for audio, EF for PTP, AES67's classes.
- **Layers** (2026-12-07): a multi-layer deck (`--deck-b` … `--deck-d`)
  sends one stream per layer, so each lands on its own mixer channel:
  layer i goes to the group's last number + i (`239.69.c.d`, `.d+1`, …;
  with `OPENDECK_AES67_DEST` the same, from the address given) and is
  named with its letter (`OpenDeck <host> A` … `D`). The layers share one
  PTP follower (one pair of sockets on 319/320, one fit). Four layers are
  four 1 ms streams: about 9.4 Mbit/s on the wire.

## The clock

The RTP timestamp of a packet is the network's time in samples
(`mediaclk:direct=0`): PTP nanoseconds × 48 000 / 10⁹, mod 2³². The sending
thread sleeps until the network's time reaches the next packet and sends
everything due, so **the deck runs at the grandmaster's rate**: the mixer's
clock paces it and nobody resamples. A timeline that moves more than 20 ms
from the packets (the grandmaster found after a free start, a step) restarts
the timestamps from the network's time: one discontinuity, logged.

`ptp.rs` is a PTPv2 follower: E2E delay over UDP/IPv4, software timestamps,
one- and two-step masters, the best master picked from Announce by the
1588 comparison, no master role. A least-squares fit over the last 64 Sync
exchanges (8 s at AES67's 8 a second) gives offset and rate; the path delay
is the smallest of the last 8 measured. A grandmaster silent for 3 s puts the
clock in holdover at the learnt rate, never a jump. With no grandmaster at
all, the host's monotonic clock on a TAI-like timeline (Unix + 37 s) paces it.
The output waits up to 2 s at start for a lock.

Software timestamps are good to tens of microseconds on a quiet LAN, far
inside a receiver's link offset (1 ms or more). Hardware timestamps (PHC)
are a later step if a mixer turns out to need them.

## Using it

```sh
OPENDECK_OUT=aes67 opendeck track.mp3
```

| variable | default | |
|---|---|---|
| `OPENDECK_AES67_IF` | the first LAN interface | name or IPv4 address |
| `OPENDECK_AES67_DEST` | `239.69.c.d:5004` | group or unicast host, `:port` optional |
| `OPENDECK_AES67_NAME` | `OpenDeck <host>` | what the mixer lists |
| `OPENDECK_PTP` | on | `off`: the host's clock only |
| `OPENDECK_PTP_DOMAIN` | 0 | |

PTP listens on UDP 319 and 320. Linux reserves ports below
`net.ipv4.ip_unprivileged_port_start` (1024 on Pi OS) for root; lower it to
319, or give the binary `CAP_NET_BIND_SERVICE`, or run with `OPENDECK_PTP=off`.
If the ports can't be bound the deck logs it and runs on the host's clock.

Receiving it without a mixer:

```sh
gst-launch-1.0 udpsrc address=239.69.c.d port=5004 \
  caps="application/x-rtp,media=audio,clock-rate=48000,encoding-name=L24,channels=2,payload=96" \
  ! rtpjitterbuffer latency=10 ! rtpL24depay ! audioconvert ! autoaudiosink
```

or PipeWire's `module-rtp-sap` + `module-rtp-source`, which find it by name.

## Tests

- `crates/aes67`: RTP/L24 round trip and byte layout; the SDP lines AES67
  needs; SAP round trip; PTP messages round trip; best master; the fit learns
  offset and a 50 ppm rate through ±20 µs of noise; a master on loopback
  (two-step, 100 ppm fast, 3 s ahead) is followed to within 100 µs; a stream
  sends in-order packets and announces, then withdraws, itself.
- `audio_aes67`: a deck playing a 1 kHz tone streams it: about 1 000
  packets a second, sequence and timestamps contiguous, timestamps on the
  clock's timeline, the tone at its level and pitch, SAP naming the stream.
- By hand (2026-11-30): the app with a 440 Hz file to GStreamer on loopback,
  7.7 s received at 440.0 Hz with no step larger than the sine's own.

## Open

- Overlink ([overlink.md](overlink.md)): this stream plus a timeline, so
  Overdeck mirrors a deck sample-accurately.
- A real AES67 receiver with a real grandmaster: a Dante device in AES67
  mode, or `ptp4l` as grandmaster plus PipeWire. Check the receiver locks to
  the timestamps at its default link offset.
- Settings (MENU) for the output, not just the environment; iOS and Android.
- Headphones: a cue output on the sound card beside the network one.
- Receiving AES67 (a FOLLOW deck taking a real player's audio, Overdeck's
  network input): the same crate, the other direction, with the timestamps
  driving the rate conversion.
