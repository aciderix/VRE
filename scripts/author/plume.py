"""Generate an original peacock quill brooch. Drawing coordinates are mm, Y down."""

import json
from math import cos, sin, tau
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "examples" / "plume.json"
parts = []
materials = {}


def finish(key, rgb, metal, rough, grain=0.25, transmission=0):
    m = {
        "color": [round(c / 255, 4) for c in bytes.fromhex(rgb)],
        "metallic": metal,
        "roughness": rough,
    }
    if transmission:
        m["transmission"] = transmission
    else:
        m.update(smooth=True, grain=grain)
    materials[key] = m


finish("bronze", "894532", 0.81, 0.42)
finish("gilt", "DE8435", 0.85, 0.32)
finish("gold", "FFBB5C", 0.81, 0.22)
finish("bright", "FFE0A5", 0.73, 0.20)
finish("ink", "0B1C34", 0.4, 0.34)
finish("indigo", "14376B", 0.42, 0.23)
finish("sea", "016A80", 0.45, 0.24)
finish("teal", "13A7AC", 0.36, 0.24)
finish("jade", "086D61", 0.29, 0.25)
finish("aqua", "5ADDC2", 0.33, 0.25)
finish("opal", "23E0D9", 0.09, 0.104, transmission=0.68)
finish("sapphire", "3673FD", 0.08, 0.12, transmission=0.59)


def mm(x):
    return round(x / 1000, 8) if isinstance(x, (int, float)) else x


def part(key, material=None, shape=None, z=0, xy=(0, 0), parent=None, angle=0, tilt=0):
    node = {"id": key, "name": key.replace("_", " ").capitalize()}
    if parent:
        node["parent"] = parent
    if material:
        node.update(material=material, shape=shape)
    if z or xy != (0, 0):
        node["position"] = [mm(xy[0]), mm(-xy[1]), mm(z)]
    if tilt or angle:
        node["rotation"] = [0, tilt, angle]
    parts.append(node)
    return key


def plate(key, parent, d, metal, base, depth):
    shape = {
        "kind": "vector_relief",
        "d": d,
        "scale": 0.001,
        "tolerance": 0.000045,
        "depth": mm(depth),
    }
    part(key, metal, shape, base, parent=parent)


def wire(key, parent, d, metal, z, r, end=None):
    shape = {
        "kind": "vector_wire",
        "d": d,
        "scale": 0.001,
        "tolerance": 0.000036,
        "radius": mm(r),
        "segments": 10,
    }
    if end is not None:
        shape["end_radius"] = mm(end)
    part(key, metal, shape, z, parent=parent)


def ring(key, parent, material, xy, z, profile, segments=72):
    shape = {
        "kind": "lathe",
        "segments": segments,
        "profile": [[mm(r), mm(h)] for r, h in profile],
    }
    part(key, material, shape, z, xy, parent)


def gem(key, parent, material, xy, z, r, h, sides=12):
    shape = {"kind": "gem", "radius": mm(r), "depth": mm(h), "sides": sides}
    part(key, material, shape, z, xy, parent)


def bead(key, parent, material, xy, z, r):
    ring(
        key,
        parent,
        material,
        xy,
        z,
        [
            (0, -r * 0.64),
            (r * 0.8, -r * 0.53),
            (r, 0),
            (r * 0.83, r * 0.59),
            (r * 0.42, r * 0.89),
            (0, r),
        ],
        12,
    )


def fmt(p):
    return " ".join(f"{v:.3f}".rstrip("0").rstrip(".") for v in p)


def cubic(controls):
    return "M" + fmt(controls[0]) + " C" + " ".join(map(fmt, controls[1:]))


def mix(a, b, t):
    return tuple(u + (v - u) * t for u, v in zip(a, b))


def point(curve, t):
    while len(curve) > 1:
        curve = [mix(curve[i], curve[i + 1], t) for i in range(len(curve) - 1)]
    return curve[0]


