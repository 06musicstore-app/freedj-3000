"""params.py — mini7: the mini flagship deck, single source of truth.

The 5" ring jog (hardware/cad/jogring/mini.py: a 127 mm ring on ten MR106
bearings round a fixed hub with the 1.28" display) and the official 7"
Raspberry Pi Touch Display, in a shell built the way a modern CDJ's is:

- a DEEP BOTTOM SHELL (a tub: floor and walls) that everything inside
  stands in, with finger grips under its left and right sides and four
  large round feet printed as separate parts;
- a CONTOURED TOP SHELL: a rounded nose, the flat control deck, and a
  raised screen hood with the display tilted toward the DJ.  Its skirt
  comes down over a lip on the bottom shell by OVERLAP (1/4"), so the
  parting line sits low on the side, as on the CDJ;
- SCREW BOSSES that stand up from the bottom shell's floor to meet bosses
  hanging from the top shell; an M3 goes up the bottom boss (its head deep
  in a counterbore) into a heat-set insert in the top one;
- the jog's ring through a cutout in the top deck, its carrier screwed up
  to four posts hanging under the top (the jogring mini's `retainer`, which
  stood in for this deck top).

World frame as deck5/deck7: x across (left -> right as you stand at it),
y away from you (front edge y = 0), z up (the bottom shell's underside
z = 0; the feet stand below it).

Printer: a 256 x 256 bed (Bambu X1 / P1 / A1, as deck7).  The top shell
prints in two pieces split at the screen hood's foot (Y_SEAM); the bottom
in two, split elsewhere (Y_BASE_SEAM), so each half of one spans the
other's seam and the screws clamp both.

⚠ VERIFY marks a dimension taken from a datasheet or a guess, not a
caliper.
"""
import math, os, sys
from build123d import Location, Pos, Rot

HERE = os.path.dirname(os.path.abspath(__file__))
JOGRING = os.path.normpath(os.path.join(HERE, "..", "jogring"))
DECK5 = os.path.normpath(os.path.join(HERE, "..", "deck5"))
if DECK5 not in sys.path:
    sys.path.append(DECK5)      # after mini7: deck5's caps.py (caps, knobs, frame, fader bracket)


def _load_mini():
    """jogring/mini.py, with jogring's own params.py (a different module of
    the same name): loaded once, then `params` is this file again."""
    if "mini" in sys.modules:
        return sys.modules["mini"]
    ours = sys.modules.pop("params", None)
    sys.path.insert(0, JOGRING)
    try:
        import mini as m
    finally:
        sys.path.remove(JOGRING)
        sys.modules["jogring_params"] = sys.modules.pop("params")
        if ours is not None:
            sys.modules["params"] = ours
    return m


MINI = _load_mini()
NAME = "mini7"


def place(solid, frm: Location, onto: Location):
    """Snap a part so its mate `frm` (part-local) coincides with world `onto`."""
    return (onto * frm.inverse()) * solid


# ── Printer ──────────────────────────────────────────────────────────────────
BED = (256.0, 256.0)

# ── Outline ──────────────────────────────────────────────────────────────────
W, D = 228.0, 312.0           # outside, plan
R_PLAN = 12.0                 # plan-view corner radius

# ── Top shell: the contour (side profile, y-z) ───────────────────────────────
# Front to back: a rounded nose, the flat control deck at H, the screen
# hood's bevelled front face (POD_Y0 -> POD_Y1), and the hood's top, tilted
# TILT toward the DJ, which the display's glass sits flush in.
PART_Z = 34.0                 # the parting line: the top shell's skirt ends here
OVERLAP = 6.35                # the skirt comes down over the bottom shell's lip by 1/4"
H = 48.0                      # the control deck's top surface
NOSE_R = 8.0                  # the front edge's round
POD_Y0, POD_Y1 = 178.0, 186.0 # the hood's front face, from its foot to its top edge
POD_Z0 = 58.0                 # the hood's top at its front edge
TILT = 9.0                    # the hood's top (and the display), degrees toward the DJ
BACK_R = 6.0                  # the hood's back edge round
POD_FRONT_R = 2.5             # the hood's top front edge round
EDGE_R = 4.0                  # the round along the top of both sides
TOP_T = 3.0                   # the top shell's plates
TOP_WALL = TOP_T              # its skirt (the inside is the outside's profile offset by TOP_T)
Z_UNDER = H - TOP_T


def pod_z(y):
    """The hood's top surface at y (y >= POD_Y1)."""
    return POD_Z0 + (y - POD_Y1) * math.tan(math.radians(TILT))


def top_z(y):
    """The top shell's outer surface over the middle of the deck at y."""
    if y < NOSE_R:
        return H - NOSE_R + math.sqrt(max(NOSE_R ** 2 - (NOSE_R - y) ** 2, 0.0))
    if y <= POD_Y0:
        return H
    if y <= POD_Y1:
        return H + (POD_Z0 - H) * (y - POD_Y0) / (POD_Y1 - POD_Y0)
    return pod_z(y)


