"""Regenerate the Stone Guardian. Run after cargo build --release --locked --bin vre.

The gem placement and gold inlays follow the front surface of VRE's actual
sculpted skull. Only this regeneration script needs an intermediate export.
All measurements are in metres. Mirrored ornaments sample the same half-skull.
"""

import json
import math
import os
import struct
import subprocess
from functools import cache
from math import cos, pi, sin
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]


def skull_triangles(skull):
    """Read the unindexed triangle list from a single-part VRE export."""
    with TemporaryDirectory() as work:
        source = Path(work) / "skull.json"
        glb = Path(work) / "skull.glb"
        source.write_text(json.dumps(skull), encoding="utf-8")
        binary = os.environ.get("VRE_BIN", ROOT / "target/release/vre")
        subprocess.run(
            [binary, "export", source, glb],
            cwd=ROOT,
            check=True,
            stdout=subprocess.DEVNULL,
        )
        data = glb.read_bytes()
    size = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + size])
    primitive = doc["meshes"][0]["primitives"][0]
    assert "indices" not in primitive
    a = doc["accessors"][primitive["attributes"]["POSITION"]]
    b = doc["bufferViews"][a["bufferView"]]
    offset = 28 + size + b.get("byteOffset", 0) + a.get("byteOffset", 0)
    vertices = (
        struct.unpack_from("<fff", data, offset + i * b["byteStride"]) for i in range(a["count"])
    )
    return list(zip(vertices, vertices, vertices))


@cache
def depth(x, y):
    """Nearest front hit in the local +Z orthographic view."""
    x = abs(x)
    best = None
    for (ax, ay, az), (bx, by, bz), (cx, cy, cz) in triangles:
        if x < min(ax, bx, cx) or x > max(ax, bx, cx) or y < min(ay, by, cy) or y > max(ay, by, cy):
            continue
        ux, uy = bx - ax, by - ay
        vx, vy = cx - ax, cy - ay
        determinant = ux * vy - uy * vx
        if determinant == 0:
            continue
        w = ((x - ax) * vy - (y - ay) * vx) / determinant
        k = ((y - ay) * ux - (x - ax) * uy) / determinant
        if w >= 0 and k >= 0 and w + k <= 1:
            z = az + (bz - az) * w + (cz - az) * k
            best = z if best is None else max(best, z)
    if best is None:
        raise ValueError(f"skull projection missed at ({x}, {y})")
    return best


def lerp(a, b, t):
    return [x * (1 - t) + y * t for x, y in zip(a, b)]


def shift(point, vector, distance):
    return [x + d * distance for x, d in zip(point, vector)]


P = []
D = {
    "version": 1,
    "id": "guardian",
    "name": "Stone Guardian — Keeper of the Flood",
    "brief": "A temple caracal keeping watch for the first flood of the year. Cool blue-black basalt and gold separate the gaze from the lunar calendar behind the ears. A drop of river water falls from each ear, echoed by the winged turquoise heart of the collar.",
    "provenance": {
        "kind": "designed",
        "authoring": "scripts/author/guardian.py",
        "note": "Carved basalt study. The anatomy, rear calendar rail and ornaments are designed.",
    },
    "parameters": {
        "eye_height": {"value": 0.026, "unit": "m", "min": 0.017, "max": 0.035, "description": "Height of the two eye stones, in metres, independently of their settings. Check where the stones meet the eyelids."},
        "halo": {"value": 0.358, "unit": "m", "min": 0.3, "max": 0.42, "description": "Radius of the lunar crown, in metres. Its inset rings and pointed rays follow."},
        "tuft": {"value": 0.083, "unit": "m", "min": 0.04, "max": 0.13, "description": "Height of both ear tips, in metres. Check the separation between the ears and the open crown."},
    },
    "materials": {},
    "parts": P,
}


def mat(key, color, m, r):
    D["materials"][key] = {"color": color, "metallic": m, "roughness": r}


mat("basalt", [0.152, 0.214, 0.319], 0.12, 0.51)
mat("jade", [0.05, 0.49, 0.544], 0.25, 0.39)
mat("slate", [0.075, 0.103, 0.176], 0.12, 0.5)
mat("obsidian", [0.04, 0.057, 0.068], 0.21, 0.26)
mat("gold", [0.935, 0.635, 0.301], 0.7, 0.32)
mat("electrum", [1, 0.865, 0.543], 0.72, 0.24)
mat("bronze", [0.55, 0.29, 0.12], 0.8, 0.4)
mat("malachite", [0.23, 0.87, 0.82], 0.28, 0.2)


def add(id, name, mat=None, shape=None, parent=None, pos=None, rot=None, scale=None):
    item = {"id": id, "name": name}
    for k, v in [
        ("parent", parent),
        ("position", pos),
        ("rotation", rot),
        ("scale", scale),
        ("material", mat),
        ("shape", shape),
    ]:
        if v is not None:
            item[k] = v
    P.append(item)


def ell(c, r, rotation=0, blend=0, sub=False):
    a = {"center": c, "radii": r}
    if rotation:
        a["rotation"] = rotation
    if blend:
        a["blend"] = blend
    if sub:
        a["subtract"] = True
    return a


def vol(res, *strokes):
    return {"kind": "volume", "resolution": res, "strokes": strokes}


def revolve(profile, n=64):
    return {"kind": "lathe", "segments": n, "profile": profile}


def wire(path, r, end=None, segments=8, sub=4, loop=False):
    a = {"kind": "sweep", "path": path, "radius": r, "subdivisions": sub, "segments": segments}
    if end:
        a["end_radius"] = end
    if loop:
        a["closed"] = True
    return a


def gem(r, d, n=8):
    return {"kind": "gem", "radius": r, "depth": d, "sides": n}


def repeat(shape, count, offset=(0, 0, 0)):
    return {"kind": "radial", "count": count, "offset": offset, "motif": shape}


def plate(rim, peak, base):
    N = len(rim)
    return {
        "kind": "surface",
        "positions": [*rim, peak, base],
        "indices": [[i, (i + 1) % N, N] for i in range(N)]
        + [[(i + 1) % N, i, N + 1] for i in range(N)],
    }


def mul(key, a=1, b=0):
    return {"param": key, "scale": a, "offset": b}