# Separate barbs fan out from the quill. Each uses one pair of cubic flanks
# for a backplate, a smaller enamel lens, a split vein and a gilt leading edge.
def barb(key, start, tip, w, base, shade, tint, roll, flourish):
    x, y = tip[0] - start[0], tip[1] - start[1]
    sign = 1 if x > 0 else -1
    group = part(key, z=base, xy=start, parent="vane", tilt=roll)

    def flank(f):
        return [
            (0, 0),
            (x * 0.59 + sign * w * 0.45 * f, y * 0.13 + w * f),
            (x * 1.04 + sign * w * f, y * 0.61 + w * f * 0.36),
            (x, y),
        ]

    def shape(s, e, inner=False):
        a, b = flank(s), flank(e)
        if inner:
            center = point(flank(0), 0.5)
            a, b = ([mix(p, center, 0.077) for p in side] for side in [a, b])
        return cubic(a) + " C" + " ".join(map(fmt, [b[2], b[1], b[0]])) + " Z"

    plate(key + "_base", group, shape(1, -1), "bronze", 0, 1.3)
    wire(key + "_leading_edge", group, cubic(flank(1)), "gold", 1.31, 0.86, 0.27)
    wire(key + "_shadow_edge", group, cubic(flank(-1)), "gilt", 1.28, 0.6, 0.18)
    plate(key + "_field", group, shape(0.92, -0.94, True), shade, 1.25, 0.36)
    plate(key + "_glaze", group, shape(0.85, 0.03, True), tint, 1.59, 0.18)
    wire(key + "_rib", group, cubic(flank(0.04)), "bright", 1.78, "$vein", 0.092)
    if flourish:
        wire(key + "_silk", group, cubic(flank(-0.59)), "gold", 1.68, 0.29, 0.07)
        for i in range(3):
            p = point(flank(0.5), 0.44 + 0.065 * i)
            bead(key + f"_seed_{i}", group, "bright", p, 1.76, 0.46 - i * 0.085)


part("vane")
# Laid from the outer crown down to the quill tip.
left = [
    ((1, 9), (-14, -49), 6, "jade", "sea"),
    ((1, 17), (-28, -40), 8, "ink", "indigo"),
    ((0, 26), (-39, -28), 8, "sea", "teal"),
    ((-1, 36), (-42, -9), 8, "jade", "sea"),
    ((-4, 46), (-43, 6), 7.8, "indigo", "sea"),
    ((-9, 56), (-42, 14), 7, "sea", "teal"),
    ((-16, 65), (-43, 32), 6, "jade", "sea"),
    ((-24, 72), (-51, 50), 5.2, "ink", "indigo"),
]
right = [
    ((0, 10), (33, -43), 7, "indigo", "sea"),
    ((1, 19), (45, -36), 8, "sea", "teal"),
    ((1, 27), (44, -17), 8, "jade", "sea"),
    ((0, 38), (46, -9), 8, "indigo", "sea"),
    ((-4, 47), (42, 11), 7, "jade", "teal"),
    ((-9, 56), (31, 26), 7, "sea", "teal"),
    ((-15, 64), (23, 40), 6, "ink", "indigo"),
    ((-24, 73), (9, 52), 5.7, "indigo", "sea"),
]
for side, blades in enumerate((left, right)):
    for i, (root, tip, width, shade, tint) in enumerate(blades):
        key = ("west" if not side else "east") + f"_{i + 1}"
        barb(
            key,
            root,
            tip,
            width,
            4.7 - i * 0.72,
            shade,
            tint,
            (1 if side else -1) * (3.8 + i % 3 * 2.7),
            i % 2 == 0,
        )

# Rachis descends in a single stroke. The gold over dark enamel is tapered.
stem = part("rachis")
plate("quill", stem, "M-3 15 C4 65 -40 65 -48 104 C-33 74 9 67 5 16 Z", "bronze", 0, 4)
for key, path, material, z, r, end in [
    ("stem_face", "M0 16 C6 66 -37 68 -48 104", "gold", 4, 3.8, 0.26),
    ("stem_flute", "M0 16 C6 66 -37 68 -47.7 103", "ink", 5.75, 2, 0.12),
    ("stem_rail", "M0 16 C6 66 -37 68 -47 102", "bright", 6.82, "$ridge", 0.08),
    (
        "heel_scroll",
        "M-39 89 C-27 71 1 77 -1 61 C-2 53 -11 56 -10 61 C-10 65 -6 65 -6 62",
        "gold",
        4.6,
        1.12,
        0.33,
    ),
    (
        "toe_scroll",
        "M-40 90 C-29 75 -43 73 -46 65 Q-48 59 -42 58 C-39 58 -38 62 -41 62",
        "gold",
        4.8,
        1,
        0.28,
    ),
]:
    wire(key, stem, path, material, z, r, end)

# Cut the central eye as nested teardrops. The gaps between arcs carry
# gold spandrels and small seed pearls rather than a texture.
eye = part("eye")


