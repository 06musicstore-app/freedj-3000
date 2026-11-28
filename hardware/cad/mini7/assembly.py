"""assembly.py — mini7 assembled, plus cutaway and exploded scenes.

    python3 hardware/cad/mini7/assembly.py   ->  build/mini7*.glb

The printed parts come from their modules: the shells here, deck5's
caps.py (caps, knobs, screen frame, fader bracket, run against this
folder's params), and the jogring mini (ring, carrier, hub, sensor
brackets) placed in the deck (its `retainer` is this deck's top, so it is
left out).  The bought parts are stand-ins at their datasheet sizes.
Exports, in metres, Y-up:

  mini7.glb           assembled
  mini7_cutaway.glb   cut on the jog's axis (x = JOG_CX), looking in from +x
  mini7_exploded.glb  layers lifted apart
  mini7_under.glb     upside down (the underside)
  mini7_seam.glb      the two halves of each shell pulled apart at their seams
"""
import os, sys
import numpy as np
import trimesh
from PIL import Image
from trimesh.visual.material import PBRMaterial
from build123d import *
from params import *
import top_shell, bottom
import caps
from top_shell import box, cyl

BUILD = os.path.join(HERE, "build")
DECK5_ASSETS = os.path.join(DECK5, "assets")

MAT = {
    "shell":   ((0.055, 0.058, 0.064, 1), 0.0, 0.55),
    "base":    ((0.10, 0.10, 0.11, 1), 0.0, 0.7),
    "foot":    ((0.03, 0.03, 0.032, 1), 0.0, 0.85),
    "ring":    ((0.045, 0.047, 0.05, 1), 0.0, 0.35),
    "plate":   ((0.25, 0.25, 0.27, 1), 0.0, 0.6),
    "hub":     ((0.16, 0.165, 0.17, 1), 0.0, 0.5),
    "glass":   ((0.6, 0.7, 0.75, 0.25), 0.0, 0.05),
    "cap":     ((0.16, 0.165, 0.17, 1), 0.0, 0.5),
    "pad":     ((0.22, 0.22, 0.24, 1), 0.0, 0.45),
    "play":    ((0.10, 0.45, 0.20, 1), 0.0, 0.4),
    "cue":     ((0.85, 0.42, 0.05, 1), 0.0, 0.4),
    "knob":    ((0.80, 0.80, 0.78, 1), 0.0, 0.45),
    "pcb":     ((0.05, 0.30, 0.15, 1), 0.0, 0.5),
    "black":   ((0.02, 0.02, 0.022, 1), 0.0, 0.4),
    "alu":     ((0.75, 0.76, 0.78, 1), 1.0, 0.3),
    "steel":   ((0.62, 0.63, 0.65, 1), 1.0, 0.25),
    "clamp":   ((0.25, 0.25, 0.27, 1), 0.0, 0.6),
}


def pad_cap():
    """A hot-cue pad: deck5's key cap at the pad's size."""
    k = caps.KEY
    caps.KEY = PAD
    try:
        return caps.key_cap()
    finally:
        caps.KEY = k


def jog_parts():
    """The jogring mini in the deck, without its retainer (this deck's top)."""
    j = jog_world()
    out = []
    for name, solid, key in MINI.assembly():
        if name == "mini/retainer":
            continue
        n = name.replace("mini/", "jog_")
        out.append((n, j * solid, key if key in MAT else "hub"))
    return out