def extrude(p, d):
    return {"kind": "extrude", "depth": d, "profile": p}


# Skull, cheeks and carving
mat("quartz", [0.955, 1, 1], 0.25, 0.13)
mat("pearl", [0.669, 0.835, 0.92], 0.42, 0.19)
mat("iris", [0.55, 0.988, 0.798], 0.17, 0.23)
mat("plum", [0.248, 0.143, 0.212], 0.24, 0.48)
mat("kohl", [0.015, 0.019, 0.037], 0.16, 0.22)
mat("lapis", [0.088, 0.167, 0.279], 0.35, 0.35)
mat("indigo", [0.175, 0.248, 0.367], 0.25, 0.46)
mat("copper", [0.784, 0.469, 0.178], 0.71, 0.32)


def dome(r, h, n=24):
    return revolve(
        [[r * sin(pi * i / 12) if 0 < i < 12 else 0, -h * cos(pi * i / 12)] for i in range(13)],
        n,
    )


def rim(r, w, n=36):
    return revolve([[r + w * cos(pi * i / 4), w * sin(pi * i / 4)] for i in range(8)], n)


shape = [
    ell([0, 0.053, -0.013], [0.227, 0.202, 0.191]),
    ell([0, 0.019, 0.077], [0.208, 0.182, 0.148], blend=0.064),
    ell([0, -0.077, 0.111], [0.17, 0.113, 0.123], blend=0.086),
    ell([0, -0.142, 0.213], [0.096, 0.071, 0.074], blend=0.031),
    ell([0, 0.002, 0.21], [0.059, 0.126, 0.055], [-28, 0, 0], 0.042),
]
for a in [-1, 1]:
    shape.extend(
        [
            ell(
                [a * 0.164, -0.004, 0.074],
                [0.077, 0.106, 0.114],
                [0, 9 * a, -28 * a],
                0.041,
            ),
            ell(
                [a * 0.142, -0.048, 0.135],
                [0.083, 0.062, 0.092],
                [0, 27 * a, 30 * a],
                0.043,
            ),
            ell(
                [a * 0.054, -0.096, 0.248],
                [0.077, 0.06, 0.073],
                [0, 5 * a, -22 * a],
                0.037,
            ),
            ell(
                [a * 0.109, 0.085, 0.142],
                [0.106, 0.051, 0.071],
                [9, 17 * a, 16 * a],
                0.046,
            ),
            ell(
                [a * 0.11, 0.035, 0.206],
                [0.076, 0.037, 0.054],
                [0, 24 * a, 16 * a],
                0.026,
                True,
            ),
        ]
    )
add("skull", "Hollow-eyed basalt carving", "basalt", vol(64, *shape))
triangles = skull_triangles(D)


# A closed shell built from rings following a rounded triangle. Inner faces
# recede toward a small bowl, the outside curves around the root of the ear.
def pinna(sign, m, rings):
    outline = [
        (0.104, 0.156, 0.06),
        (0.126, 0.116, 0.048),
        (0.177, 0.083, 0.045),
        (0.228, 0.076, 0.044),
        (0.264, 0.105, 0.044),
        (0.286, 0.148, 0.037),
        (0.311, 0.217, 0.024),
        (0.324, 0.302, 0.007),
        (0.326, 0.374, -0.012),
        (0.322, 0.412, -0.023),
        (0.315, 0.429, -0.029),
        (0.307, 0.43, -0.029),
        (0.289, 0.417, -0.022),
        (0.233, 0.37, 0.009),
        (0.174, 0.311, 0.043),
        (0.136, 0.259, 0.062),
        (0.111, 0.211, 0.069),
    ]
    N = len(outline)
    V = []
    F = []
    for i, (r, z) in enumerate(rings):
        for j, (u, v, w) in enumerate(outline):
            x = 0.237 + r * (u - 0.237)
            y = 0.226 + r * (v - 0.226)
            lift = max(0, (y - 0.32) / 0.11)
            if lift:
                y = mul("tuft", lift, y - 0.083 * lift)
            V.append(m(x, y, z + w * r))
            if i:
                a = (i - 1) * N + j
                b = (i - 1) * N + (j + 1) % N
                F.extend([[a, b, b + N], [a, b + N, a + N]])
    for i in range(1, N - 1):
        a = len(V) - N
        F.extend([[0, i + 1, i], [a, a + i, a + i + 1]])
    if sign < 0:
        F = [f[::-1] for f in F]
    return {"kind": "surface", "positions": V, "indices": F}


def mirrored_tools(sign, tag):
    def m(x, y, z):
        return [x * sign, y, z]

    def side(id, name, material, shape, pos=None, rot=None, scale=None, parent="skull"):
        add(
            tag + "_" + id,
            tag.title() + " " + name,
            material,
            shape,
            parent,
            pos,
            rot,
            scale,
        )

    def ink(id, mat, pts, r=0.004, t=0.001, sub=4):
        side(id, id.replace("_", " "), mat, wire([m(*pt) for pt in pts], r, t, 10, sub))

    def paint(id, mat, pts, r=0.004, t=0.001, d=0.001):
        ink(id, mat, [(x, y, depth(x, y) + d) for x, y in pts], r, t)

    return m, side, ink, paint