def droplet(k):
    return (
        cubic([(p * k, q * k) for p, q in [(0, 37), (-37, 5), (-22, -21), (16, -49)]])
        + " C"
        + " ".join(fmt((p * k, q * k)) for p, q in [(11, -29), (47, -6), (0, 37)])
        + " Z"
    )


for i, (k, metal, trim, z) in enumerate(
    [
        (1, "bronze", "gold", 5.3),
        (0.93, "sea", "bright", 6.5),
        (0.79, "indigo", "gold", 7.4),
        (0.7, "ink", "gilt", 8.4),
    ]
):
    path = droplet(k)
    plate(f"iris_{i}", eye, path, metal, z, 1.3)
    wire(f"iris_{i}_lip", eye, path, trim, z + 1.3, 0.77 if i % 2 == 0 else 0.44)
for side, control in enumerate(
    [
        [(0, 37), (-37, 5), (-22, -21), (16, -49)],
        [(0, 37), (47, -6), (11, -29), (16, -49)],
    ]
):
    for i in range(17):
        t = 0.16 + i * 0.037
        p = point(control, t)
        if i % 2 == 0:
            wire(
                f"cloison_{side}_{i}",
                eye,
                "M" + fmt(mix((0, 0), p, 0.79)) + " L" + fmt(mix((0, 0), p, 0.93)),
                "gold",
                8.04,
                0.34,
                0.17,
            )
        else:
            bead(f"seed_{side}_{i}", eye, "bright", mix((0, 0), p, 0.86), 7.84, 0.55)

wire("eye_tail", eye, "M-9 12 Q-1 24 0 30 Q2 21 9 13", "gold", 9.76, 0.53, 0.23)
wire(
    "eye_curl",
    eye,
    "M-12 -7 C-6 -19 8 -20 8 -29 C6 -22 14 -14 11 -10",
    "bright",
    9.78,
    0.52,
    0.21,
)
gem("iris_star", eye, "opal", (6, -20), 9.9, 2.4, 3.2, 8)
gem("iris_drop", eye, "opal", (0, 20), 9.9, 2.2, 3.2, 8)

mount = part("mount", parent=eye)
ring(
    "bezel",
    mount,
    "gold",
    (0, 0),
    9.45,
    [
        (10, -2),
        (14, -1),
        (15, 0),
        (15, 1),
        (14.6, 1.5),
        (12, 1.5),
        (11.5, 2.5),
        (11, 2.6),
        (10.5, 1.8),
    ],
)
ring(
    "bezel_recess",
    mount,
    "ink",
    (0, 0),
    10.85,
    [(12.6, 0), (14.3, 0), (14, 0.35), (12.8, 0.35)],
)
for i in range(30):
    angle = tau * i / 30
    p = 13.45 * cos(angle), 13.45 * sin(angle)
    if i % 5:
        bead(f"curl_{i}", mount, "bright", p, 11.2, 0.51)
    else:
        gem(f"sapphire_{i}", mount, "sapphire", p, 11.25, 1.18, 1.8)
        wire(
            f"claw_{i}",
            mount,
            "M" + fmt(mix((0, 0), p, 0.91)) + " L" + fmt(mix((0, 0), p, 0.735)),
            "gold",
            12.35,
            0.96,
            0.42,
        )
gem("opal", mount, "opal", (0, 0), 11.88, "$jewel", 12, 16)

doc = {
    "version": 1,
    "id": "plume",
    "name": "Keeper's Quill",
    "brief": "A detachable peacock feather brooch for the Night Clerk. Trace the quill from the carved heel to the opal at its eye.",
    "provenance": {"kind": "designed", "authoring": "scripts/author/plume.py"},
    "parameters": {
        "jewel": {"value": 0.0105, "unit": "m", "min": 0.004, "max": 0.012, "description": "Radius of the central opal, in metres. Above about 10.5 mm the opal crosses the bezel: measure the opal-bezel clearance."},
        "vein": {"value": 0.00047, "unit": "m", "min": 0.0002, "max": 0.001, "description": "Radius of the tapered rib wires, in metres."},
        "ridge": {"value": 0.00105, "unit": "m", "min": 0.0006, "max": 0.0016, "description": "Radius of the central shaft wire, in metres."},
    },
    "materials": materials,
    "parts": parts,
}
OUT.write_text(json.dumps(doc, ensure_ascii=False, indent=2) + "\n")