def bought():
    s = []
    x0, y0, z0 = PI_X0, PI_Y0, PI_Z0
    s.append(("pi_board", box(x0, x0 + PI[0], y0, y0 + PI[1], z0, z0 + PI[2]), "pcb"))
    zc = z0 + PI[2]
    s.append(("pi_cooler", box(x0 + 4, x0 + PI[0] - 4, y0 + 12, y0 + 64, zc + 1.5, zc + PI_COOLER_H), "alu"))
    s.append(("pi_fan", cyl(x0 + PI[0] / 2 - 6, y0 + 40, zc + PI_COOLER_H, zc + PI_COOLER_H + 0.5, 30.0), "black"))
    ye = y0 + PI[1] + PI_PORT_OVER
    s.append(("pi_eth", box(x0 + 2, x0 + 18, ye - 21, ye, zc, zc + 13.5), "alu"))
    for xu in (x0 + 21, x0 + 39):
        s.append((f"pi_usb{int(xu)}", box(xu, xu + 14.5, ye - 17.5, ye, zc, zc + PI_PORT_H), "alu"))
    # The display, in the screen frame: glass + metal back, the adapter board under it.
    f = scr()
    ow, oh = SCR_OUT
    s.append(("display", f * box(-ow / 2, ow / 2, -oh / 2, oh / 2, -SCR_T, -0.05), "black"))
    bx, by, bz = SCR_BACK
    s.append(("display_board", f * box(-bx / 2, bx / 2, -by / 2, by / 2, -SCR_T - bz, -SCR_T - 0.05), "pcb"))
    # Fader.
    fx, fl, fh = FADER_BODY
    s.append(("fader", box(FADER_X - fx / 2, FADER_X + fx / 2, FADER_CY - fl / 2, FADER_CY + fl / 2,
                           FADER_Z_TOP - fh, FADER_Z_TOP), "alu"))
    lx, ly, lh = FADER_LEVER
    s.append(("fader_lever", box(FADER_X - lx / 2, FADER_X + lx / 2, FADER_CY - ly / 2, FADER_CY + ly / 2,
                                 FADER_Z_TOP, FADER_Z_TOP + lh), "steel"))
    return s


def printed():
    tf, tb = top_shell.parts()
    bf, bb = bottom.parts()
    s = [("top_front", tf, "shell"), ("top_back", tb, "shell"),
         ("bottom_front", bf, "base"), ("bottom_back", bb, "base")]
    ft = bottom.foot()
    for i, (x, y) in enumerate(feet()):
        s.append((f"foot{i}", Pos(x, y, 0) * ft, "foot"))
    s.append(("cap_play", Pos(*PLAY, H) * caps.big_cap(), "play"))
    s.append(("cap_cue", Pos(*CUE, H) * caps.big_cap(), "cue"))
    k = caps.key_cap()
    for i, (x, y) in enumerate(KEYS):
        s.append((f"cap_key{i}", Pos(x, y, H) * k, "cap"))
    p = pad_cap()
    for i, x in enumerate(PAD_XS):
        s.append((f"cap_pad{i}", Pos(x, PAD_Y, H) * p, "pad"))
    s.append(("knob_fader", Pos(FADER_X, FADER_CY, H) * caps.fader_knob(), "knob"))
    s.append(("knob_encoder", Pos(*ENC, H) * caps.enc_knob(), "cap"))
    s.append(("fader_bracket", Pos(FADER_X, FADER_CY, Z_UNDER) * caps.fader_bracket(), "clamp"))
    s.append(("screen_frame", scr() * Pos(0, 0, SCR_Z_BOT - FRAME_T) * caps.screen_frame(), "clamp"))
    return s + jog_parts()


def screen_face(dz=0.0):
    """The lit display: a textured quad over the active area, on the glass."""
    aw, ah = SCR_AA
    f = scr()
    pts = [(-aw / 2, -ah / 2), (aw / 2, -ah / 2), (aw / 2, ah / 2), (-aw / 2, ah / 2)]
    v = np.array([(f * Pos(x, y, 0.05)).position.to_tuple() for x, y in pts]) + [0, 0, dz]
    m = trimesh.Trimesh(v, [[0, 1, 2], [0, 2, 3]], process=False)
    img = Image.open(os.path.join(DECK5_ASSETS, "screen.png")).convert("RGB")
    mat = PBRMaterial(name="screen", baseColorTexture=img, emissiveTexture=img, emissiveFactor=[1.0, 1.0, 1.0],
                      metallicFactor=0.0, roughnessFactor=0.15)
    m.visual = trimesh.visual.TextureVisuals(uv=np.array([[0, 0], [1, 0], [1, 1], [0, 1]], float), material=mat)
    return m


def mesh(solid, path):
    return top_shell.export(solid, path, tolerance=0.02, angular_tolerance=0.08)


