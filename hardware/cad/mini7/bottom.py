"""bottom.py — the deep bottom shell (two halves) and the feet.

    python3 hardware/cad/mini7/bottom.py  ->  build/bottom_front.stl, build/bottom_back.stl, build/foot.stl

A tub: the floor and walls up to the parting line (PART_Z), then a lip,
inset by the top shell's skirt, that the skirt comes down over by OVERLAP.
The wall thickens to the lip on a 45° chamfer inside, so it prints without
support.  Inside:

- the screw bosses, standing from the floor to Z_MEET (where the top's
  bosses come down to), ribbed to the wall; an M3 goes up each from below,
  its head deep in a counterbore;
- the Pi 5's standoffs under the screen hood, its ports out of the back
  wall, intake vents in the floor under its cooler;
- a pad over each foot with an M3 insert, the foot's spigot in a recess
  under it.

Each side has a grip: an undercut under the side wall, open to the side
and below, closed off inside, for the fingers to get under the deck.

The two halves meet at Y_BASE_SEAM (the top's seam is at Y_SEAM, so each
shell's halves are clamped by the other) with the big decks' joint, turned
over: a band thickened to BAND_T each side of the seam, a U-shaped tongue on
the back half running across the floor and up both walls, the matching
groove in the front half, and a reveal line up the outside of each wall.

Print the halves floor down, the feet top down (spigot up).
"""
import os
from build123d import *
from params import *
from top_shell import box, cyl, rrect, export, OVS

LEDGE = LIP_IN + LIP_T - BWALL       # the wall thickens by this to carry the lip


def u_profile(a, b, y0, y1, z1):
    """A U across the seam, open at the top: between insets a and b from the
    outside (the floor + both walls), from y0 to y1, up to z1."""
    return box(a, W - a, y0, y1, a, z1) - box(b, W - b, y0 - OVS, y1 + OVS, b, z1 + OVS)


def grip(side):
    """The finger room under one side (side -1 left, +1 right): a rounded
    slot in y-z, swept in from the side wall."""
    y0, y1 = GRIP_Y
    zc = (GRIP_H - GRIP_R) / 2       # the bottom corners fall below the floor: open there
    with BuildSketch(Plane.YZ) as sk:                # sketch-local (u, v) = (y, z)
        with Locations(((y0 + y1) / 2, zc)):
            RectangleRounded(y1 - y0, GRIP_H + GRIP_R, GRIP_R)
    slot = extrude(sk.sketch, amount=GRIP_DEPTH + OVS)
    with BuildSketch(Plane.YZ) as sk2:
        with Locations(((y0 + y1) / 2, zc)):
            RectangleRounded(y1 - y0 + 2 * GRIP_WALL, GRIP_H + GRIP_R + 2 * GRIP_WALL, GRIP_R + GRIP_WALL)
    walls = extrude(sk2.sketch, amount=GRIP_DEPTH + GRIP_WALL + OVS)
    if side < 0:
        return Pos(-OVS, 0, 0) * slot, Pos(-OVS, 0, 0) * walls
    return mirror(Pos(-OVS, 0, 0) * slot, Plane.YZ.offset(W / 2)), mirror(Pos(-OVS, 0, 0) * walls, Plane.YZ.offset(W / 2))


def outside():
    o = rrect(0, 0, PART_Z)
    return fillet(o.edges().group_by(Axis.Z)[0], 2.0)