# ── Bottom shell ─────────────────────────────────────────────────────────────
BASE_T = 3.0                  # floor
BWALL = 3.0                   # walls, below the lip
LIP_GAP = 0.2                 # between the lip and the top's skirt, per side
LIP_T = 2.0                   # the lip's thickness
LIP_IN = TOP_WALL + LIP_GAP   # the lip's outer face, inset from the outline
LIP_Z1 = PART_Z + OVERLAP     # the lip's top

# Seams (each shell in two pieces for the bed; the seams are apart, so the
# shells clamp each other).
Y_SEAM = POD_Y0               # top: at the hood's foot, where the contour already breaks
Y_BASE_SEAM = 125.0           # bottom
BASE_TONGUE_Z1 = 30.0         # the bottom seam's tongue legs stop under the lip's ledge
BAND_HALF, BAND_T = 8.0, 6.5  # the top seam's thickened band (as deck5)
TONGUE, TONGUE_L, FIT = (2.0, 4.0), 4.0, 0.15
TONGUE_Z0 = LIP_Z1 + 1.0      # the tongue's legs stop over the bottom shell's lip
REVEAL = (1.2, 0.8)

# ── Screw bosses: bottom boss up to the top boss, M3 into an insert ──────────
# The top's bosses hang from its plates down to Z_MEET with an M3 heat-set
# insert in their feet; the bottom's stand from the floor up to Z_MEET.  An
# M3 x 16 socket goes up the bottom boss from below: its head sits deep in
# a counterbore (CB_TOP), so the screw is short and a driver reaches it.
Z_MEET = 30.0
BOSS_TOP_D, BOSS_BOT_D = 9.0, 10.5
INSERT_D, INSERT_L = 4.6, 7.0 # M3 insert (4.6 x 5.7) bore
M3_CLR, M3_CSK = 3.4, 6.6
CB_D = 6.6                    # counterbore for the socket head (5.5) and a driver
CB_TOP = Z_MEET - 10.0        # the head's seat: an M3 x 16 reaches 6 into the insert
SCREW = "M3 x 16 socket"
RIB_T = 2.0                   # ribs from the bottom bosses to the wall
E = 12.0                      # corner bosses sit on the plan corners' centres
SIDE_E = 11.0                 # side bosses: clear of the bottom shell's lip (inset LIP_IN..LIP_IN + LIP_T)


def shell_screws():
    """Where the shells screw together: the four corners, and either side of
    both seams on each side."""
    pts = [(E, E), (W - E, E), (E, D - E), (W - E, D - E)]
    for y in (Y_BASE_SEAM - 10.0, Y_BASE_SEAM + 10.0, Y_SEAM - 10.0, Y_SEAM + 10.0):
        pts += [(SIDE_E, y), (W - SIDE_E, y)]
    return pts


# ── Grips: an undercut under each side to get the fingers under the deck ─────
GRIP_Y = (196.0, 256.0)       # along the side (behind the top seam, clear of the bosses)
GRIP_DEPTH = 16.0             # how far in under the deck
GRIP_H = 16.0                 # the finger room's height
GRIP_R = 6.0                  # its corners
GRIP_WALL = 2.0

# ── Feet: large round feet, printed separately (TPU, or PETG with a pad) ─────
FOOT_D, FOOT_H = 40.0, 7.0
FOOT_SPIGOT = (16.0, 1.5)     # a spigot on the foot into a recess in the floor: diameter, height
FOOT_INSET = 32.0
FOOT_PAD = (34.0, 0.8)        # an optional rubber pad's recess on the foot's underside


def feet():
    i = FOOT_INSET
    return [(i, i), (W - i, i), (i, D - i), (W - i, D - i)]


# ── Jog: the jogring mini, through a cutout in the deck top ─────────────────
# The mini's frame: z = 0 under its carrier; its `retainer` (the deck top's
# stand-in) is the plate from RET_Z0 to RET_Z1.  Here that plate is the
# control deck, so the mini sits at z + JOG_DZ.
JOG_CX, JOG_CY = 114.0, 84.0
JOG_DZ = H - MINI.RET_Z1
assert abs(MINI.RET_T - TOP_T) < 1e-6, "the mini's retainer is the deck's plate: same thickness"
JOG_HOLE_R = MINI.WALL[1] + 0.6       # the ring's opening (as the retainer)
JOG_KEEP_R = MINI.POST_R + MINI.POST_D / 2 + 2.0   # keep other parts out of this, under the deck


def jog_world():
    """The mini's frame in the world."""
    return Pos(JOG_CX, JOG_CY, JOG_DZ)