def material(key):
    rgba, metal, rough = MAT[key]
    return PBRMaterial(name=key, baseColorFactor=rgba, metallicFactor=metal, roughnessFactor=rough, doubleSided=True,
                       alphaMode="BLEND" if rgba[3] < 1 else None)


def to_scene(items, extra=()):
    sc = trimesh.Scene()
    for name, m, key in items:
        m = m.copy()
        m.visual = trimesh.visual.TextureVisuals(material=material(key))
        sc.add_geometry(m, geom_name=name)
    for name, m in extra:
        sc.add_geometry(m, geom_name=name)
    sc.apply_transform(np.diag([1e-3, 1e-3, 1e-3, 1.0]))
    sc.apply_transform(trimesh.transformations.rotation_matrix(-np.pi / 2, [1, 0, 0]))
    return sc


EXPLODE = {
    "foot": -40, "bottom_": 0, "pi_": 20, "jog_carrier": 70, "jog_opto": 75, "jog_hub": 85, "jog_b": 72,
    "display": 150, "screen_frame": 120, "fader": 110, "fader_bracket": 100,
    "top_": 140, "cap_": 185, "knob_": 195, "jog_ring": 230, "jog_window": 250, "jog_display": 95, "jog_standoff": 90,
}


def lift(name):
    best = 0
    for k, v in EXPLODE.items():
        if name.startswith(k):
            best = v
    return best


def scene_items():
    tmp = os.path.join(BUILD, "parts")
    os.makedirs(tmp, exist_ok=True)
    items = []
    for name, solid, key in printed() + bought():
        items.append((name, mesh(solid, os.path.join(tmp, f"{name.replace('/', '_')}.stl")), key))
    return items


def main():
    os.makedirs(BUILD, exist_ok=True)
    items = scene_items()
    lo = np.min([m.bounds[0] for _, m, _ in items], axis=0)
    hi = np.max([m.bounds[1] for _, m, _ in items], axis=0)
    print("assembly bbox:", (hi - lo).round(1), "from", lo.round(1))
    assert hi[0] - lo[0] < W + 1 and hi[1] - lo[1] < D + 1, "a part is outside the deck"
    to_scene(items, [("screen_face", screen_face())]).export(os.path.join(BUILD, "mini7.glb"))
    cut = []
    for name, m, key in items:
        if m.bounds[1][0] <= JOG_CX:
            cut.append((name, m, key)); continue
        if m.bounds[0][0] >= JOG_CX:
            continue
        c = m.slice_plane([JOG_CX, 0, 0], [-1, 0, 0], cap=True)
        if len(c.faces):
            cut.append((name, c, key))
    face = screen_face().slice_plane([JOG_CX, 0, 0], [-1, 0, 0])
    to_scene(cut, [("screen_face", face)]).export(os.path.join(BUILD, "mini7_cutaway.glb"))
    ex = []
    for name, m, key in items:
        m = m.copy()
        m.apply_translation([0, 0, lift(name)])
        ex.append((name, m, key))
    to_scene(ex, [("screen_face", screen_face(EXPLODE["display"]))]).export(os.path.join(BUILD, "mini7_exploded.glb"))
    # Upside down, for a look at the underside (feet, grips, screw bores).
    flip = trimesh.transformations.rotation_matrix(np.pi, [0, 1, 0], [W / 2, D / 2, 0])
    up = []
    for name, m, key in items:
        m = m.copy(); m.apply_transform(flip); up.append((name, m, key))
    to_scene(up).export(os.path.join(BUILD, "mini7_under.glb"))
    # The seams: the shells' halves pulled apart along y, the top lifted clear.
    seam = []
    for name, m, key in items:
        if name in ("top_front", "top_back", "bottom_front", "bottom_back"):
            m = m.copy()
            m.apply_translation([0, 70 if name.endswith("back") else 0, 160 if name.startswith("top") else 0])
            seam.append((name, m, key))
    to_scene(seam).export(os.path.join(BUILD, "mini7_seam.glb"))
    print("wrote mini7.glb, mini7_cutaway.glb, mini7_exploded.glb, mini7_under.glb, mini7_seam.glb")


if __name__ == "__main__":
    main()
