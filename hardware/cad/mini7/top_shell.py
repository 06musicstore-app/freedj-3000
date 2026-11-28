"""top_shell.py — the contoured top shell, printed as two pieces.

    python3 hardware/cad/mini7/top_shell.py  ->  build/top_front.stl, build/top_back.stl

The outside is the side profile (rounded nose, flat control deck, the screen
hood's bevelled face and its tilted top) swept across the width and cut to
the rounded plan, with a round along the top of both sides.  The inside is
the same profile offset in by TOP_T, so plates and skirt are one thickness.
The skirt stops at PART_Z, where it comes down over the bottom shell's lip.

Under it: the bosses the bottom shell's screws come up into (an M3 insert
in each foot), the jog's four hanging posts, the screen frame's bosses,
the fader bracket's bosses, and the caps' guide sleeves.  Nothing screws in
from the top.

The whole shell is built as one solid, then split at Y_SEAM (the hood's
foot) with deck5's seam: a thickened band, a tongue on the back piece, a
groove in the front one, a reveal line outside.  The front piece prints
top face down; the back piece with the hood's tilted top on the bed
(make_print.py turns both).
"""
import math, os
from build123d import *
from params import *

OVS = 1.0   # boolean overshoot
M = MINI


def box(x0, x1, y0, y1, z0, z1):
    return Pos((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2) * Box(x1 - x0, y1 - y0, z1 - z0)


def cyl(x, y, z0, z1, d):
    return Pos(x, y, (z0 + z1) / 2) * Cylinder(d / 2, z1 - z0)


def export(solid, path, **kw):
    """export_stl, then drop zero-volume slivers the tessellator leaves where
    rounds meet (they would count as bodies); anything with volume stays."""
    import trimesh
    export_stl(solid, path, **kw)
    m = trimesh.load(path)
    bodies = m.split(only_watertight=False)
    if len(bodies) > 1:
        real = [b for b in bodies if abs(b.volume) > 1e-3 or len(b.faces) > 64]
        if len(real) < len(bodies):
            trimesh.util.concatenate(real).export(path)
            m = trimesh.load(path)
    return m


def rrect(inset, z0, z1, w=W, d=D, r=R_PLAN):
    """The plan outline inset by `inset`, as a prism from z0 to z1."""
    w, d, r = w - 2 * inset, d - 2 * inset, max(r - inset, 0.5)
    return Pos(W / 2, D / 2, z0) * extrude(RectangleRounded(w, d, r), z1 - z0)


def profile():
    """The side profile (y, z) as a face on the YZ plane: the nose, the hood's
    top front edge and its back edge rounded in 2D (robust, where 3D fillets
    across the width and then along the sides fail where they meet)."""
    zb = pod_z(D)
    pts = [(0, PART_Z), (0, H), (POD_Y0, H), (POD_Y1, POD_Z0), (D, zb), (D, PART_Z)]
    with BuildSketch(Plane.YZ) as sk:
        Polygon(*pts, align=None)
        for (y, z), r in (((0, H), NOSE_R), ((POD_Y1, POD_Z0), POD_FRONT_R), ((D, zb), BACK_R)):
            v = [p for p in sk.vertices() if abs(p.X - y) < 1e-6 and abs(p.Y - z) < 1e-6]   # sketch-local (u, v) = (y, z)
            assert len(v) == 1, (y, z)
            fillet(v, r)
    return sk.sketch


def side_edges(o):
    """The top surfaces' boundary along both sides and round the plan
    corners: every edge above the skirt that is not across the width or a
    vertical seam of the corners."""
    def vertical(e):
        a, b = e.start_point(), e.end_point()
        return abs(a.Z - b.Z) > 0.5 and abs(a.X - b.X) < 1e-3 and abs(a.Y - b.Y) < 1e-3
    return [e for e in o.edges() if e.center().Z > PART_Z + 0.5
            and abs(e.end_point().X - e.start_point().X) < W / 2 and not vertical(e)]


_outer = {}
def outer():
    """The shell's outside, solid."""
    if "o" not in _outer:
        o = extrude(profile(), amount=W) & rrect(0, PART_Z - 1, 200)
        o = o & Pos(0, 0, PART_Z) * box(-OVS, W + OVS, -OVS, D + OVS, 0, 200)
        _outer["o"] = fillet(side_edges(o), EDGE_R)
    return _outer["o"]


def inner():
    """The hollow: the profile offset in by TOP_T, open at the bottom."""
    f = offset(profile(), amount=-TOP_T)
    i = Pos(TOP_WALL, 0, 0) * extrude(f, amount=W - 2 * TOP_WALL)
    i = i & rrect(TOP_WALL, PART_Z - 2 * OVS, 200)
    i += rrect(TOP_WALL, PART_Z - 2 * OVS, PART_Z + TOP_T + 0.5)
    return i


def u_profile(a, b, y0, y1, z0):
    """A U across the seam: between insets a and b from the outside (top +
    both walls), open at the bottom, from y0 to y1 (the deck's flat top)."""
    return box(a, W - a, y0, y1, z0, H - a) - box(b, W - b, y0 - OVS, y1 + OVS, z0 - OVS, H - b)


def jog_features():
    """The ring's opening and the ridge's relief in the deck plate, and the
    four posts the carrier screws up into (the mini's retainer)."""
    j = jog_world()
    ra = M.RIDGE_R + 0.3
    relief = M.revolve_rz([(M.WALL[0] - 5, M.FL_Z1 - 2), (ra + 2, M.FL_Z1 - 2),
                           (ra - (M.RET_Z1 + 2 - M.FL_Z1), M.RET_Z1 + 2), (M.WALL[0] - 5, M.RET_Z1 + 2)])
    cuts = [j * relief, cyl(JOG_CX, JOG_CY, Z_UNDER - OVS, H + OVS, 2 * JOG_HOLE_R)]
    adds = []
    for a in M.POSTS:
        x, y = M.polar(M.POST_R, a)
        adds.append(j * cyl(x, y, M.CT, M.RET_Z0 + 0.5, M.POST_D))
        cuts.append(j * cyl(x, y, M.CT - OVS, M.CT + M.INSERT[1], M.INSERT[0]))
    return adds, cuts


def screen_features():
    """The display's opening in the hood's top and the screen frame's bosses
    (screen frame: z = 0 on the glass's top)."""
    f = scr()
    ow, oh = SCR_OUT[0] + 2 * SCR_FIT, SCR_OUT[1] + 2 * SCR_FIT
    cuts = [f * box(-ow / 2, ow / 2, -oh / 2, oh / 2, -SCR_T - OVS, 30.0)]
    adds = []
    assert FRAME_BOSS_Z0 + INSERT_DEPTH <= -SKIN, "a screen frame insert would break through the hood"
    for sx in (-1, 1):
        for sy in (-1, 1):
            x, y = sx * SCR_BOSS[0], sy * SCR_BOSS[1]
            adds.append(f * cyl(x, y, FRAME_BOSS_Z0, -1.0, 8.0))   # into the hood's plate, not through it
            cuts.append(f * cyl(x, y, FRAME_BOSS_Z0 - OVS, FRAME_BOSS_Z0 + INSERT_DEPTH, INSERT_D))
    return adds, cuts


def whole():
    o = outer()
    body = o - inner()
    adds, cuts = [], []
    # Seam band: thickened to BAND_T for BAND_HALF each side, above the lip.
    band = (o & box(-OVS, W + OVS, Y_SEAM - BAND_HALF, Y_SEAM + BAND_HALF, 0, 200)) \
        - box(BAND_T, W - BAND_T, Y_SEAM - BAND_HALF - OVS, Y_SEAM + BAND_HALF + OVS, PART_Z - OVS, H - BAND_T) \
        - box(TOP_WALL, W - TOP_WALL, Y_SEAM - BAND_HALF - OVS, Y_SEAM + BAND_HALF + OVS, PART_Z - OVS, LIP_Z1 + 0.5)
    adds.append(band)
    # Bosses for the bottom shell's screws, from Z_MEET up into the shell.
    for x, y in shell_screws():
        adds.append(cyl(x, y, Z_MEET, PART_Z + 1.0, BOSS_TOP_D) + (cyl(x, y, PART_Z, 200, BOSS_TOP_D) & o))
        cuts.append(cyl(x, y, Z_MEET - OVS, Z_MEET + INSERT_L, INSERT_D))
    # Jog.
    a, c = jog_features(); adds += a; cuts += c
    # Display.
    a, c = screen_features(); adds += a; cuts += c
    # Fader bracket bosses (blind), slot, inserts.
    for sy in (-1, 1):
        adds.append(cyl(FADER_X, FADER_CY + sy * FADER_BOSS_Y, Z_UNDER - FADER_BOSS_H, Z_UNDER + 1.0, BOSS_D))
        cuts.append(cyl(FADER_X, FADER_CY + sy * FADER_BOSS_Y, Z_UNDER - FADER_BOSS_H - OVS, Z_UNDER + 0.3, INSERT_D))
    assert Z_UNDER + 0.3 <= H - SKIN, "fader insert would break through the top"
    slot = FADER_TRAVEL + FADER_LEVER[1] + 1.0
    cuts.append(box(FADER_X - FADER_SLOT_W / 2, FADER_X + FADER_SLOT_W / 2,
                    FADER_CY - slot / 2, FADER_CY + slot / 2, Z_UNDER - OVS, H + OVS))
    # Caps: guide sleeves under the deck, holes through.
    for x, y in (PLAY, CUE):
        adds.append(cyl(x, y, Z_UNDER - GUIDE_L, Z_UNDER + 1.0, BIG_CAP_D + CAP_CLR + 2 * GUIDE_WALL))
        cuts.append(cyl(x, y, Z_UNDER - GUIDE_L - OVS, H + OVS, BIG_CAP_D + CAP_CLR))
    for (kx, ky), pts in ((KEY, KEYS), (PAD, [(x, PAD_Y) for x in PAD_XS])):
        for x, y in pts:
            gx, gy = kx + CAP_CLR + 2 * GUIDE_WALL, ky + CAP_CLR + 2 * GUIDE_WALL
            adds.append(box(x - gx / 2, x + gx / 2, y - gy / 2, y + gy / 2, Z_UNDER - GUIDE_L, Z_UNDER + 1.0))
            hx, hy = kx + CAP_CLR, ky + CAP_CLR
            cuts.append(box(x - hx / 2, x + hx / 2, y - hy / 2, y + hy / 2, Z_UNDER - GUIDE_L - OVS, H + OVS))
    cuts.append(cyl(*ENC, Z_UNDER - OVS, H + OVS, ENC_HOLE))
    # Vents in the hood's back face, over the Pi.
    for i in range(10):
        x = W / 2 + (i - 4.5) * 7.0
        cuts.append(box(x - 1.5, x + 1.5, D - TOP_WALL - OVS, D + OVS, LIP_Z1 + 4.0, LIP_Z1 + 22.0))
    # Reveal line round the outside at the seam (top, and the sides above the lip).
    rw, rd = REVEAL
    y0, y1 = Y_SEAM - rw / 2, Y_SEAM + rw / 2
    cuts.append(box(-OVS, W + OVS, y0, y1, H - rd, H + OVS))
    cuts.append(box(-OVS, rd, y0, y1, PART_Z - OVS, H + OVS))
    cuts.append(box(W - rd, W + OVS, y0, y1, PART_Z - OVS, H + OVS))
    body = body.fuse(*adds)
    return body.cut(*cuts)


def split(solid):
    """(front, back): split at the seam, tongue on the back, groove in the front."""
    front = solid & box(-OVS, W + OVS, -OVS, Y_SEAM, -OVS, 200)
    back = solid & box(-OVS, W + OVS, Y_SEAM, D + OVS, -OVS, 200)
    a, b = TONGUE
    tongue = u_profile(a, b, Y_SEAM - TONGUE_L, Y_SEAM + 1.0, TONGUE_Z0)
    groove = u_profile(a - FIT, b + FIT, Y_SEAM - TONGUE_L - FIT, Y_SEAM + OVS, TONGUE_Z0 - FIT)
    return front.cut(groove), back.fuse(tongue)


_cache = {}
def parts():
    if not _cache:
        _cache["front"], _cache["back"] = split(whole())
    return _cache["front"], _cache["back"]


if __name__ == "__main__":
    import time, trimesh
    t0 = time.time()
    os.makedirs(os.path.join(HERE, "build"), exist_ok=True)
    for name, s in zip(("top_front", "top_back"), parts()):
        out = os.path.join(HERE, "build", f"{name}.stl")
        m = export(s, out)
        ext = (m.bounds[1] - m.bounds[0]).round(1)
        print(f"{name}: {ext} bodies: {len(m.split(only_watertight=False))} watertight: {m.is_watertight}")
    print(f"{time.time() - t0:.1f} s")
