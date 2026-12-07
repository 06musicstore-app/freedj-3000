# OpenDeck on the R36 handhelds

The RK3326 handhelds (R36S 640×480, R36 Ultra 720×720, and the other
clones), on ArkOS, dArkOS, ROCKNIX or a stock image with PortMaster.
Status: **builds; not yet run on a device.**

## Build and install

```sh
deploy/pi/cross/build.sh r36     # aarch64, glibc 2.31, SDL renderer → target/r36/
deploy/r36/package.sh            # → target/r36/opendeck-r36.zip
```

Unzip into the SD card's `ports/` folder (`ports/OpenDeck.sh` and
`ports/opendeck/`), put music in `ports/opendeck/music/` (or `/roms/music`),
and start **OpenDeck** from the Ports menu. `ports/opendeck/log.txt` has the
run's log.

The binary needs glibc ≥ 2.31 (Debian 11 era; `build.sh` prints the exact
floor) and the device's own SDL ≥ 2.0.18 with KMSDRM, which current
PortMaster images have.

## What runs

- The SDL renderer on KMSDRM (no Vulkan on the Mali-G31 images), fullscreen.
- The deck's screen only (`OPENDECK_BARE_SCREEN=1`): the pad is the control
  surface. The 1280×720 CDJ-3000 screen is laid out at the panel's size; on
  the square 720×720 panel the right end of the top row is cut off and the
  top and bottom are empty. A handheld layout is still to do.
- WSOLA time-stretching (the light engine; R3 is too heavy for four
  Cortex-A35 cores).
- DJ Link over Wi-Fi, where the image brings Wi-Fi up.

## Buttons

| button | playing screen | lists (BROWSE, MENU, …) |
|---|---|---|
| A | CUE (held = preview) | load / enter |
| B | PLAY / PAUSE | back |
| X | BROWSE | close BROWSE |
| Y | SYNC | |
| D-pad ▲ / ▼ | tempo ±1 % | cursor |
| D-pad ◀ / ▶ | jog nudge | back / enter |
| L1 / R1 | BEAT JUMP ◀ / ▶ (SELECT held: change the value) | |
| L2 / R2 | memory cue CALL ◀ / ▶ | |
| L3 / R3 | zoom in / out | |
| SELECT | SHIFT while held | |
| START | MENU | |
| SELECT + START | quit | |

The analogue sticks do nothing yet (a stick as the jog wheel is the obvious
next step).