for sign, tag in [(-1, "east"), (1, "west")]:
    m, side, ink, paint = mirrored_tools(sign, tag)

    side(
        "ear",
        "raised pinna",
        "basalt",
        pinna(
            sign,
            m,
            [
                (0.25, -0.093),
                (0.62, -0.078),
                (0.92, -0.044),
                (1, -0.027),
                (0.99, -0.018),
                (0.92, -0.007),
                (0.86, -0.009),
                (0.76, -0.028),
                (0.38, -0.045),
            ],
        ),
    )
    side(
        "ear_dark",
        "auricle lining",
        "plum",
        pinna(
            sign,
            m,
            [
                (0.29, -0.072),
                (0.75, -0.041),
                (0.802, -0.021),
                (0.55, -0.03),
                (0.22, -0.036),
            ],
        ),
    )

    ink(
        "tuft",
        "indigo",
        [
            (0.282, 0.189, 0.009),
            (0.302, 0.281, -0.012),
            (0.31, mul("tuft", 0.5, 0.31), -0.025),
            (0.314, mul("tuft", 1, 0.353), -0.047),
        ],
        0.011,
        0.001,
    )
    ink(
        "rim",
        "gold",
        [
            (0.135, 0.249, 0.05),
            (0.19, 0.317, 0.033),
            (0.265, mul("tuft", 0.67, 0.33), -0.013),
            (0.311, mul("tuft", 1, 0.348), -0.041),
        ],
        0.005,
        0.0015,
    )
    for i in range(6):
        x = 0.269 - 0.004 * i
        y = 0.15 + 0.026 * i
        ink(
            "down_" + str(i),
            "slate" if i % 2 else "indigo",
            [
                (x, y, 0.014 - i * 0.004),
                (0.239 - 0.003 * i, y + 0.027, 0.004 - i * 0.003),
                (0.216 - 0.004 * i, y + 0.041, 0.002 - i * 0.003),
            ],
            0.0028,
            0.0006,
        )
    side(
        "hoop",
        "ear cuff",
        "gold",
        rim(0.028, 0.005),
        m(0.316, 0.282, -0.014),
        [0, sign * 34, -24 * sign],
        [1, 1.15, 1],
    )
    side("loop", "ear ring", "electrum", rim(0.014, 0.0035, 24), m(0.326, 0.241, -0.012))
    side(
        "drop",
        "tear frame",
        "gold",
        plate(
            [[0, -0.091, 0], [0.025, -0.044, 0], [0, -0.008, 0], [-0.025, -0.044, 0]],
            [0, -0.044, 0.012],
            [0, -0.044, -0.012],
        ),
        parent=tag + "_loop",
    )
    side(
        "drop_inlay",
        "river drop",
        "malachite",
        gem(0.017, 0.027, 10),
        [0, -0.045, 0.009],
        None,
        [1, 1.55, 1],
        tag + "_loop",
    )
    # The iris, limbus, lids and pupil use a shared tangent frame.
    eye = m(0.111, 0.036, 0.201)
    rot = [0, sign * 25, sign * 14]

    def eyept(p, m=m):
        x, y, z = p
        b = math.radians(14)
        c = math.radians(25)
        u = cos(b) * x - sin(b) * y
        return m(
            0.111 + cos(c) * u + sin(c) * z,
            0.036 + sin(b) * x + cos(b) * y,
            0.201 - sin(c) * u + cos(c) * z,
        )

    side("socket", "eye surround", "kohl", dome(0.081, 0.036, 42), eye, rot, [1, 0.47, 1])
    side(
        "eye",
        "chrysocolla almond",
        "malachite",
        dome(0.063, 0.026, 40),
        eyept([0, 0, 0.026]),
        rot,
        [1, mul("eye_height", 17), 1],
    )
    side(
        "iris",
        "waterline",
        "iris",
        dome(0.029, 0.008),
        eyept([-0.01, -0.003, 0.046]),
        rot,
        [1, 0.91, 1],
    )
    side(
        "pupil",
        "pupil",
        "kohl",
        dome(0.008, 0.007, 18),
        eyept([-0.014, 0.002, 0.05]),
        [0, sign * 21, 0],
        [1, 3.55, 1],
    )
    for i, (x, y) in enumerate([(-0.014 - sign * 0.007, 0.013), (-0.014 + sign * 0.007, 0.007)]):
        side(
            "glint" + str(i),
            "catchlight " + str(i),
            "quartz",
            dome([0.0045, 0.002][i], 0.0025, 10),
            eyept([x, y, 0.056]),
            rot,
        )

    def lid(id, material, pts, r, t, side=side, eyept=eyept):
        side(id, id + " lid", material, wire([eyept(q) for q in pts], r, t, 12, 5))

    lid(
        "upper",
        "kohl",
        [
            [-0.079, -0.011, 0.024],
            [-0.058, 0.01, 0.036],
            [-0.024, 0.025, 0.041],
            [0.014, 0.028, 0.041],
            [0.057, 0.011, 0.033],
            [0.094, 0.019, 0.013],
            [0.115, 0.039, -0.005],
        ],
        0.009,
        0.003,
    )
    lid(
        "lower",
        "kohl",
        [
            [-0.079, -0.011, 0.024],
            [-0.053, -0.018, 0.034],
            [-0.018, -0.028, 0.04],
            [0.016, -0.026, 0.041],
            [0.049, -0.015, 0.035],
            [0.079, 0.012, 0.02],
        ],
        0.006,
        0.003,
    )
    lid(
        "kajal",
        "gold",
        [
            [-0.063, 0.017, 0.031],
            [-0.036, 0.034, 0.039],
            [0.009, 0.037, 0.036],
            [0.052, 0.023, 0.03],
            [0.083, 0.026, 0.018],
            [0.114, 0.042, -0.005],
        ],
        0.006,
        0.0015,
    )
    lid(
        "flick",
        "electrum",
        [
            [-0.08, -0.013, 0.024],
            [-0.045, -0.032, 0.03],
            [0, -0.036, 0.032],
            [0.038, -0.03, 0.026],
            [0.073, -0.005, 0.021],
        ],
        0.0038,
        0.001,
    )
    paint(
        "brow",
        "gold",
        [
            (0.029, 0.062),
            (0.056, 0.097),
            (0.099, 0.122),
            (0.145, 0.132),
            (0.18, 0.129),
            (0.205, 0.118),
        ],
        0.0055,
        0.0015,
    )
    paint(
        "brow_filament",
        "electrum",
        [(0.043, 0.091), (0.078, 0.124), (0.12, 0.138), (0.163, 0.14)],
        0.003,
        0.0008,
    )
    paint(
        "moon",
        "gold",
        [
            (0.207, 0.065),
            (0.211, 0.018),
            (0.197, -0.012),
            (0.166, -0.035),
            (0.138, -0.042),
            (0.104, -0.041),
        ],
        0.007,
        0.0015,
    )
    paint(
        "mars",
        "jade",
        [
            (0.222, 0.063),
            (0.226, 0.029),
            (0.214, -0.012),
            (0.181, -0.041),
            (0.149, -0.052),
        ],
        0.005,
        0.0015,
    )
    paint(
        "lip",
        "kohl",
        [
            (0, -0.116),
            (0.013, -0.127),
            (0.046, -0.143),
            (0.076, -0.144),
            (0.096, -0.135),
        ],
        0.0038,
        0.001,
    )
    for i, (x, y) in enumerate(
        [
            (0.054, -0.081),
            (0.068, -0.094),
            (0.076, -0.106),
            (0.083, -0.117),
            (0.089, -0.127),
        ]
    ):
        z = depth(x, y)
        side(
            "freckle_" + str(i),
            "gold whisker spot " + str(i),
            "gold",
            gem(0.0038, 0.009, 8),
            m(x, y, z),
        )
        ink(
            "whisker_" + str(i),
            "pearl" if i % 2 == 0 else "electrum",
            [
                (x, y, z),
                (0.14, y + 0.016 - i * 0.004, 0.325),
                (0.217 + i * 0.004, y + 0.019 - i * 0.009, 0.321),
                (0.322 - i * 0.008, y - 0.015 - 0.022 * i, 0.294 - i * 0.004),
            ],
            0.00128,
            0.00035,
            7,
        )
