# CDJ-400 over local USB HID

A CDJ-400 (and the CDJ-900/2000 generation it belongs to) plugged straight into
the machine's USB port speaks a **plain vendor HID** collection: no handshake,
no vendor secret, no socket. `surface/cdj400hid.rs` reads it and turns it into
the same `ControlEvent`s the MIDI and I2C surfaces send, so the deck behaves
exactly as it does with any other controller.

This is the counterpart of [`cdj-hid.md`](cdj-hid.md): that one covers a
CDJ-3000 in CONTROL MODE, which is a *network guest* and needs the
challenge-response; this one is the deck on your own USB bus.

## What the unit says it is

| | |
|---|---|
| USB ID | `08e4:0143` (Pioneer, PIONEER CDJ-400) |
| Interfaces | Audio (streaming + control, a built-in sound card), **MIDI**, **HID** |
| HID node | `/dev/hidrawN`, plus a `hiddev` node on the same interface |
| Report | report ID 2, **20 bytes in**, **36 bytes out** |

Report descriptor, read from the unit with
`cat /sys/class/hidraw/hidrawN/device/report_descriptor`:

```
06 a0 ff 09 01 a1 01                            usage page 0xFFA0, usage 1
09 02 a1 00                                     report ID 2
06 a1 ff 09 03 09 04 15 80 25 7f 35 00 45 ff    usage page 0xFFA1
75 08 95 14 81 02                               input:  20 bytes, logical -128..127
09 05 09 06 ... 95 24 91 02                     output: 36 bytes (the lamps)
```

hidraw strips the report ID, so a `read()` hands over the 20 payload bytes.

## Field map

Same 20-byte layout the CDJ-2000Nexus / CDJ-900Nexus use, as Mixxx documents it
in `res/controllers/Pioneer CDJ HID.hid.xml` and `Pioneer-CDJ-HID.js`. Confirmed
byte for byte on a CDJ-400 by capturing reports while driving the unit by hand.

| byte | bits / type | control |
|---|---|---|
| 0 | `0x01` `0x04` `0x08` `0x10` `0x20` `0x40` `0x80` | EJECT · PREV · NEXT · SEEK ◀ · SEEK ▶ · CUE · PLAY |
| 1 | `0x20` `0x40` `0x80` | RELOOP · LOOP OUT · LOOP IN |
| 2 | `0x08` `0x10` `0x20` `0x40` `0x80` | TIME · DELETE · CALL ◀ · CALL ▶ · MEMORY |
| 3 | `0x02` `0x08` `0x40` | JOG MODE · MASTER TEMPO · BACK |
| 4 | `0x10` `0x20` `0x40` `0x80` | 16 · 8 · 4 · 2-beat loop |
| 5 | `0x20` `0x40` `0x80` | hot cue 3 · 2 · 1 |
| 6 | `0x01` | TAG TRACK |
| 7 | `0x01` `0x20` | REV · platter touch (`0x40` = direction, `0x80` = moving) |
| 10 | u16 LE | browse knob |
| 12 | **i16 LE** | tempo fader, ±1000 end to end |
| 14 | **i16 LE** | jog counter, 4 counts per detent, ~16000 per turn |
| 18 | i16 LE | needle search |

### What the capture proved on the 400 itself

| field | measurement |
|---|---|
| PLAY | byte 0 goes `0x00 → 0x80 → 0x00` for one press and release |
| CUE | byte 0 goes `0x00 → 0x40 → 0x00`, held while the button is down |
| tempo | byte 12..13 as i16 LE reads **exactly −1000 at the bottom and +1000 at the top**, sent continuously while moving |
| jog | byte 14..15 as i16 LE counts **4 per detent**, ~16000 per hand revolution |
| touch | byte 7 = `0x20` while the top plate is touched; `0x40`/`0x80` appear while the platter turns, so they are direction/movement, **not** touch |

The rest of the table (bytes 1–6, needle search) is the family's and has **not**
been exercised on a 400: treat it as such until someone reports back.

The jog is rescaled through `lanhid::JogScaler::per_rev(16000.0)` so a platter
turn scrubs the same 1.8 s a CDJ-3000 turn does — the feel is therefore the
same as any other CDJ surface, not a second convention.

## Trying it

```sh
# the deck's user needs the hidraw node (see the udev rule below)
OPENDECK_CDJ400_HID=auto ./opendeck track.mp3
# or pin the node
OPENDECK_CDJ400_HID=/dev/hidraw3 ./opendeck track.mp3
```

The log says which device it took:

```
cdj400-hid: /dev/hidraw3 is PIONEER CDJ-400
```

and with `RUST_LOG=opendeck_app::surface=trace` every report is printed:

```
cdj400-hid rx: [80, 00, 00, 00, 00, 00, 00, 00, 00, ...]
```

A deck plugged in after launch is picked up on the retry loop, and an unplug is
noticed and waited out.

## udev rule

A hidraw node is `crw------- root root` by default, so the deck's user cannot
open it. Hand this device to the `plugdev` group:

