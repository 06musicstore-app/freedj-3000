"""make_print.py — build every printed part, check it, export print-ready STLs.

    python3 hardware/cad/mini7/make_print.py     (or: make mini7)

As deck5's.  Each part is exported turned to its print orientation into
print/ and must be watertight, one body, and fit the bed; the assembled
deck (with the jogring mini's parts and the bought parts' stand-ins) must
have no two parts overlapping by more than 1 mm³; and rays fired down at
the top shell must find no opening that is not on the list.  Exits
non-zero on any failure.

The jog's printed parts (ring, carrier, hub, sensor brackets) are the
jogring mini's: print them from hardware/cad/jogring/print/mini/.
"""
import itertools, math, os, sys
import numpy as np
import trimesh
from build123d import *
from params import *
import top_shell, bottom, caps, assembly

PRINT = os.path.join(HERE, "print")
FLIP = Rot(180, 0, 0)                     # top face down
HOOD_DOWN = Rot(180, 0, 0) * Rot(-TILT, 0, 0)   # the hood's tilted top on the bed


def parts():
    """name: (solid, print rotation or None, how many)."""
    tf, tb = top_shell.parts()
    bf, bb = bottom.parts()
    return {
        "top_front": (tf, FLIP, 1), "top_back": (tb, HOOD_DOWN, 1),
        "bottom_front": (bf, None, 1), "bottom_back": (bb, None, 1),
        "foot": (bottom.foot(), None, 4),
        "cap_play_cue": (caps.big_cap(), FLIP, 2), "cap_key": (caps.key_cap(), FLIP, len(KEYS)),
        "cap_pad": (assembly.pad_cap(), FLIP, len(PAD_XS)),
        "knob_fader": (caps.fader_knob(), FLIP, 1), "knob_encoder": (caps.enc_knob(), FLIP, 1),
        "screen_frame": (caps.screen_frame(), None, 1),
        "fader_bracket": (caps.fader_bracket(), FLIP, 1),
    }


def allowed_openings():
    """Every opening meant to go through the top, as (kind, ...) in plan."""
    g = 0.5
    c = math.cos(math.radians(TILT))
    out = [("rect", SCR_CX, SCR_CY, SCR_OUT[0] + 2 * SCR_FIT + g, (SCR_OUT[1] + 2 * SCR_FIT) * c + g),
           ("rect", FADER_X, FADER_CY, FADER_SLOT_W + g, FADER_TRAVEL + FADER_LEVER[1] + 1.0 + g),
           ("circle", JOG_CX, JOG_CY, 2 * JOG_HOLE_R + g),
           ("circle", *ENC, ENC_HOLE + g)]
    out += [("circle", x, y, BIG_CAP_D + CAP_CLR + g) for x, y in (PLAY, CUE)]
    out += [("rect", x, y, KEY[0] + CAP_CLR + g, KEY[1] + CAP_CLR + g) for x, y in KEYS]
    out += [("rect", x, PAD_Y, PAD[0] + CAP_CLR + g, PAD[1] + CAP_CLR + g) for x in PAD_XS]
    return out


def top_openings(ms, step=1.0):
    """Rays down at the top shell: wherever the first hit is below the
    outer surface (top_z), the point must lie in an allowed opening.  The
    rounds at the edges, the hood's front edge and the seam's reveal are
    left out (they are meant to be lower)."""
    xs = np.arange(EDGE_R + 2, W - EDGE_R - 2, step)
    ys = np.arange(NOSE_R + 1, D - BACK_R - 2, step)
    X, Y = np.meshgrid(xs, ys)
    pts = np.c_[X.ravel(), Y.ravel()]
    keep = (np.abs(pts[:, 1] - Y_SEAM) > REVEAL[0] / 2 + 0.6) & (np.abs(pts[:, 1] - POD_Y1) > POD_FRONT_R + 1.0)
    pts = pts[keep]
    ok = np.zeros(len(pts), bool)
    for kind, cx, cy, *dims in allowed_openings():
        if kind == "rect":
            ok |= (np.abs(pts[:, 0] - cx) <= dims[0] / 2) & (np.abs(pts[:, 1] - cy) <= dims[1] / 2)
        else:
            ok |= np.hypot(pts[:, 0] - cx, pts[:, 1] - cy) <= dims[0] / 2
    origins = np.c_[pts, np.full(len(pts), 150.0)]
    dirs = np.tile([0.0, 0.0, -1.0], (len(pts), 1))
    top = trimesh.util.concatenate([ms["top_front"], ms["top_back"]])
    loc, idx, _ = top.ray.intersects_location(origins, dirs, multiple_hits=False)
    zfirst = np.full(len(pts), -np.inf)
    zfirst[idx] = loc[:, 2]
    zskin = np.array([top_z(y) for y in pts[:, 1]])
    open_ = zfirst < zskin - 0.3
    stray = open_ & ~ok
    print(f"top surface: {open_.sum()} open points, {stray.sum()} outside the allowed openings")
    if stray.any():
        for p in pts[stray][:: max(1, stray.sum() // 12)]:
            print(f"  STRAY OPENING at x={p[0]:.1f} y={p[1]:.1f}")
    return int(stray.sum())


def main():
    os.makedirs(PRINT, exist_ok=True)
    bad = []
    for name, (solid, rot, n) in parts().items():
        path = os.path.join(PRINT, f"{name}.stl")
        s = rot * solid if rot is not None else solid
        bb = s.bounding_box()
        s = Pos(-bb.min.X, -bb.min.Y, -bb.min.Z) * s
        m = top_shell.export(s, path)
        ext = m.bounds[1] - m.bounds[0]
        bodies = len(m.split(only_watertight=False))
        fits = ext[0] <= BED[0] and ext[1] <= BED[1]
        ok = m.is_watertight and bodies == 1 and fits
        print(f"{'ok ' if ok else 'BAD'} {name:14s} x{n}  {ext.round(1)}  watertight={m.is_watertight} bodies={bodies} fits={fits}")
        if not ok:
            bad.append(name)

    items = assembly.scene_items()
    ms = {name: m for name, m, _ in items}
    clashes = 0
    for (a, ma), (b, mb) in itertools.combinations(ms.items(), 2):
        lo = np.maximum(ma.bounds[0], mb.bounds[0]); hi = np.minimum(ma.bounds[1], mb.bounds[1])
        if np.any(lo >= hi):
            continue
        v = trimesh.boolean.intersection([ma, mb], engine="manifold").volume
        if v > 1.0:
            clashes += 1
            print(f"CLASH {a} x {b}: {v:.1f} mm3")
    print(f"assembly: {len(ms)} parts, {clashes} clashes")
    stray = top_openings(ms)
    if bad or clashes or stray:
        sys.exit(1)


if __name__ == "__main__":
    main()