add(
    "nose",
    "Obsidian nose",
    "obsidian",
    vol(
        32,
        ell([0, 0, 0], [0.045, 0.019, 0.025]),
        ell([0, -0.014, 0.004], [0.021, 0.021, 0.022], blend=0.012),
        *[
            ell(
                [s * 0.023, -0.01, 0.018],
                [0.012, 0.013, 0.012],
                [0, 0, 35 * s],
                0.003,
                True,
            )
            for s in [-1, 1]
        ],
    ),
    "skull",
    [0, -0.06, 0.308],
    [-8, 0, 0],
)
add(
    "snout",
    "Philtrum",
    "kohl",
    wire([[0, -0.071, 0.317], [0, -0.094, 0.313], [0, -0.118, 0.301]], 0.004, 0.003),
    "skull",
)
# The neck flares into a cut oval shoulder. Both group frames are lathe Z up.
add(
    "mantle",
    "Tapered basalt throat",
    "basalt",
    revolve(
        [
            [0, -0.61],
            [0.233, -0.61],
            [0.241, -0.58],
            [0.244, -0.55],
            [0.231, -0.521],
            [0.19, -0.465],
            [0.149, -0.402],
            [0.135, -0.35],
            [0.142, -0.29],
            [0.142, -0.234],
            [0.145, -0.169],
            [0.159, -0.103],
            [0.181, -0.059],
            [0.187, -0.01],
            [0, 0.014],
        ],
        96,
    ),
    None,
    [0, 0, -0.035],
    [-90, 0, 0],
    [1, 0.93, 1],
)
add("dais", "Pedestal frame", pos=[0, 0, -0.036], rot=[-90, 0, 0], scale=[1, 0.87, 1])


def band(id, name, mat, p, parent="dais", n=112):
    add(id, name, mat, revolve(p, n), parent)


def molding(id, material, r, z, t, parent="dais"):
    add(
        id,
        "Turned " + material + " edging " + id,
        material,
        rim(r, t, 96),
        parent,
        [0, 0, z],
    )


def array(id, mat, shape, n=24, phase=0, parent="dais"):
    a = repeat(shape, n)
    if phase:
        a["phase_degrees"] = phase
    add(id, id.replace("_", " ").capitalize(), mat, a, parent)


band(
    "base",
    "Stepped black granite plinth",
    "slate",
    [
        [0, -0.789],
        [0.337, -0.789],
        [0.351, -0.784],
        [0.35, -0.761],
        [0.341, -0.749],
        [0.312, -0.741],
        [0.311, -0.729],
        [0.293, -0.718],
        [0.266, -0.63],
        [0.265, -0.608],
        [0.257, -0.59],
        [0.253, -0.575],
        [0, -0.575],
    ],
)
band(
    "foot",
    "Copper base molding",
    "bronze",
    [
        [0.31, -0.741],
        [0.315, -0.741],
        [0.316, -0.733],
        [0.295, -0.719],
        [0.289, -0.719],
    ],
)
band(
    "frieze",
    "Lotus frieze",
    "lapis",
    [[0.29, -0.72], [0.303, -0.72], [0.285, -0.628], [0.265, -0.628]],
)
band(
    "ledge",
    "Gilt base fillet",
    "gold",
    [
        [0.263, -0.618],
        [0.285, -0.62],
        [0.284, -0.609],
        [0.272, -0.602],
        [0.259, -0.603],
    ],
)
for i, (r, z, t, mat) in enumerate(
    [
        (0.343, -0.751, 0.0035, "gold"),
        (0.313, -0.74, 0.005, "gold"),
        (0.303, -0.723, 0.006, "gold"),
        (0.3, -0.713, 0.003, "electrum"),
        (0.285, -0.632, 0.003, "gold"),
        (0.286, -0.625, 0.005, "gold"),
        (0.268, -0.597, 0.004, "electrum"),
        (0.254, -0.578, 0.005, "gold"),
    ]
):
    molding("fillet" + str(i), mat, r, z, t)
for i, s in enumerate([0, -1, 1, -2, 2]):
    x = s * 0.018
    lo = -0.706
    hi = -0.643 - 0.009 * abs(s)
    w = 0.008 if not s else 0.007

    def q(x, z, d=0):
        return [x, -0.303 + (z + 0.72) * 0.196 - d, z]

    blade = plate(
        [q(0, lo), q(0.69 * x + w, hi - 0.019), q(x, hi), q(0.69 * x - w, hi - 0.019)],
        q(0.7 * x, hi - 0.019, 0.007),
        q(0.7 * x, hi - 0.019, -0.005),
    )
    array("lotus_petal_" + str(i), "gold" if abs(s) < 2 else "copper", blade, 14)