```
# /etc/udev/rules.d/99-opendeck-cdj400.rules
SUBSYSTEM=="hidraw", ATTRS{idVendor}=="08e4", ATTRS{idProduct}=="0143", \
    MODE="0660", GROUP="plugdev"
```

```sh
sudo udevadm control --reload-rules && sudo udevadm trigger
```

## Confirmed on the hardware, one control at a time

Each line below is a single action by the operator with the report delta read
back from the trace log, never a guess from the family table:

| control | delta seen | maps to |
|---|---|---|
| PLAY | `[0]00->80` then `80->00` | `PlayPause` |
| CUE | `[0]00->40` then `40->00` | `Cue{pressed:true/false}` |
| BACK | `[3]00->40` then `40->00` | `Back` (a level up in BROWSE) |
| platter turn | `[14]70->74->78…`, `[16]00->28->32`, `[7]40<->c0` | `JogDelta`, direction/moving bits |
| browse knob | `[10]32->31->30->2e` then `2f->3a` | `BrowseEncoderDelta` |
| tempo fader | `[12..13]` −1000 … +1000 | `TempoFader` |
| browse knob click | `[10]` one count per detent | `BrowseEncoderDelta` |
| browse knob push | `[3]00->20` | `Load` — ENTER: into the folder, or load the track |
| TEMPO key | `[3]00->10` (the decoder's unmapped-bit log named it) | cycles 6 % → 10 % → 16 % → WIDE |
| BROWSE / TEMPO RESET | `[3]` `0x20` / `0x04` | `Load` / fader back to centre |

The platter turned by its rim reports `0x40`/`0x80` (direction, moving) and
**not** `0x20`: that bit is the top-plate touch sensor alone, which is what the
code reads.

## Lamps

The 36-byte output report carries the lamps. Its layout is only known from
Mixxx's `lights` packet for the family, which their own comment calls an
example still to be worked out, so it is **off unless asked for**:

```sh
OPENDECK_CDJ400_LEDS=1 OPENDECK_CDJ400_HID=auto ./opendeck track.mp3
```

**The lamp packet is 36 bytes starting with report ID 1.** Taken from
`janisso/cdj_400_hid` (`controllers/python/cdj400_led_interactive.py`), written
for this deck and debugged on hardware: `REPORT_ID = 0x01` — "confirmed working
for LEDs" — and the packet length is the OUT endpoint's `wMaxPacketSize`, 36.
The laminas sit at the very indices Mixxx lists (4 play/cue/loop, 5 master
tempo, 6 jog mode/reverse, 7 hot cues, 8 browse). Report ID 2, or an ID in front
of 36 payload bytes, is accepted by the kernel and lights nothing.

**The lamps need the deck in HID mode first.** Before any lamp report the host
must send report ID 1 with payload byte 1 = 1 (Mixxx's `request_hid_mode`
packet). Without it the deck accepts the writes, reports no error, and ignores
them — the lamps stay dark, or blink on their own, which looks like a mapping
bug and is not. The frame is re-asked every 5 s so a deck that forgets us comes
back by itself, and a lamp probe that writes report ID 0 instead of 2 leaves the
unit ignoring lamp reports until it is unplugged and replugged (or unbound and
rebound on the USB bus).

**The mode request is a one-shot per open, and it clears the lamps.** Asking
for HID mode again wipes whatever was lit; re-asking every few seconds means
the lamps go dark and stay dark, because the frame itself has not changed and
nothing repaints it. Ask once, then paint.

**Never rewrite an unchanged frame.** Measured on the unit: the same lights
report sent twice a second makes every lamp whose bit is set blink at that rate
— the deck reads a bit written again while already set as "blink me". So the
frame is steady-only (no paused-PLAY blink) and written only when the lamps
really change; the 5-second refresh re-asks for HID mode but does not repaint.

What it writes is the payload Mixxx lists
(PLAY, CUE, LOOP IN/OUT, RELOOP on byte 4; MASTER TEMPO on 5; JOG MODE and REV
on 6; the three hot cues green/red on 7; BROWSE on 8), with the report ID 2 in
front, which hidraw wants on write and strips on read.

If the deck's lamps misbehave, that flag is the first thing to turn off — and
the byte/bit to correct is then a capture away: the same trace log shows what
the deck sends when a lamp is toggled by hand.

## Not done yet

- **The output report (36 bytes).** PLAY/CUE lamps, the time and BPM readouts
  and the jog ring are all driven from there. The layout is not documented
  anywhere and has to be worked out byte by byte; Mixxx leaves the same packet
  as a TODO ("this is just example, fill in correct packet"). Until then the
  deck's own lamps stay dark and only the input side works.
- **VINYL / CDJ mode.** Byte 3 `0x02` (JOG MODE) is wired to `JogModeToggle`,
  but it is untested on the unit.
- **Velocity.** Byte 16 moves while the platter turns but is not calibrated to
  rpm, so `velocity_rpm` is 0 — the same choice `lanhid` makes.
