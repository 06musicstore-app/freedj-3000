# mini7: the mini flagship deck, CDJ-style shell (first iteration)

The 5" ring jog ([jogring mini](../jogring/README.md): a 127 mm ring on
ten MR106 bearings around a fixed hub with the 1.28" display) and the
official Raspberry Pi 7" Touch Display, in a shell built the way a modern
CDJ's is. Body 228 × 312 mm, 48 mm to the control deck, 78 mm at the back
of the screen hood, plus 7 mm feet. Every part fits a **256 × 256 bed**.

![hero](renders/hero.jpg)

| | |
|---|---|
| ![side](renders/side.jpg) | ![back](renders/back.jpg) |
| The contour: rounded nose, flat deck, the hood's bevelled face, its top tilted 9° toward the DJ. The parting line runs low along the side. | USB / Ethernet straight out of the Pi, a panel USB-C, vents in the bottom shell and in the hood. The left grip is the notch under the side. |
| ![under](renders/under.jpg) | ![overlap](renders/overlap.jpg) |
| Underneath: the four feet, the grip, the shell screws in their counterbores, the floor's seam. | The top's skirt coming down 1/4" over the bottom shell's lip. |
| ![cutaway](renders/cutaway.jpg) | ![exploded](renders/exploded.jpg) |
| Cut through the jog: the ring and carrier hanging from the deck on four posts, the Pi under the hood. | |
| ![seam](renders/seam.jpg) | |
| Both seams pulled apart: the tongues on the back halves, the grooves in the front halves. | |

## The shell

**Deep bottom shell.** A tub: a 3 mm floor and walls up to the parting
line (34 mm), then a 2 mm lip set in by the top's skirt. Inside, the wall
thickens to the lip on a 45° chamfer, so it prints floor-down without
support. Everything inside stands on it: the Pi, the screw bosses, the
feet's pads.

**Contoured top shell.** The side profile is drawn once (`profile()`):
an 8 mm round nose, the flat control deck at 48 mm, the screen hood's
bevelled face (178 → 186 mm), and the hood's top tilted 9° (`TILT`) with
the display's glass flush in it. It's swept across the width, cut to the
plan's 12 mm corners, and rounded 4 mm along both sides. The inside is the
same profile offset by 3 mm, so plates and skirt are one thickness.

**The overlap.** The top's skirt comes down over the bottom's lip by
`OVERLAP` (6.35 mm, 1/4"), 0.2 mm clear each side, outsides flush. As on
the CDJ, the parting line sits low on the side and the top hides the lip.

**Screw bosses.** Twelve: the four corners, plus two on each side either
side of each seam.
- **Bottom bosses** stand up from the floor to `Z_MEET` (30 mm), ribbed to
  the wall.
- **Top bosses** hang down to meet them, with an M3 heat-set insert in each
  foot.
- **Screw:** an M3 × 16 socket goes up the bottom boss from below. Its head
  sits in a 6.6 mm counterbore 20 mm up the boss, so the screw is short and
  a driver reaches it.

**Grips.** One under each side, 60 mm long, 196–256 mm from the front (the
balance point is about 156 mm, and the seam bosses are in front of it). Each
is an undercut 16 mm in and 16 mm high, open to the side and below, walled
off inside. With the feet that gives about 23 mm of finger room above the
table.

**Feet.** Four, Ø40 × 7 mm, printed separately (`foot.stl`): TPU for
grip, or PETG with a rubber pad in the 0.8 mm recess underneath. A
spigot locates each foot in a recess in the floor; an M3 × 10 socket goes
up through the foot into an insert in a pad on the floor.

**Seams (for the bed).**
- **Top:** splits at the hood's foot (`Y_SEAM`, 178 mm), where the contour
  already breaks. It uses deck5's seam: a thickened band, a tongue on the
  hood piece, a groove in the deck piece, and a reveal line.
- **Bottom:** splits at 125 mm with the same joint turned over: a band
  thickened to 6.5 mm each side of the seam, a U-shaped tongue on the back
  half running across the floor and up both walls (to 30 mm, under the lip's
  ledge), the groove in the front half, and a reveal line up each side.

The seams are apart, so the top's deck piece spans the bottom's seam and
the bottom's back half spans the top's. The seam bosses clamp both shells
together. Try it dry before gluing.

## The jog: a cutout and four hanging posts

The deck plate *is* the jogring mini's `retainer` (the deck-top stand-in
the rig was built against). params.py loads `jogring/mini.py` and builds
from its numbers:
- the ring's Ø128.2 opening;
- the 45° relief under the plate for the ring's ridge (the lift stop);
- four posts hanging from the plate at r 73, M3 inserts in their feet.