array(
    "papyrus_stems",
    "gold",
    wire([[0, -0.301, -0.712], [0, -0.289, -0.641]], 0.0025, 0.0017, 6, 1),
    14,
    180 / 14,
)
array(
    "papyrus_buds",
    "electrum",
    plate(
        [
            [0, -0.294, -0.676],
            [0.009, -0.29, -0.656],
            [0, -0.287, -0.639],
            [-0.009, -0.29, -0.656],
        ],
        [0, -0.296, -0.656],
        [0, -0.285, -0.656],
    ),
    14,
    180 / 14,
)
array(
    "papyrus_arch",
    "copper",
    wire(
        [
            [-0.019, -0.297, -0.697],
            [-0.016, -0.293, -0.673],
            [0, -0.293, -0.681],
            [0.016, -0.293, -0.673],
            [0.019, -0.297, -0.697],
        ],
        0.0018,
        None,
        6,
        3,
    ),
    14,
    180 / 14,
)
# A broad usekh made of stepped enamel cones. The front hangs lower.
add(
    "usekh",
    "Usekh collar frame",
    pos=[0, -0.285, -0.035],
    rot=[-76, 0, 0],
    scale=[1, 0.89, 1],
)
band(
    "necklace",
    "Copper pectoral",
    "bronze",
    [
        [0.137, 0.019],
        [0.166, 0.019],
        [0.203, -0.044],
        [0.275, -0.107],
        [0.344, -0.17],
        [0.332, -0.191],
        [0.244, -0.149],
        [0.127, -0.031],
    ],
    "usekh",
)
band(
    "crown_ring",
    "Upper turquoise channel",
    "jade",
    [[0.16, 0.012], [0.173, 0.012], [0.2, -0.032], [0.177, -0.032]],
    "usekh",
)
band(
    "register",
    "Electrum cartouche channel",
    "copper",
    [[0.198, -0.033], [0.208, -0.033], [0.239, -0.067], [0.205, -0.068]],
    "usekh",
)
band(
    "broad",
    "Broad enamel collar",
    "jade",
    [[0.224, -0.067], [0.242, -0.067], [0.304, -0.128], [0.268, -0.129]],
    "usekh",
)
band(
    "lintel",
    "Lower lapis channel",
    "lapis",
    [[0.298, -0.127], [0.308, -0.127], [0.348, -0.172], [0.335, -0.172]],
    "usekh",
)
for i, (r, z, t, mat) in enumerate(
    [
        (0.166, 0.02, 0.008, "gold"),
        (0.173, 0.011, 0.003, "electrum"),
        (0.203, -0.032, 0.006, "gold"),
        (0.21, -0.037, 0.003, "electrum"),
        (0.239, -0.067, 0.006, "gold"),
        (0.246, -0.073, 0.003, "electrum"),
        (0.304, -0.13, 0.006, "gold"),
        (0.309, -0.137, 0.003, "electrum"),
        (0.346, -0.172, 0.009, "gold"),
        (0.337, -0.186, 0.004, "copper"),
    ]
):
    molding("gilt" + str(i), mat, r, z, t, "usekh")


def rib(id, mat, r0, z0, r1, z1, w, n, phase=0):
    array(id, mat, wire([[0, -r0, z0], [0, -r1, z1]], w, None, 8, 1), n, phase, "usekh")


rib("reed_neck", "gold", 0.17, 0.012, 0.2, -0.032, 0.0028, 38)
rib("scales", "gold", 0.244, -0.07, 0.302, -0.128, 0.0037, 52)
rib("cartouches", "bronze", 0.21, -0.036, 0.24, -0.067, 0.0028, 52)
rib("gilt_toes", "gold", 0.309, -0.13, 0.348, -0.17, 0.003, 52)
for row, (r, z, n, w, d, mat) in enumerate(
    [
        (0.187, -0.01, 38, 0.008, 0.015, "lapis"),
        (0.274, -0.1, 52, 0.009, 0.021, "malachite"),
        (0.327, -0.151, 52, 0.013, 0.013, "copper"),
    ]
):

    def q(x, y, h=0, radius=r, depth=z):
        return [x, -radius + y - h, depth + y + h]

    array(
        "inlaid_reeds_" + str(row),
        mat,
        plate([q(0, -d), q(w, 0), q(0, d), q(-w, 0)], q(0, 0, 0.005), q(0, 0, -0.004)),
        n,
        180 / n,
        "usekh",
    )
array(
    "nesting_hooks",
    "gold",
    wire(
        [
            [-0.006, -0.233, -0.06],
            [-0.006, -0.216, -0.044],
            [0.005, -0.216, -0.044],
            [0.006, -0.23, -0.057],
            [0, -0.228, -0.055],
        ],
        0.0018,
        None,
        6,
        2,
    ),
    52,
    180 / 52,
    "usekh",
)
array(
    "beads",
    "electrum",
    {"kind": "gem", "radius": 0.003, "depth": 0.009, "sides": 6},
    52,
    0,
    "usekh",
)
P[-1]["shape"]["offset"] = [0, -0.307, -0.134]
# Key of life and the winged sun
add(
    "amulet",
    "Key of life bezel",
    "gold",
    revolve(
        [
            [0, -0.01],
            [0.044, -0.01],
            [0.05, 0],
            [0.048, 0.008],
            [0.041, 0.014],
            [0, 0.014],
        ]
    ),
    "usekh",
    [0, -0.204, -0.025],
    [54, 0, 0],
)
add("seal", "Black seal", "obsidian", dome(0.041, 0.009), "amulet", [0, 0, 0.012])
add(
    "ankh",
    "Loop of life",
    "gold",
    rim(0.011, 0.003, 24),
    "amulet",
    [0, 0.015, 0.021],
    None,
    [1, 1.27, 1],
)
add(
    "ankh_stem",
    "Stem of life",
    "gold",
    extrude(
        [
            [-0.004, -0.034],
            [0.004, -0.034],
            [0.002, -0.006],
            [0.022, -0.007],
            [0.022, 0],
            [0.002, -0.002],
            [0.002, 0.003],
            [-0.002, 0.003],
            [-0.002, -0.002],
            [-0.022, 0],
            [-0.022, -0.007],
            [-0.002, -0.006],
        ],
        0.008,
    ),
    "amulet",
    [0, 0, 0.018],
)
add(
    "pendant",
    "Winged sun medallion",
    "gold",
    revolve(
        [
            [0, -0.017],
            [0.069, -0.016],
            [0.074, 0],
            [0.07, 0.007],
            [0.055, 0.012],
            [0, 0.013],
        ]
    ),
    "usekh",
    [0, -0.302, -0.108],
    [45, 0, 0],
    [1, 1.15, 1],
)
add(
    "seeds",
    "Seed pearls",
    "electrum",
    repeat(gem(0.0035, 0.01, 6), 40, [0.063, 0, 0.011]),
    "pendant",
)
add("heart_ring", "Stone bezel", "bronze", rim(0.055, 0.005), "pendant", [0, 0, 0.016])
add("heart", "River stone", "malachite", gem(0.052, 0.058, 16), "pendant", [0, 0, 0.022])
for sign, tag in [(-1, "east"), (1, "west")]:
    for j in range(7):
        a = 0.043 + j * 0.003
        b = 0.151 - 0.008 * j
        y = 0.024 - 0.012 * j

        def q(x, y, d, direction=sign):
            return [direction * x, y, d - 0.95 * x * x]

        rimpts = [
            q(a, y - 0.008, -0.007),
            q(b - 0.026, y + 0.006, -0.003),
            q(b, y + 0.043 - 0.004 * j, 0.001),
            q(b - 0.029, y + 0.024, -0.002),
            q(a, y + 0.007, -0.009),
        ]
        wing = plate(rimpts[::sign], q(0.095, y + 0.01, 0.009), q(0.095, y + 0.01, -0.019))
        add(
            tag + "_quill" + str(j),
            tag + " sun feather " + str(j),
            "gold" if j % 2 == 0 else "copper",
            wing,
            "pendant",
        )