def whole():
    o = outside()
    body = o - rrect(BWALL, BASE_T, PART_Z + OVS)
    adds, cuts = [], []
    # The lip, and the wall thickening up to it on a 45° chamfer.
    adds.append(rrect(LIP_IN, PART_Z - OVS, LIP_Z1) - rrect(LIP_IN + LIP_T, PART_Z - 2 * OVS, LIP_Z1 + OVS))
    z0 = PART_Z - LEDGE - 1.0
    chamfer = Pos(W / 2, D / 2, z0) * extrude(RectangleRounded(W - 2 * BWALL, D - 2 * BWALL, R_PLAN - BWALL), LEDGE, taper=45)
    adds.append(rrect(BWALL - 0.3, z0, PART_Z) - chamfer - rrect(LIP_IN + LIP_T, z0 + LEDGE - 0.01, PART_Z + OVS))
    # Screw bosses, floor to Z_MEET, ribbed to the nearest walls.
    for x, y in shell_screws():
        adds.append(cyl(x, y, BASE_T - 0.5, Z_MEET, BOSS_BOT_D))
        zr = (BASE_T - 0.5, Z_MEET - 3.0)
        wx = 0.0 if x < W / 2 else W
        adds.append(box(min(x, wx), max(x, wx), y - RIB_T / 2, y + RIB_T / 2, *zr) & o)
        if y < 20 or y > D - 20:
            wy = 0.0 if y < D / 2 else D
            adds.append(box(x - RIB_T / 2, x + RIB_T / 2, min(y, wy), max(y, wy), *zr) & o)
        cuts.append(cyl(x, y, -OVS, Z_MEET + OVS, M3_CLR))
        cuts.append(cyl(x, y, -OVS, CB_TOP, CB_D))
    # The feet: a pad over each with an M3 insert, pressed in from below
    # after the spigot's recess.
    for x, y in feet():
        rec = FOOT_SPIGOT[1] + 0.3
        adds.append(cyl(x, y, BASE_T - 0.5, rec + INSERT_DEPTH + SKIN, 9.0))
        cuts.append(cyl(x, y, -OVS, rec, FOOT_SPIGOT[0] + 0.4))
        cuts.append(cyl(x, y, rec - OVS, rec + INSERT_DEPTH, INSERT_D))
    # The Pi: standoffs (M2.5 self-tapping), intake vents under its cooler.
    for x, y in pi_holes():
        adds.append(cyl(x, y, BASE_T - 0.5, BASE_T + PI_STANDOFF, 6.0))
        cuts.append(cyl(x, y, 0.6, BASE_T + PI_STANDOFF + OVS, 2.2))
    for i in range(7):
        x = PI_X0 + 8.0 + i * 6.7
        cuts.append(box(x - 1.25, x + 1.25, PI_Y0 + 14.0, PI_Y0 + 52.0, -OVS, BASE_T + OVS))
    # Back wall: the Pi's USB / Ethernet window, a panel USB-C, vents.
    yb0, yb1 = D - BWALL - OVS, D + OVS
    cuts.append(box(PI_X0 + 1.0, PI_X0 + PI[0] - 1.0, yb0, yb1, PI_Z0 + PI[2] - 1.0, PI_Z0 + PI[2] + PI_PORT_H + 2.0))
    ux = 52.0
    cuts.append(box(ux - 5.0, ux + 5.0, yb0, yb1, 18.0 - 2.2, 18.0 + 2.2))
    for x in (ux - 9.0, ux + 9.0):
        cuts.append(Pos(x, D - BWALL / 2, 18.0) * Rot(90, 0, 0) * Cylinder(1.1, BWALL + 2 * OVS))
    for i in range(6):
        x = 160.0 + i * 6.0
        cuts.append(box(x - 1.25, x + 1.25, yb0, yb1, 10.0, 28.0))
    # Grips.
    for side in (-1, 1):
        slot, walls = grip(side)
        adds.append(walls & o)
        cuts.append(slot)
    # Seam band: floor and walls thickened to BAND_T for BAND_HALF each side,
    # up to where the lip's ledge begins.
    y0, y1 = Y_BASE_SEAM - BAND_HALF, Y_BASE_SEAM + BAND_HALF
    adds.append((o & box(-OVS, W + OVS, y0, y1, -OVS, BASE_TONGUE_Z1 + 1.0))
                - box(BAND_T, W - BAND_T, y0 - OVS, y1 + OVS, BAND_T, PART_Z))
    # Reveal line up the outside of each wall.
    rw, rd = REVEAL
    for xa, xb in ((-OVS, rd), (W - rd, W + OVS)):
        cuts.append(box(xa, xb, Y_BASE_SEAM - rw / 2, Y_BASE_SEAM + rw / 2, -OVS, PART_Z + OVS))
    body = body.fuse(*adds)
    return body.cut(*cuts)


def split(solid):
    """(front, back): split at the seam, tongue on the back, groove in the front."""
    front = solid & box(-OVS, W + OVS, -OVS, Y_BASE_SEAM, -OVS, 200)
    back = solid & box(-OVS, W + OVS, Y_BASE_SEAM, D + OVS, -OVS, 200)
    a, b = TONGUE
    tongue = u_profile(a, b, Y_BASE_SEAM - TONGUE_L, Y_BASE_SEAM + 1.0, BASE_TONGUE_Z1)
    groove = u_profile(a - FIT, b + FIT, Y_BASE_SEAM - TONGUE_L - FIT, Y_BASE_SEAM + OVS, BASE_TONGUE_Z1 + FIT)
    return front.cut(groove), back.fuse(tongue)


def foot():
    """A foot (local frame: z = 0 against the shell's underside, the foot
    below).  An M3 x 10 socket up through it into the pad's insert; its
    spigot locates in the floor's recess.  TPU prints it grippy; in PETG,
    stick a rubber pad in the recess underneath."""
    d, h = FOOT_D, FOOT_H
    f = cyl(0, 0, -h, 0, d)
    f = chamfer(f.edges().group_by(Axis.Z)[0], 1.5)
    f = chamfer(f.edges().group_by(Axis.Z)[-1], 0.6)
    f += cyl(0, 0, -0.1, FOOT_SPIGOT[1], FOOT_SPIGOT[0])
    f -= cyl(0, 0, -h - OVS, FOOT_SPIGOT[1] + OVS, M3_CLR)
    f -= cyl(0, 0, -h - OVS, -3.0, CB_D)                       # the head's counterbore
    f -= cyl(0, 0, -h - OVS, -h + FOOT_PAD[1], FOOT_PAD[0])    # the pad's recess
    return f


_cache = {}
def parts():
    if not _cache:
        _cache["front"], _cache["back"] = split(whole())
    return _cache["front"], _cache["back"]


if __name__ == "__main__":
    import time
    t0 = time.time()
    os.makedirs(os.path.join(HERE, "build"), exist_ok=True)
    for name, s in zip(("bottom_front", "bottom_back", "foot"), (*parts(), foot())):
        m = export(s, os.path.join(HERE, "build", f"{name}.stl"))
        ext = (m.bounds[1] - m.bounds[0]).round(1)
        print(f"{name}: {ext} bodies: {len(m.split(only_watertight=False))} watertight: {m.is_watertight}")
    print(f"{time.time() - t0:.1f} s")