The carrier screws up into the posts from below, and the hub screws up
into the carrier, as on the rig and on the Pioneer. The plate is 3 mm at the
jog, as `assert` checks against the mini, so a change to the mini moves the
deck with it.

The jog's own parts print from the rig: `hardware/cad/jogring/print/mini/`
(ring, carrier, hub, opto brackets).

## The display

The official 7" (192.96 × 110.76 glass), tilted with the hood. As on
deck5/deck7:
- the display drops in from the top, glass flush, onto deck5's
  `screen_frame`;
- M3 screws come up through the frame into the display's holes;
- the frame hangs on four bosses under the hood's top, just past the glass's
  long edges (`SCR_BOSS`, moved in to 101.8 mm to fit a 228 mm body);
- the bosses are blind, so nothing shows on top.

All of it is built in the screen frame `scr()` and turned to the tilt.

## The face

| | |
|---|---|
| PLAY, CUE | Ø26 caps, front left |
| BROWSE, TAG, MENU, BACK | a column of four keys over CUE |
| 8 hot-cue pads | 16 × 12, a row across under the hood, as on the CDJ-3000 |
| Browse encoder | at the right end of the pad row |
| Pitch fader | 100 mm, right of the jog, on deck5's hidden bracket |

The caps, knobs, screen frame and fader bracket are deck5's `caps.py`,
run against this folder's `params.py`. The pads are its key cap at the
pad's size.

## Parts

### Print (`print/`, turned to their print orientation)

| File | Qty | Notes |
|---|---|---|
| `top_front.stl` | 1 | 228 × 178. Top face down. |
| `top_back.stl` | 1 | The hood: its tilted top on the bed. |
| `bottom_front.stl`, `bottom_back.stl` | 1 each | Floor down. |
| `foot.stl` | 4 | TPU, or PETG + a Ø34 rubber pad. |
| `cap_play_cue.stl` | 2 | |
| `cap_key.stl` | 4 | |
| `cap_pad.stl` | 8 | |
| `knob_fader.stl`, `knob_encoder.stl` | 1 each | |
| `screen_frame.stl` | 1 | |
| `fader_bracket.stl` | 1 | |
| jogring `print/mini/*` | | ring, carrier, hub, 2 opto brackets |

### Buy (beyond the jog's)

| Part | Qty | Notes |
|---|---|---|
| Raspberry Pi 5 + Active Cooler | 1 | |
| Raspberry Pi Touch Display (v1), 7" | 1 | ⚠ glass depth, hole pitch, adapter board |
| 100 mm slide pot | 1 | ⚠ as deck5 |
| EC11 encoder, 12 mm tact switches | 1, 14 | the switch board is not drawn yet |
| M3 heat-set inserts (4.6 × 5.7) | 24 | 12 top bosses, 4 screen frame, 2 fader, 4 feet pads, + 4 in the jog posts |
| M3 × 16 socket | 12 | the shells |
| M3 × 10 socket | 8 | 4 feet, 4 screen frame (+ washers) |

## ⚠ Not done / to check

- **Calipers first:** the 7" display (as deck7), the fader, the Pi cooler
  height (`params.py` ⚠ VERIFY).
- **The switch board** under the caps and pads is not drawn. Bosses go in
  once its outline is chosen.
- **Jog touch** (the mini's undecided touch switch) and the **hub
  display's cable** route through the carrier's open middle, not drawn.
- **Audio out**, as deck5.

## Rebuild

```sh
make mini7                         # check every part, export print/ (fails on a clash)
hardware/cad/mini7/render.sh       # assembly GLBs + renders/ (Blender, GPU)
```

- **`params.py`:** every dimension, one place (plus the jogring mini's, loaded).
- **`top_shell.py`, `bottom.py`:** the shells and the feet.
- **`assembly.py`:** the printed parts, the jog's, and stand-ins for the
  bought parts, as `build/mini7*.glb`.
- **`make_print.py`:** the check.
  - Every part must be watertight, one body, and fit the bed.
  - No two parts may overlap.
  - Rays fired down at the top may find no opening that is not on the list.