band(
    "shoulder",
    "Sleeve of the collar",
    "basalt",
    [
        [0.135, -0.094],
        [0.244, -0.108],
        [0.323, -0.173],
        [0.327, -0.193],
        [0.303, -0.202],
        [0.279, -0.21],
        [0.239, -0.225],
        [0.18, -0.226],
        [0.133, -0.181],
    ],
    "usekh",
)


# Radiant lunar calendar. The linked radii preserve space for a row of glyphs.
def h(o):
    return mul("halo", 1, o)


add(
    "disc",
    "Open lunar crown",
    "bronze",
    revolve(
        [
            [h(-0.047), -0.01],
            [h(0), -0.01],
            [h(0.004), 0.003],
            [h(0), 0.012],
            [h(-0.047), 0.012],
        ],
        120,
    ),
    "mantle",
    [0, 0.18, -0.016],
    [90, 0, 0],
    [1, 0.93, 1],
)
# Re-anchor without the oval stretch used by the neck.
P[-1].update(parent="skull", position=[0, 0.028, -0.212], rotation=[0, 0, 0], scale=[1, 1, 1])
add(
    "back",
    "Central crown brace",
    "bronze",
    extrude(
        [
            [-0.035, -0.338],
            [-0.019, -0.253],
            [-0.011, -0.1],
            [0, -0.081],
            [0.011, -0.1],
            [0.019, -0.253],
            [0.035, -0.338],
            [0, -0.349],
        ],
        0.054,
    ),
    "disc",
    [0, 0, -0.02],
)
for i, (z, r, w, mat) in enumerate(
    [
        (0.011, -0.042, 0.006, "gold"),
        (0.012, -0.035, 0.002, "electrum"),
        (0.013, -0.009, 0.003, "electrum"),
        (0.01, -0.003, 0.005, "gold"),
        (0.0, -0.109, 0.004, "gold"),
        (-0.005, -0.109, 0.003, "electrum"),
        (-0.009, -0.002, 0.004, "gold"),
    ]
):
    add(
        "crown_ring" + str(i),
        "Crown fillet " + str(i),
        mat,
        revolve(
            [[h(r + w * cos(j * pi / 4)), z + w * sin(j * pi / 4)] for j in range(8)],
            104,
        ),
        "disc",
    )
add(
    "halo",
    "Lapis calendar inlay",
    "lapis",
    revolve(
        [
            [h(-0.036), 0.011],
            [h(-0.009), 0.011],
            [h(-0.009), 0.015],
            [h(-0.036), 0.015],
        ],
        120,
    ),
    "disc",
)


def ray(r, w, length, z):
    return plate(
        [[w, h(r), z], [0, h(r + length), z], [-w, h(r), z], [0, h(r - 0.01), z]],
        [0, h(r), z + 0.009],
        [0, h(r), z - 0.009],
    )