# ── Display: Raspberry Pi Touch Display (v1), 7", 800 x 480 ⚠ VERIFY ─────────
# As deck7 (the published drawing), tilted with the hood's top.  Dropped in
# from above, glass flush, onto a printed frame (deck5's caps.screen_frame);
# M3 come up through the frame into the display's own holes, and the frame
# hangs on four bosses under the hood's top, beside the glass's long edges.
# Everything for the display is built in the screen frame `scr()` (origin
# at the glass's top centre, z out of the glass) and turned into place.
SCR_OUT = (192.96, 110.76)
SCR_AA = (154.08, 85.92)
SCR_T = 7.0                   # glass top to the metal frame's back ⚠
SCR_HOLES = (126.2, 65.65)    # M3 in the display's metal frame ⚠
SCR_BACK = (100.0, 62.0, 13.0)    # adapter board + standoffs under it: x, y, depth ⚠
SCR_FIT = 0.3
SCR_S0 = 6.0                  # the glass's front edge, up the hood's top from its front edge
SCR_CX = W / 2
SCR_S = SCR_S0 + SCR_OUT[1] / 2   # the glass's centre, up the slope
SCR_CY = POD_Y1 + SCR_S * math.cos(math.radians(TILT))
SCR_CZ = POD_Z0 + SCR_S * math.sin(math.radians(TILT))
SCR_BOSS = (101.8, 40.0)      # frame bosses (screen frame), just past the glass's long edges
SKIN = 1.5
FRAME_T = 3.0
FRAME_BOSS_Z0 = -SCR_T - FRAME_T + 0.3   # screen frame z
INSERT_DEPTH = 6.0
FRAME_RING = 9.0
M25_CLR = 3.4                 # caps.screen_frame's display-screw hole: M3 on the 7" (name from deck5)
SCR_Z_TOP, SCR_Z_BOT = 0.0, -SCR_T       # screen frame z


def scr():
    """The screen frame in the world."""
    return Pos(SCR_CX, SCR_CY, SCR_CZ) * Rot(TILT, 0, 0)


# ── Raspberry Pi 5 + Active Cooler, on the floor under the hood ─────────────
PI = (56.0, 85.0, 1.6)
PI_HOLES = (49.0, 58.0)
PI_INSET = 3.5
PI_STANDOFF = 6.0
PI_COOLER_H = 14.0            # ⚠ VERIFY
PI_PORT_H = 16.0
PI_PORT_OVER = 2.5
PI_X0 = W / 2 - PI[0] / 2
PI_Y0 = D - BWALL - PI_PORT_OVER - 0.3 - PI[1]   # USB / Ethernet out of the back wall
PI_Z0 = BASE_T + PI_STANDOFF


def pi_holes():
    xs = (PI_X0 + PI_INSET, PI_X0 + PI_INSET + PI_HOLES[0])
    ys = (PI_Y0 + PI_INSET, PI_Y0 + PI_INSET + PI_HOLES[1])
    return [(x, y) for x in xs for y in ys]


# ── Pitch fader: 100 mm travel (as deck5) ⚠ VERIFY ───────────────────────────
FADER_TRAVEL = 100.0
FADER_X, FADER_CY = 200.0, JOG_CY
FADER_BODY = (9.0, 128.0, 8.0)
FADER_PITCH = 120.0
FADER_SLOT_W = 3.0
FADER_LEVER = (1.6, 5.0, 12.0)
FADER_BRACKET_T = 2.5
FADER_EAR = (15.0, 11.5, 6.0)
FADER_BOSS_Y = FADER_BODY[1] / 2 + 6.0
FADER_BOSS_H = 5.7
FADER_Z_TOP = Z_UNDER - FADER_BRACKET_T
BOSS_D = 9.0                  # caps.fader_bracket clears its ears over these

# ── Controls on the deck ─────────────────────────────────────────────────────
PLAY = (30.0, 30.0)
CUE = (30.0, 64.0)
BIG_CAP_D = 26.0
CAP_CLR = 0.5
KEY = (14.0, 10.0)            # BROWSE TAG MENU BACK, a column over CUE
KEYS = [(26.0, y) for y in (98.0, 116.0, 134.0, 152.0)]
PAD = (16.0, 12.0)            # eight hot cues across under the hood, as on the CDJ-3000
PAD_PITCH = 21.0              # a cap's flange is PAD + CAP_CLR + 2 x 2.0 = 20.5 across
PAD_Y = 168.0
PAD_CX = 108.0                # left of the jog's centre, so the encoder fits at the row's end
PAD_XS = [PAD_CX + PAD_PITCH * (i - 3.5) for i in range(8)]
ENC = (204.0, PAD_Y)          # browse encoder (EC11), at the end of the pad row
ENC_HOLE = 7.2
GUIDE_L = 8.0
GUIDE_WALL = 2.0