array(
    "pilasters",
    "gold",
    wire([[0, h(-0.11), 0], [0, h(-0.044), 0]], 0.006, None, 8, 2),
    4,
    parent="disc",
)
array("rays", "gold", ray(-0.112, 0.008, 0.072, 0.000), 24, parent="disc")
array("dawn_rays", "copper", ray(-0.105, 0.005, 0.038, 0.000), 24, 7.5, "disc")
array(
    "spokes",
    "electrum",
    wire([[0, h(-0.036), 0.016], [0, h(-0.01), 0.016]], 0.00155, None, 6, 1),
    60,
    3,
    "disc",
)
array(
    "hook",
    "gold",
    wire(
        [
            [0, h(-0.035), 0.016],
            [0, h(-0.02), 0.016],
            [-0.007, h(-0.017), 0.016],
            [-0.006, h(-0.013), 0.016],
            [0.003, h(-0.015), 0.016],
            [0.007, h(-0.029), 0.016],
        ],
        0.0018,
        None,
        6,
        2,
    ),
    30,
    parent="disc",
)
array(
    "feather",
    "gold",
    wire(
        [
            [-0.006, h(-0.032), 0.016],
            [-0.005, h(-0.018), 0.016],
            [0.007, h(-0.015), 0.016],
            [0, h(-0.024), 0.016],
            [0.006, h(-0.031), 0.016],
        ],
        0.0018,
        None,
        6,
        2,
    ),
    30,
    6,
    "disc",
)
array("lunar_stations", "gold", ray(-0.02, 0.029, 0.067, 0.022), 4, parent="disc")
array("lunar_stones", "malachite", ray(-0.012, 0.013, 0.031, 0.033), 4, parent="disc")
array("starlight", "electrum", ray(-0.006, 0.007, 0.023, 0.002), 12, 15, "disc")
# Scalloped brow band set directly against the skull.
for sign, tag in [(-1, "east"), (1, "west")]:
    m, side, ink, paint = mirrored_tools(sign, tag)
    # Arc described by the two edges of the enamel. Both follow the skull
    # and turn into the temple rosette without crossing the hollow eye socket.
    top = [
        [0.014, 0.159, 0.199],
        [0.061, 0.188, 0.171],
        [0.105, 0.2, 0.147],
        [0.15, 0.187, 0.153],
        [0.196, 0.155, 0.166],
        [0.229, 0.115, 0.155],
        [0.247, 0.084, 0.129],
        [0.255, 0.049, 0.107],
        [0.25, 0.019, 0.092],
    ]
    bottom = [
        [0.014, 0.13, 0.217],
        [0.061, 0.157, 0.196],
        [0.105, 0.17, 0.172],
        [0.143, 0.161, 0.182],
        [0.177, 0.139, 0.191],
        [0.203, 0.107, 0.188],
        [0.217, 0.077, 0.169],
        [0.232, 0.044, 0.143],
        [0.244, 0.018, 0.116],
    ]
    center = [lerp(a, b, 0.5) for a, b in zip(top, bottom)]
    side(
        "crest",
        "enamel diadem",
        "jade",
        wire([m(*pt) for pt in center], 0.016, None, 16, 6),
    )
    for j, row in enumerate([top, bottom]):
        side(
            "crest" + str(j),
            "diadem strand " + str(j),
            "gold",
            wire([m(*pt) for pt in row], 0.005, None, 12, 5),
        )
    for j in range(len(top) - 1):
        for k in range(2):
            u = 0.18 + 0.49 * k
            a = lerp(top[j], top[j + 1], u)
            b = lerp(bottom[j], bottom[j + 1], u + 0.14)
            w = [sin((j + u) * 0.173), 0.21, cos((j + u) * 0.173)]
            midpoint = lerp(a, b, 0.5)
            side(
                "bead_" + str(j * 2 + k),
                "diadem knot " + str(j * 2 + k),
                "gold",
                wire(
                    [
                        m(*shift(a, w, 0.0005)),
                        m(*shift(midpoint, w, 0.018)),
                        m(*shift(b, w, 0.0005)),
                    ],
                    0.0018,
                    None,
                    7,
                    3,
                ),
            )
    # Temple rosette, fringe and three hanging drops
    side(
        "rosette",
        "temple rosette",
        "gold",
        revolve([[0, -0.023], [0.045, -0.023], [0.048, 0], [0.041, 0.014], [0, 0.014]]),
        m(0.251, 0.006, 0.094),
        [0, sign * 67, 0],
    )
    par = tag + "_rosette"
    side(
        "rosette_rim",
        "temple beads",
        "electrum",
        repeat(gem(0.0038, 0.009, 6), 24, [0.036, 0, 0.014]),
        parent=par,
    )
    side(
        "rosette_gem",
        "temple jewel",
        "malachite",
        gem(0.032, 0.036, 10),
        [0, 0, 0.019],
        parent=par,
    )
    side(
        "rosette_loop",
        "temple hoop",
        "gold",
        rim(0.055, 0.0035, 40),
        [0, -0.017, 0.008],
        None,
        [1, 1.2, 1],
        par,
    )
    for j in [-1, 0, 1]:
        t = str(j + 1)
        x = j * 0.023
        y = -0.18 + 0.016 * abs(j)
        side(
            "chain_" + t,
            "temple chain " + t,
            "electrum",
            wire([[x, -0.074, 0.008], [x, y + 0.035, 0.008]], 0.002, None, 8, 2),
            parent=par,
        )
        side(
            "tip_" + t,
            "drop tip " + t,
            "gold",
            revolve(
                [
                    [0, -0.043],
                    [0.015, -0.026],
                    [0.007, 0.03],
                    [0.005, 0.046],
                    [0, 0.046],
                ],
                12,
            ),
            [x, y, 0.008],
            [-90, 0, 0],
            parent=par,
        )
        side(
            "enamel_" + t,
            "drop enamel " + t,
            "jade",
            revolve([[0.009, -0.025], [0.015, -0.023], [0.009, 0.023], [0.004, 0.023]], 12),
            [x, y, 0.008],
            [-90, 0, 0],
            parent=par,
        )
add(
    "crest",
    "Pale moon mark",
    "gold",
    plate(
        [[0, -0.071, 0], [0.039, -0.002, 0], [0, 0.08, 0], [-0.039, -0.002, 0]],
        [0, 0, 0.03],
        [0, 0, -0.022],
    ),
    "skull",
    [0, 0.15, 0.198],
    [-34, 0, 0],
)
add(
    "brow_setting",
    "Golden brow bezel",
    "gold",
    rim(0.034, 0.0055),
    "crest",
    [0, 0.003, 0.025],
    None,
    [1, 1.29, 1],
)
add(
    "bindi",
    "Crown inlay",
    "malachite",
    gem(0.03, 0.036, 12),
    "crest",
    [0, 0.003, 0.03],
    None,
    [1, 1.29, 1],
)
for i in [-1, 0, 1]:
    x = 0.022 * i
    add(
        "divider" + str(i + 1),
        "Golden crown line " + str(i + 1),
        "gold",
        wire(
            [
                [x, 0.164, 0.203],
                [x, 0.196, 0.16],
                [x, 0.225, 0.109],
                [x, 0.255, 0.009],
                [x, 0.243, -0.08],
                [0, 0.193, -0.157],
            ],
            0.005,
            0.002,
        ),
        "skull",
    )

# Rear calendar rail and gilded socket.
add(
    "calendar_back",
    "Rear lunar rail",
    "lapis",
    revolve(
        [
            [h(-0.039), -0.012],
            [h(-0.01), -0.012],
            [h(-0.01), -0.008],
            [h(-0.039), -0.008],
        ],
        112,
    ),
    "disc",
)
array("calendar_reverse", "gold", ray(-0.026, 0.005, 0.012, -0.011), 72, parent="disc")
add(
    "votive",
    "Votive socket",
    "gold",
    revolve([[0, -0.007], [0.041, -0.007], [0.042, 0.002], [0.036, 0.009], [0, 0.009]]),
    "disc",
    [0, -0.251, -0.022],
    [0, 180, 0],
)
add(
    "votive_jewel",
    "Moon bead",
    "malachite",
    gem(0.029, 0.031, 10),
    "votive",
    [0, 0, 0.01],
)
# Recessed edge of the cheek crescent, engraved with graduated gold rivets.
for sign, tag in [(-1, "east"), (1, "west")]:
    m, side, ink, paint = mirrored_tools(sign, tag)
    cheek = [
        (0.216, 0.069),
        (0.220, 0.029),
        (0.211, -0.006),
        (0.18, -0.034),
        (0.144, -0.048),
        (0.126, -0.049),
    ]
    side(
        "cheek",
        "temple crescent",
        "jade",
        {
            "kind": "profile_sweep",
            "up": m(0.74, 0, 0.68),
            "path": [m(x, y, depth(x, y) + 0.002) for x, y in cheek],
            "profile": [
                [-0.009, -0.005],
                [0.009, -0.005],
                [0.008, 0.002],
                [0, 0.004],
                [-0.008, 0.002],
            ],
            "subdivisions": 5,
        },
    )
    for j in range(len(cheek) - 1):
        x, y = cheek[j]
        u, v = cheek[j + 1]
        for k in range(2):
            t = 0.23 + k * 0.5
            px, py = x + t * (u - x), y + t * (v - y)
            key = str(j * 2 + k)
            side(
                "speck" + key,
                "temple stud " + key,
                "electrum",
                gem(0.0026, 0.0065, 6),
                m(px, py, depth(px, py) + 0.007),
            )
    paint(
        "crease",
        "gold",
        [
            (0.21, 0.066),
            (0.217, 0.034),
            (0.207, 0),
            (0.184, -0.024),
            (0.146, -0.042),
            (0.104, -0.041),
        ],
        0.004,
        0.0009,
        0.006,
    )
    paint(
        "temple",
        "gold",
        [
            (0.221, 0.067),
            (0.226, 0.029),
            (0.215, -0.01),
            (0.18, -0.041),
            (0.127, -0.054),
        ],
        0.003,
        0.001,
        0.005,
    )
    paint(
        "brow_fold",
        "copper",
        [
            (0.049, 0.071),
            (0.066, 0.096),
            (0.109, 0.119),
            (0.142, 0.125),
            (0.169, 0.122),
        ],
        0.005,
        0.0015,
        0.002,
    )
    ink(
        "rim_filament",
        "electrum",
        [
            (0.159, 0.27, 0.044),
            (0.191, 0.298, 0.035),
            (0.224, 0.332, 0.018),
            (0.254, mul("tuft", 0.3, 0.334), -0.002),
        ],
        0.0025,
        0.0006,
    )
    # The upper ring sits on a tiny piercing.
    side("ear_stud", "ear stud", "gold", dome(0.009, 0.009, 14), m(0.305, 0.309, -0.009))
    # Long tapering guard hairs rooted in the outer shell.
    for i in range(7):
        x = 0.282 - 0.002 * i
        y = 0.148 + 0.018 * i
        ink(
            "hair_" + str(i),
            "plum" if i % 2 else "indigo",
            [
                (x, y, 0.012 - i * 0.003),
                (0.265 - 0.004 * i, y + 0.027, 0.014 - i * 0.004),
                (0.236 - 0.002 * i, y + 0.04, 0.009 - i * 0.004),
            ],
            0.0014,
            0.00032,
        )
    # Shape the tall spires of the wing with fine gilded ridges.
    for j in range(5):
        a = 0.054 + j * 0.004
        y = 0.023 - 0.012 * j
        x = 0.147 - 0.008 * j
        side(
            "quill_trim" + str(j),
            "quill ridge " + str(j),
            "electrum",
            wire(
                [
                    m(a, y + 0.003, -0.002),
                    m(0.094, y + 0.008, 0.002),
                    m(x - 0.018, y + 0.022, -0.011),
                    m(x, y + 0.039 - 0.004 * j, -0.021),
                ],
                0.002,
                0.00065,
                6,
                3,
            ),
            parent="pendant",
        )
# Carved diamond emblems echoing the gemstone across the rear rail.
array(
    "rear_emblems",
    "gold",
    {
        "kind": "bevel",
        "depth": 0.006,
        "width": 0.001,
        "profile": [
            [-0.013, h(-0.024)],
            [0, h(-0.037)],
            [0.013, h(-0.024)],
            [0, h(-0.01)],
        ],
    },
    18,
    2.5,
    "disc",
)
P[-1]["shape"]["offset"] = [0, 0, -0.015]

for key, material in D["materials"].items():
    if key in ["basalt", "slate", "indigo", "plum"]:
        material.update(smooth=True, grain=0.68)
    elif key in ["gold", "electrum", "copper", "bronze"]:
        material.update(smooth=True, grain=0.29)
    elif key in ["jade", "lapis"]:
        material.update(smooth=True, grain=0.17)
    elif key == "malachite":
        material.update(transmission=0.32, metallic=0.12)
    elif key in ["iris", "quartz"]:
        material.update(smooth=True, emission=0.22, metallic=0.08)
    else:
        material.update(smooth=True)
D["materials"]["aqua"] = {
    "color": [0.104, 0.72, 0.663],
    "roughness": 0.21,
    "metallic": 0.08,
    "smooth": True,
    "transmission": 0.14,
    "emission": 0.08,
}
for p in P:
    if p["id"].endswith("_eye"):
        p["material"] = "aqua"

D["materials"]["iris"].update(color=[0.205, 0.839, 0.729], emission=0.13)
D["materials"]["malachite"].update(color=[0.09, 0.726, 0.711])


def rounded(v):
    if isinstance(v, float):
        return round(v, 5) + 0.0
    if isinstance(v, dict):
        return {k: rounded(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [rounded(x) for x in v]
    return v


def dumps(v, level=0):
    p = "  " * level
    text = json.dumps(v, ensure_ascii=False, separators=(",", ": "))
    if len(text) < 119 or not isinstance(v, (list, dict)):
        return text
    if isinstance(v, dict):
        return (
            "{\n"
            + ",\n".join(
                p + "  " + json.dumps(k) + ": " + dumps(x, level + 1) for k, x in v.items()
            )
            + "\n"
            + p
            + "}"
        )
    return "[\n" + ",\n".join(p + "  " + dumps(x, level + 1) for x in v) + "\n" + p + "]"


if __name__ == "__main__":
    (ROOT / "examples/guardian.json").write_text(dumps(rounded(D)) + "\n", encoding="utf-8")
