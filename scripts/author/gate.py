"""Regenerate the editable Observatory Gate. Run with Python 3 from any directory."""

import json
from math import cos, pi, radians, sin, sqrt
from pathlib import Path
from random import Random

rng = Random(231)
parts = []
recipes = {}
materials = {}
for key, rgb, metal, rough in [
    ("limestone", "efdaba", 0, 0.78),
    ("ashlar", "c4b397", 0, 0.79),
    ("marl", "b99472", 0, 0.78),
    ("sandstone", "edbd7c", 0, 0.74),
    ("shadow", "65513e", 0.1, 0.64),
    ("basalt", "142034", 0.14, 0.62),
    ("enamel", "12497a", 0.26, 0.42),
    ("copper", "115069", 0.35, 0.4),
    ("brass", "d5822b", 0.69, 0.32),
    ("gold", "ffbd45", 0.75, 0.26),
    ("gilt", "ffe495", 0.72, 0.23),
    ("bronze", "743712", 0.63, 0.43),
    ("glass", "09dbf4", 0.16, 0.14),
    ("sapphire", "168bd8", 0.22, 0.13),
    ("amber", "ffe89c", 0.06, 0.21),
    ("velvet", "123c71", 0.02, 0.76),
    ("ivy", "718822", 0, 0.78),
    ("sprouts", "b3be2c", 0, 0.79),
    ("moss", "465219", 0, 0.9),
    ("russet", "d55217", 0, 0.83),
]:
    materials[key] = {
        "color": [c / 255 for c in bytes.fromhex(rgb)],
        "metallic": metal,
        "roughness": rough,
    }

for name in ["limestone", "ashlar", "marl", "sandstone", "shadow"]:
    materials[name].update(grain=0.82)
for name in ["brass", "gold", "gilt", "bronze", "copper", "enamel", "basalt"]:
    materials[name].update(smooth=True, grain=0.29)
materials["glass"].update(transmission=0.54, emission=0.13)
materials["amber"].update(transmission=0.23, emission=0.69)
materials["sapphire"].update(transmission=0.57, emission=0.09, metallic=0.11)


def bevel(points, depth, width):
    return {"kind": "bevel", "profile": points, "depth": depth, "width": width}


def node(key, parent=None, mat=None, shape=None, pos=None, rot=None, scale=None):
    item = {"id": key, "name": key.replace("_", " ").capitalize()}
    if parent:
        item.update(parent=parent)
    if mat:
        item.update(material=mat, shape=shape)
    if pos:
        item.update(position=pos)
    if rot:
        item.update(rotation=rot)
    if scale:
        item.update(scale=scale)
    parts.append(item)
    return key


def recipe(key, shape):
    recipes[key] = {"parameters": {}, "shape": shape}
    return {"recipe": key}


def extrude(points, depth):
    return {"kind": "extrude", "profile": points, "depth": depth}


def lathe(points, n=72):
    return {"kind": "lathe", "profile": points, "segments": n}


def wire(path, r=0.015, sub=3, loop=False):
    return {"kind": "sweep", "path": path, "radius": r, "subdivisions": sub, "closed": loop}


def radial(shape, count, r=0, phase=0):
    return {
        "kind": "radial",
        "count": count,
        "motif": shape,
        "offset": [r, 0, 0],
        "phase_degrees": phase,
    }


def gem(r, d, n=10):
    return {"kind": "gem", "radius": r, "depth": d, "sides": n}


def ring(r, w, h, n=80):
    return lathe(
        [
            (r - w, -h),
            (r + w, -h),
            (r + w, h * 0.48),
            (r + w * 0.65, h),
            (r - w * 0.72, h),
            (r - w, h * 0.54),
        ],
        n,
    )


def pillar(points, n=4):
    return lathe([(x * sqrt(2) if n == 4 else x, y) for x, y in points], n)


def square(w, h, d):
    return extrude([(-w, -h), (w, -h), (w, h), (-w, h)], d)


def collection():
    return {"kind": "surface", "positions": [], "indices": []}


def relief(mesh, outline, front, back):
    """Two fans over a common perimeter, CCW seen from the front."""
    start = len(mesh["positions"])
    mesh["positions"].extend([front, back, *outline])
    for i in range(len(outline)):
        a, b = start + 2 + i, start + 2 + (i + 1) % len(outline)
        mesh["indices"].extend([(start, a, b), (start + 1, b, a)])


def ray(w, inner, outer, z):
    mesh = collection()
    k = inner + (outer - inner) * 0.27
    relief(
        mesh,
        [(inner, 0, 0), (k, -w, 0), (outer, 0, 0), (k, w, 0)],
        (k, 0, z),
        (k, 0, -0.024),
    )
    return mesh


# Layers of weathered flagstones. The running joint and edge wear vary by course.
node("steps")
for level in range(3):
    half = 4.82 - 0.115 * level
    front = 1.94 - 0.355 * level
    row = "tread" + str(level + 1)
    node(
        row,
        "steps",
        "shadow",
        square(half - 0.08, 0.055, front + 1.46),
        (0, level * 0.18 + 0.086, -1.55),
    )
    node(
        "lip" + str(level + 1),
        row,
        "gold",
        square(half - 0.052, 0.015, 0.05),
        (0, 0.037, front + 1.538),
    )
    slabs = [collection(), collection()]
    n = 11 - level % 2
    for i in range(n):
        slab = slabs[rng.randrange(2)]
        a = -half + 2 * half * i / n + 0.004
        b = -half + 2 * half * (i + 1) / n - 0.004
        chips = [rng.uniform(0.016, 0.09) for _ in range(4)]
        h = rng.uniform(0.078, 0.095)
        start = len(slab["positions"])
        for y, s in [(-0.086, 0.024), (-0.052, 0), (0.05, 0), (h, 0.026)]:
            x, X = a + s, b - s
            z, Z = s, front + 1.55 - s
            slab["positions"].extend(
                [
                    (x, y, z + chips[0]),
                    (x, y, Z - chips[1]),
                    (x + chips[1], y, Z),
                    (X - chips[2], y, Z),
                    (X, y, Z - chips[2]),
                    (X, y, z + chips[3]),
                    (X - chips[3], y, z),
                    (x + chips[0], y, z),
                ]
            )
        for j in range(24):
            u, v = start + j, start + j // 8 * 8 + (j + 1) % 8
            slab["indices"].extend([(u, v, v + 8), (u, v + 8, u + 8)])
        for j in range(1, 7):
            slab["indices"].extend(
                [
                    (start, start + j + 1, start + j),
                    (start + 24, start + 24 + j, start + 25 + j),
                ]
            )
    for mat, slab in zip(["ashlar", "limestone"], slabs):
        node(row + "_" + mat, row, mat, slab)

vertical = (-90, 0, 0)
sq = (-90, 0, 45)


# Fluted stone piers and carved bronze recesses.
def piers(side, s):
    node(side, pos=(s * 2.045, 0.54, 0))

    def add(key, mat, shape, pos=None, rot=None, scale=None):
        return node(side + "_" + key, side, mat, recipe("pier_" + key, shape), pos, rot, scale)

    def mould(key, mat, points):
        add(key, mat, pillar(points), None, sq)

    mould(
        "foot",
        "ashlar",
        [
            (0, 0),
            (0.83, 0),
            (0.83, 0.1),
            (0.795, 0.137),
            (0.795, 0.205),
            (0.736, 0.245),
            (0.69, 0.34),
            (0.69, 0.43),
            (0.65, 0.46),
            (0.65, 1.01),
            (0.69, 1.08),
            (0.722, 1.1),
            (0.722, 1.18),
            (0.66, 1.22),
            (0, 1.22),
        ],
    )
    mould(
        "plate",
        "limestone",
        [
            (0, 1.21),
            (0.68, 1.21),
            (0.68, 1.25),
            (0.714, 1.28),
            (0.714, 1.4),
            (0.661, 1.44),
            (0.58, 1.47),
            (0, 1.47),
        ],
    )
    mould(
        "plinth",
        "brass",
        [
            (0.62, 0.35),
            (0.7, 0.35),
            (0.714, 0.38),
            (0.699, 0.401),
            (0.676, 0.419),
            (0.676, 1.025),
            (0.693, 1.04),
            (0.705, 1.075),
            (0.62, 1.075),
        ],
    )
    mould("panel", "shadow", [(0.6, 0.433), (0.683, 0.433), (0.683, 0.999), (0.6, 0.999)])
    add(
        "volutes",
        "gold",
        radial(
            wire(
                [
                    (-0.69, u, v)
                    for u, v in [
                        (-0.485, 0.61),
                        (-0.514, 0.695),
                        (-0.456, 0.792),
                        (-0.352, 0.775),
                        (-0.32, 0.68),
                        (-0.4, 0.64),
                        (-0.426, 0.682),
                        (-0.399, 0.711),
                        (-0.37, 0.66),
                        (-0.27, 0.555),
                        (-0.12, 0.541),
                        (0, 0.67),
                        (0.125, 0.899),
                        (0.235, 0.925),
                        (0.325, 0.865),
                        (0.29, 0.775),
                        (0.22, 0.805),
                        (0.26, 0.837),
                        (0.365, 0.896),
                        (0.476, 0.823),
                        (0.517, 0.653),
                        (0.603, 0.544),
                    ]
                ],
                0.028,
                4,
            ),
            4,
        ),
        None,
        vertical,
    )
    add(
        "plinth_boss",
        "brass",
        ring(0.201, 0.026, 0.032, 4),
        (0, 0.722, 0.707),
        None,
        (1.13, 1.19, 1),
    )
    add(
        "plinth_topaz",
        "glass",
        gem(0.127, 0.18, 4),
        (0, 0.722, 0.717),
        None,
        (1, 1.21, 1),
    )
    mould(
        "column",
        "limestone",
        [
            (0, 1.463),
            (0.578, 1.463),
            (0.578, 1.575),
            (0.512, 1.661),
            (0.512, 3.994),
            (0.55, 4.07),
            (0.55, 4.14),
            (0, 4.14),
        ],
    )
    add(
        "flutes",
        "ashlar",
        radial(
            pillar(
                [
                    (0, 1.56),
                    (0.124, 1.56),
                    (0.124, 1.68),
                    (0.102, 1.73),
                    (0.102, 3.948),
                    (0.128, 4.05),
                    (0.128, 4.125),
                    (0, 4.125),
                ],
                8,
            ),
            4,
            0.642,
            45,
        ),
        None,
        vertical,
    )
    add(
        "fillets",
        "gold",
        radial(wire([(0.563, 0.43, 1.63), (0.562, 0.43, 3.994)], 0.017, 1), 4),
        None,
        vertical,
    )
    add(
        "inlay",
        "marl",
        radial(
            wire(
                [
                    (0.51, -0.246, 1.628),
                    (0.51, -0.26, 3.998),
                    (0.51, 0.26, 3.998),
                    (0.51, 0.246, 1.628),
                ],
                0.041,
                1,
                True,
            ),
            4,
        ),
        None,
        vertical,
    )
    leaf = [
        (0, 1.651),
        (-0.141, 1.851),
        (-0.158, 2.073),
        (-0.067, 2.12),
        (-0.057, 2.018),
        (-0.176, 2.071),
        (0, 2.458),
        (0.18, 2.746),
        (0.155, 2.958),
        (0.053, 3.048),
        (0.088, 2.926),
        (0.187, 3.026),
        (0, 3.329),
        (-0.183, 3.606),
        (-0.083, 3.777),
        (0.006, 3.634),
        (-0.076, 3.621),
        (-0.151, 3.797),
        (0, 3.984),
    ]
    add(
        "tracery",
        "brass",
        radial(
            wire(
                [(0.527, u, v) for u, v in leaf] + [(0.527, -u, v) for u, v in leaf[-2:0:-1]],
                0.017,
                4,
                True,
            ),
            4,
        ),
        None,
        vertical,
    )
    mould(
        "capital",
        "limestone",
        [
            (0, 4.088),
            (0.583, 4.088),
            (0.615, 4.125),
            (0.615, 4.193),
            (0.642, 4.215),
            (0.642, 4.337),
            (0.567, 4.39),
            (0.565, 4.57),
            (0.608, 4.668),
            (0.689, 4.743),
            (0.689, 4.836),
            (0.751, 4.884),
            (0.751, 5.032),
            (0.712, 5.06),
            (0, 5.06),
        ],
    )
    mould(
        "band",
        "brass",
        [
            (0.532, 4.021),
            (0.561, 4.021),
            (0.583, 4.057),
            (0.583, 4.111),
            (0.545, 4.116),
        ],
    )
    mould(
        "abacus",
        "gold",
        [
            (0.573, 4.69),
            (0.641, 4.69),
            (0.657, 4.728),
            (0.703, 4.754),
            (0.703, 4.785),
            (0.573, 4.785),
        ],
    )
    add(
        "corbels",
        "sandstone",
        radial(
            wire(
                [
                    (0.61, -0.51, 4.716),
                    (0.567, -0.343, 4.405),
                    (0.587, -0.214, 4.513),
                    (0.59, -0.34, 4.611),
                    (0.575, 0, 4.321),
                    (0.59, 0.34, 4.611),
                    (0.587, 0.214, 4.513),
                    (0.567, 0.343, 4.405),
                    (0.61, 0.51, 4.716),
                ],
                0.045,
                5,
            ),
            4,
        ),
        None,
        vertical,
    )
    # The banner folds forward over the ledge. Its border follows the cloth.
    add("rod", "gold", wire([(-0.55, 4.067, 0.705), (0.55, 4.067, 0.705)], 0.032, 1))
    # Profiled velvet hangs from a short rail. The two thicknesses
    # of the folded cut edge meet at the central point below the badge.
    border = [
        (-0.337, 4.083, 0.752),
        (-0.337, 2.4, 0.752),
        (0, 2.095, 0.752),
        (0.337, 2.4, 0.752),
        (0.337, 4.083, 0.752),
    ]
    contour = [
        (-0.337, 0.736),
        (-0.255, 0.713),
        (-0.187, 0.741),
        (-0.145, 0.733),
        (-0.045, 0.755),
        (0.126, 0.736),
        (0.203, 0.759),
        (0.247, 0.741),
        (0.337, 0.736),
    ]
    ribbon = {
        "kind": "profile_sweep",
        "profile": contour + [(x, y - 0.022) for x, y in contour[::-1]],
        "path": [(0, 4.101, 0), (0, 2.385, 0)],
        "up": [0, 0, 1],
    }
    add("sash", "velvet", ribbon)
    add(
        "point",
        "velvet",
        extrude([(-0.337, 2.401), (0.337, 2.401), (0, 2.095)], 0.038),
        (0, 0, 0.706),
    )
    add("embroidery", "gold", wire(border, 0.017, 1))
    add(
        "hem",
        "gilt",
        wire(border, 0.006, 1),
        (0, 0.066, 0.013),
        None,
        (0.892, 0.994, 1),
    )
    add(
        "sunburst",
        "gold",
        radial(ray(0.037, 0.013, 0.224, 0.031), 8),
        (0, 3.04, 0.778),
        None,
        (1, 1.323, 1),
    )
    add(
        "anthemion",
        "gilt",
        radial(ray(0.013, 0.105, 0.23, 0.024), 8, 0, 22.5),
        (0, 3.04, 0.777),
    )
    add("halo", "gilt", ring(0.141, 0.009, 0.014), (0, 3.04, 0.778))
    add(
        "spear",
        "gold",
        radial(ray(0.017, 0.136, 0.693, 0.024), 2, 0, 90),
        (0, 3.04, 0.771),
    )
    add("jewel", "glass", gem(0.048, 0.086, 8), (0, 3.04, 0.81))
    add(
        "tassel",
        "gold",
        pillar(
            [
                (0, 2.008),
                (0.055, 2.024),
                (0.024, 2.065),
                (0.045, 2.087),
                (0.018, 2.161),
                (0, 2.161),
            ],
            10,
        ),
        (0, 0, 0.731),
        vertical,
    )

    # A bronze temple lynx guards each recess.
    def stroke(x, y, z, a, b, c, angle=0):
        return {"center": [x, y, z], "radii": [a, b, c], "blend": 0.012, "rotation": [angle, 0, 0]}

    body = [
        stroke(0, 0.176, 0, 0.109, 0.177, 0.093, 14),
        stroke(0, 0.359, 0.04, 0.082, 0.117, 0.077, 12),
        stroke(0, 0.444, 0.071, 0.104, 0.094, 0.084),
        stroke(0, 0.412, 0.138, 0.059, 0.039, 0.037),
    ]
    for sign in (-1, 1):
        body.extend(
            [
                stroke(sign * 0.09, 0.109, -0.036, 0.067, 0.112, 0.091, -9),
                stroke(sign * 0.052, 0.024, 0.098, 0.039, 0.024, 0.051),
                stroke(sign * 0.052, 0.15, 0.074, 0.032, 0.136, 0.035, -6),
            ]
        )
    cat = add(
        "lynx",
        "gold",
        {"kind": "volume", "resolution": 28, "strokes": body},
        (0, 1.468, 0.649),
        (0, -s * 19, 0),
    )
    for sign in (-1, 1):
        node(
            cat + "_ear_" + str(sign),
            cat,
            "gold",
            lathe([(0, 0), (0.05, 0), (0.037, 0.059), (0, 0.128)], 6),
            (sign * 0.065, 0.464, 0.067),
            (-90, 0, 0),
        )
        node(
            cat + "_eye_" + str(sign),
            cat,
            "sapphire",
            gem(0.016, 0.017, 6),
            (sign * 0.041, 0.469, 0.146),
        )
    node(
        cat + "_collar",
        cat,
        "bronze",
        ring(0.086, 0.012, 0.021, 24),
        (0, 0.351, 0.042),
        vertical,
    )
    node(
        cat + "_tail",
        cat,
        "gold",
        wire(
            [
                (-0.083, 0.071, -0.06),
                (-0.201, 0.035, -0.057),
                (-0.265, 0.082, -0.042),
                (-0.234, 0.137, -0.012),
                (-0.201, 0.102, 0.017),
            ],
            0.021,
            5,
        ),
    )
    for i, y in enumerate([4.21, 4.796]):
        add(
            "frame" + str(i),
            "gold",
            ring(0.236, 0.043, 0.045, 4),
            (0, y, 0.775),
            None,
            (0.864, 1.25, 1),
        )
        add(
            "facet" + str(i),
            "glass",
            gem(0.167, 0.18, 4),
            (0, y, 0.777),
            None,
            (0.844, 1.313, 1),
        )


for side, s in [("west", -1), ("east", 1)]:
    piers(side, s)


# A pair of watchtowers climbs behind each pier. The camera can see
# through the cage tracery from all eight sides of each lantern.
def tower(t, x, z, height, r):
    node(t, pos=(x, 0.54, z), scale=(r, height, r))

    def add(key, mat, shape, pos=None, rot=vertical, scale=None):
        return node(t + "_" + key, t, mat, recipe("tower_" + key, shape), pos, rot, scale)

    add(
        "foot",
        "ashlar",
        pillar(
            [
                (0, 0),
                (0.617, 0),
                (0.617, 0.127),
                (0.551, 0.191),
                (0.551, 0.289),
                (0.463, 0.361),
                (0.463, 1.043),
                (0.51, 1.104),
                (0.51, 1.265),
                (0.458, 1.297),
                (0, 1.297),
            ]
        ),
        None,
        sq,
    )
    add(
        "plate",
        "brass",
        pillar(
            [
                (0, 0.279),
                (0.549, 0.279),
                (0.553, 0.312),
                (0.475, 0.389),
                (0.475, 0.426),
                (0.411, 0.443),
                (0.411, 0.946),
                (0.49, 0.977),
                (0.49, 1.042),
                (0, 1.06),
            ]
        ),
        None,
        sq,
    )
    add(
        "column",
        "copper",
        pillar(
            [
                (0, 1.277),
                (0.431, 1.277),
                (0.431, 1.388),
                (0.366, 1.432),
                (0.366, 3.519),
                (0.402, 3.596),
                (0.402, 3.697),
                (0, 3.697),
            ],
            8,
        ),
    )
    add(
        "flutes",
        "gold",
        radial(
            pillar(
                [
                    (0, 1.32),
                    (0.041, 1.32),
                    (0.041, 1.461),
                    (0.023, 1.55),
                    (0.023, 3.458),
                    (0.04, 3.502),
                    (0.041, 3.642),
                    (0, 3.642),
                ],
                8,
            ),
            8,
            0.366,
        ),
    )
    add(
        "lozenges",
        "brass",
        radial(
            wire(
                [
                    (0.355, u, v)
                    for u, v in [
                        (0, 1.42),
                        (-0.093, 1.87),
                        (0, 2.52),
                        (-0.101, 3.117),
                        (0, 3.586),
                        (0.101, 3.117),
                        (0, 2.52),
                        (0.093, 1.87),
                    ]
                ],
                0.018,
                2,
                True,
            ),
            8,
            0,
            22.5,
        ),
    )
    add(
        "capital",
        "limestone",
        pillar(
            [
                (0, 3.589),
                (0.398, 3.589),
                (0.491, 3.689),
                (0.491, 3.751),
                (0.441, 3.799),
                (0.441, 3.871),
                (0.516, 3.922),
                (0.516, 4.088),
                (0.457, 4.132),
                (0, 4.132),
            ],
            8,
        ),
    )
    add(
        "band",
        "gold",
        pillar(
            [
                (0, 4.12),
                (0.462, 4.12),
                (0.479, 4.158),
                (0.451, 4.201),
                (0.414, 4.212),
                (0.419, 4.323),
                (0, 4.323),
            ],
            8,
        ),
    )
    add(
        "lantern",
        "amber",
        pillar(
            [
                (0, 4.31),
                (0.299, 4.31),
                (0.338, 4.698),
                (0.318, 4.834),
                (0.282, 4.992),
                (0, 5.067),
            ],
            8,
        ),
    )
    add(
        "cage",
        "bronze",
        radial(
            wire(
                [
                    (0.408, 0, 4.255),
                    (0.391, 0, 4.596),
                    (0.406, 0, 4.944),
                    (0.461, 0, 5.137),
                ],
                0.033,
            ),
            8,
        ),
    )
    add(
        "lattice",
        "gold",
        radial(
            wire(
                [
                    (0.36, u, v)
                    for u, v in [
                        (-0.146, 4.274),
                        (0, 4.632),
                        (0.145, 4.886),
                        (0, 5.087),
                        (-0.145, 4.886),
                        (0, 4.632),
                        (0.146, 4.274),
                    ]
                ],
                0.016,
            ),
            8,
            0,
            22.5,
        ),
    )
    add(
        "eaves",
        "brass",
        pillar(
            [
                (0, 5.012),
                (0.404, 5.012),
                (0.414, 5.063),
                (0.528, 5.139),
                (0.528, 5.165),
                (0.556, 5.19),
                (0, 5.207),
            ],
            8,
        ),
    )
    roof = [(0, 0), (0.582, 0), (0.582, 0.061)]

    def f(u):
        return 0.476 * (1 - u) ** 1.85 + 0.067

    for i in range(10):
        u = (i + 1) / 10
        roof.extend([(f(u), 0.061 + u * 1.065), (f(u) + 0.015, 0.071 + u * 1.065)])
    roof.append((0, 1.177))
    add("roof", "copper", pillar(roof, 8), (0, 5.196, 0), vertical, (1, 1, "$spire"))
    add(
        "ridges",
        "gold",
        radial(
            wire([(f(i / 10) + 0.013, 0, 0.063 + i * 0.1065) for i in range(11)], 0.014),
            8,
        ),
        (0, 5.196, 0),
        vertical,
        (1, 1, "$spire"),
    )
    add(
        "tip",
        "gold",
        pillar(
            [
                (0, 0),
                (0.097, 0.024),
                (0.128, 0.068),
                (0.068, 0.102),
                (0.041, 0.185),
                (0.071, 0.23),
                (0.07, 0.256),
                (0.047, 0.268),
                (0.078, 0.318),
                (0, 0.741),
            ],
            8,
        ),
        (0, {"param": "spire", "scale": 1.1, "offset": 5.196}, 0),
    )
    add(
        "window",
        "basalt",
        ring(0.241, 0.096, 0.03, 4),
        (0, 0.741, 0.489),
        None,
        (1, 1.22, 1),
    )
    add("facet", "glass", gem(0.145, 0.173, 4), (0, 0.741, 0.508), None, (1, 1.25, 1))


for side, s in [("west", -1), ("east", 1)]:
    tower(side + "_wing", s * 3.562, 0.04, 0.893, 0.925)
    tower(side + "_high", s * 2.931, -0.912, 1.201, 1.008)

# Fifteen dressed stones supported by an inner and outer band of enamel.
node("arch", pos=(0, 5.6, 0))


def arc(r, n=72):
    return [(r * cos(i * pi / n), r * sin(i * pi / n)) for i in range(n + 1)]


for name, inner, outer, z, mat in [
    ("outer_band", 2.55, 2.745, 0.656, "basalt"),
    ("inner_band", 1.375, 1.586, 0.673, "enamel"),
    ("voussoir_bed", 1.575, 2.589, 0.457, "shadow"),
    ("outer_inlay", 2.603, 2.688, 0.675, "copper"),
]:
    # Local +X points inward on a counterclockwise sweep. This also keeps
    # triangles short at large capture sizes and under grazing light.
    r = (inner + outer) / 2
    w = (outer - inner) / 2
    section = [
        (-w, -z + 0.013),
        (-w + 0.012, -z),
        (w - 0.012, -z),
        (w, -z + 0.013),
        (w, z - 0.013),
        (w - 0.012, z),
        (-w + 0.012, z),
        (-w, z - 0.013),
    ]
    node(
        name,
        "arch",
        mat,
        {
            "kind": "profile_sweep",
            "path": [(x, y, 0) for x, y in arc(r)],
            "up": [0, 0, 1],
            "profile": section,
        },
    )
for i, (r, z, w) in enumerate(
    [
        (1.379, 0.681, 0.034),
        (1.442, 0.683, 0.012),
        (1.572, 0.662, 0.037),
        (1.625, 0.591, 0.015),
        (2.509, 0.591, 0.014),
        (2.574, 0.651, 0.036),
        (2.699, 0.675, 0.017),
        (2.745, 0.639, 0.034),
        (2.742, 0.098, 0.027),
        (2.742, -0.598, 0.033),
        (1.37, -0.652, 0.031),
    ]
):
    node(
        "bead_" + str(i + 1),
        "arch",
        "gold" if i % 2 == 0 else "brass",
        wire([(x, y, z) for x, y in arc(r)], {"param": "trim", "scale": w / 0.024}, 1),
    )
stones = recipe(
    "voussoir",
    bevel(
        [
            (1.567, -0.145),
            (1.594, -0.156),
            (2.514, -0.255),
            (2.601, -0.212),
            (2.601, 0.212),
            (2.514, 0.255),
            (1.594, 0.156),
            (1.567, 0.145),
        ],
        1.201,
        0.017,
    ),
)
boss = recipe(
    "lozenge",
    lathe(
        [
            (0, 0),
            (0.305, 0),
            (0.315, 0.041),
            (0.284, 0.063),
            (0.237, 0.066),
            (0.223, 0.09),
            (0.201, 0.09),
            (0.193, 0.063),
            (0, 0.063),
        ],
        4,
    ),
)
lens = recipe("turquoise", gem(0.175, 0.161, 4))
for i in range(15):
    theta = i * 12 + 6
    stone = node(
        "stone_" + str(i + 1),
        "arch",
        ["sandstone", "marl", "sandstone", "limestone"][i % 4],
        stones,
        (0, 0, -0.6 + rng.uniform(-0.009, 0.007)),
        (0, 0, theta),
    )

    node(
        "springer_" + str(i + 1),
        stone,
        "brass",
        recipe(
            "arch_border",
            wire(
                [
                    (x, y, 1.203)
                    for x, y in [
                        (1.638, -0.14),
                        (2.493, -0.237),
                        (2.509, 0.235),
                        (1.638, 0.14),
                    ]
                ],
                0.008,
                1,
                True,
            ),
        ),
    )
    node(
        "casing_" + str(i + 1),
        stone,
        "brass",
        recipe(
            "arch_casing",
            wire(
                [(2.734, 0.253, z) for z in [-0.005, 0.086, 0.451, 0.817, 1.135, 1.198]],
                0.016,
                1,
            ),
        ),
    )
    node(
        "rosette_" + str(i + 1),
        stone,
        "gold",
        recipe(
            "arch_fret",
            wire(
                [
                    (2.752, y, z)
                    for y, z in [
                        (0, 0.082),
                        (-0.157, 0.32),
                        (-0.116, 0.445),
                        (-0.041, 0.41),
                        (-0.096, 0.372),
                        (-0.189, 0.618),
                        (0, 1.127),
                        (0.189, 0.618),
                        (0.096, 0.372),
                        (0.041, 0.41),
                        (0.116, 0.445),
                        (0.157, 0.32),
                    ]
                ],
                0.013,
                3,
                True,
            ),
        ),
    )
    node(
        "soffit_" + str(i + 1),
        stone,
        "gold",
        recipe(
            "arch_soffit",
            wire(
                [
                    (1.365, y, z)
                    for y, z in [
                        (0, 0.028),
                        (-0.114, 0.306),
                        (0.107, 0.628),
                        (-0.115, 0.957),
                        (0, 1.214),
                        (0.115, 0.957),
                        (-0.107, 0.628),
                        (0.114, 0.306),
                    ]
                ],
                0.011,
                4,
                True,
            ),
        ),
    )
    if i not in (6, 7, 8):
        node(
            "bed_" + str(i + 1),
            stone,
            "basalt",
            recipe(
                "arch_lozenge",
                bevel([(0.432, 0), (0, 0.206), (-0.432, 0), (0, -0.206)], 0.048, 0.013),
            ),
            (2.065, 0, 1.18),
        )
        node(
            "inlay_" + str(i + 1),
            stone,
            "gold",
            boss,
            (2.065, 0, 1.212),
            None,
            (1.187, 0.635, 1),
        )
        node(
            "lens_" + str(i + 1),
            stone,
            "glass",
            lens,
            (2.065, 0, 1.288),
            None,
            (1.171, 0.649, 1),
        )
for key, r, n, mat, z, w in [
    ("rivets", 2.634, 68, "gold", 0.683, 0.038),
    ("stars", 1.511, 52, "gilt", 0.675, 0.049),
    ("runes", 1.776, 15, "brass", 0.614, 0.054),
    ("crescents", 2.412, 15, "gold", 0.614, 0.058),
]:
    mesh = collection()
    for i in range(n):
        a = (i + 0.5) * pi / n

        def polar(x, y, h, r=r, a=a, z=z):
            return ((r + x) * cos(a) - y * sin(a), (r + x) * sin(a) + y * cos(a), z + h)

        relief(
            mesh,
            [
                polar(w, 0, 0),
                polar(0, w * 0.71, 0),
                polar(-w, 0, 0),
                polar(0, -w * 0.71, 0),
            ],
            polar(0, 0, 0.045),
            polar(0, 0, -0.043),
        )
    node(key, "arch", mat, mesh)

# The armillary ring turns independently of the compass rose and bob.
node("dial", "arch", pos=(0, 1.397, 0.903))


def dial(key, mat, shape, z=0, rot=None, scale=None):
    node(key, "dial", mat, shape, (0, 0, z), rot, scale)


dial(
    "axle",
    "bronze",
    lathe(
        [
            (0, -0.451),
            (0.222, -0.451),
            (0.144, -0.189),
            (0.139, -0.04),
            (0.367, 0.011),
            (0, 0.126),
        ],
        48,
    ),
)
dial("bezel", "brass", ring(1.09, 0.088, 0.096))
dial("enamel", "enamel", ring(1.093, 0.065, 0.028), 0.093)
dial("rim", "gold", ring(1.167, 0.021, 0.029), 0.104)
dial("reed", "gilt", ring(1.012, 0.024, 0.044), 0.103)
dial("marks", "gold", radial(ray(0.018, 1.039, 1.106, 0.02), 84, 0, 2.14), 0.125)
dial("seasons", "gilt", radial(ray(0.045, 0.941, 1.181, 0.05), 12), 0.143)
dial("signs", "glass", radial(gem(0.035, 0.047), 12, 1.082), 0.192)
dial("sky", "basalt", ring(0.642, 0.051, 0.041), -0.04)
dial("epicycle", "gold", ring(0.667, 0.019, 0.041), 0.004)
dial(
    "lace",
    "brass",
    {
        "kind": "rosette",
        "petals": 12,
        "radius": 0.787,
        "amplitude": 0.227,
        "wire_radius": 0.015,
        "lift": 0.021,
    },
    -0.059,
)
dial("spokes", "gold", radial(ray(0.093, 0.226, 0.766, 0.087), 12), 0.078)
dial("rays", "brass", radial(ray(0.049, 0.215, 0.566, 0.052), 12, 0, 15), 0.011)
dial("fixed_cross", "gilt", radial(ray(0.076, 0.29, 1.079, 0.104), 4), 0.123)
dial(
    "solar_plate",
    "copper",
    lathe([(0, 0), (0.368, 0), (0.411, 0.033), (0.348, 0.065), (0, 0.065)]),
    0.137,
)
dial("crown", "brass", ring(0.301, 0.042, 0.057), 0.208)
dial("pearls", "gilt", radial(gem(0.013, 0.032, 8), 48, 0.304), 0.266)
dial("eye", "glass", gem(0.27, 0.355, 12), 0.247)
dial("sun", "gold", ring(0.264, 0.014, 0.028), 0.255)
dial(
    "ecliptic",
    "gold",
    wire(
        [
            (
                0.349 * cos(i * pi / 32),
                1.097 * sin(i * pi / 32),
                -0.435 * cos(i * pi / 32),
            )
            for i in range(64)
        ],
        0.025,
        1,
        True,
    ),
    0.003,
    (0, 0, "$azimuth"),
)
dial(
    "pivots",
    "brass",
    radial(gem(0.078, 0.262), 2, 1.094, 90),
    0.113,
    (0, 0, "$azimuth"),
)
node(
    "crest",
    "dial",
    "gold",
    pillar(
        [
            (0, 1.121),
            (0.137, 1.177),
            (0.08, 1.248),
            (0.066, 1.286),
            (0.115, 1.312),
            (0, 1.578),
        ],
        8,
    ),
    None,
    vertical,
)
node(
    "line",
    "dial",
    "gold",
    wire(
        [(0, -1.15, 0), (0, {"param": "pendulum", "scale": -1, "offset": -1.15}, 0)],
        0.014,
        1,
    ),
)
node("eyelet", "dial", "gold", ring(0.076, 0.015, 0.022, 24), (0, -1.211, 0))
for i, s in enumerate([-1, 1]):
    node(
        "chain_" + str(i),
        "dial",
        "gold",
        wire(
            [
                (s * 0.926, -0.714, -0.055),
                (s * 0.778, -1.087, -0.049),
                (s * 0.54, -1.211, -0.096),
                (s * 0.434, -1.172, -0.058),
            ],
            0.009,
            7,
        ),
    )
    node(
        "drop_" + str(i),
        "dial",
        "gold",
        gem(0.038, 0.076, 4),
        (s * 0.58, -1.233, -0.093),
        None,
        (1, 1.56, 1),
    )
node(
    "weight",
    "dial",
    "sapphire",
    gem(0.151, 0.523, 7),
    (0, {"param": "pendulum", "scale": -1, "offset": -1.15}, 0),
    vertical,
)
node(
    "setting",
    "weight",
    "gold",
    lathe(
        [
            (0.088, 0.125),
            (0.132, 0.129),
            (0.136, 0.161),
            (0.069, 0.217),
            (0.096, 0.239),
            (0.055, 0.277),
            (0.028, 0.349),
            (0.012, 0.35),
        ],
        7,
    ),
)
node(
    "prongs",
    "weight",
    "gold",
    radial(
        wire(
            [
                (0.089, 0, 0.191),
                (0.152, 0, 0.039),
                (0.151, 0, -0.015),
                (0.009, 0, -0.284),
            ],
            0.009,
            1,
        ),
        7,
    ),
)


# The astrolabe hangs on three brass standoffs passing through the keystone.
for i, ang in enumerate((38, 90, 142)):
    x, y = 0.975 * cos(radians(ang)), 0.975 * sin(radians(ang))
    node(
        "anchor_" + str(i),
        "dial",
        "brass",
        lathe(
            [
                (0, -0.4),
                (0.126, -0.4),
                (0.126, -0.244),
                (0.062, -0.191),
                (0.062, -0.125),
                (0.143, -0.081),
                (0.141, -0.063),
                (0, -0.063),
            ],
            12,
        ),
        (x, y, 0),
    )

# Paired votive lights set on local outriggers, with an iron guard around each flame.
for side, sign in [("west", -1), ("east", 1)]:
    stand = node(side + "_votive", pos=(sign * 4.238, 0, 0.473))
    node(
        stand + "_foot",
        stand,
        "ashlar",
        pillar(
            [
                (0, 0),
                (0.459, 0),
                (0.459, 0.293),
                (0.423, 0.337),
                (0.376, 0.362),
                (0.376, 0.49),
                (0.321, 0.619),
                (0.321, 0.693),
                (0.272, 0.765),
                (0.272, 1.323),
                (0.337, 1.379),
                (0.337, 1.465),
                (0.281, 1.499),
                (0, 1.499),
            ]
        ),
        None,
        sq,
    )
    node(
        stand + "_rails",
        stand,
        "brass",
        radial(
            wire(
                [
                    (0.278, u, v)
                    for u, v in [
                        (0, 0.765),
                        (-0.157, 1.062),
                        (0, 1.323),
                        (0.157, 1.062),
                    ]
                ],
                0.016,
                1,
                True,
            ),
            4,
        ),
        None,
        vertical,
    )
    node(
        stand + "_emblem",
        stand,
        "sapphire",
        gem(0.089, 0.107, 4),
        (0, 1.063, 0.285),
        None,
        (1, 1.257, 1),
    )
    node(
        stand + "_tray",
        stand,
        "gold",
        pillar(
            [
                (0, 1.447),
                (0.291, 1.447),
                (0.291, 1.486),
                (0.206, 1.515),
                (0.214, 1.596),
                (0, 1.609),
            ],
            6,
        ),
        None,
        vertical,
    )
    node(
        stand + "_fire",
        stand,
        "amber",
        pillar([(0, 1.565), (0.14, 1.586), (0.178, 1.991), (0.145, 2.035), (0, 2.05)], 6),
        None,
        vertical,
    )
    node(
        stand + "_guard",
        stand,
        "bronze",
        radial(wire([(0.19, 0, 1.569), (0.223, 0, 2.041)], 0.02, 1), 6),
        None,
        vertical,
    )
    node(
        stand + "_glasswork",
        stand,
        "brass",
        radial(
            wire(
                [(0.176, -0.089, 1.596), (0.179, 0.093, 1.817), (0.181, -0.096, 2.053)],
                0.012,
                1,
            ),
            6,
            0,
            30,
        ),
        None,
        vertical,
    )
    node(
        stand + "_cap",
        stand,
        "bronze",
        pillar(
            [
                (0, 2.017),
                (0.256, 2.036),
                (0.264, 2.064),
                (0.158, 2.102),
                (0.035, 2.224),
                (0, 2.235),
            ],
            6,
        ),
        None,
        vertical,
    )
    node(
        stand + "_seams",
        stand,
        "gold",
        radial(wire([(0.252, 0, 2.063), (0.153, 0, 2.106), (0.038, 0, 2.218)], 0.009, 2), 6),
        None,
        vertical,
    )
    node(
        stand + "_finial",
        stand,
        "gold",
        pillar([(0, 2.179), (0.052, 2.21), (0.03, 2.245), (0.057, 2.283), (0, 2.39)], 8),
        None,
        vertical,
    )
    # Bronze buckles directly at the ends of the banner rails.
    for direction in [-1, 1]:
        pin = side + "_pin_" + str(direction)
        node(
            pin,
            side,
            "brass",
            wire(
                [
                    (0.478 * direction, 3.951, 0.541),
                    (0.478 * direction, 4.068, 0.703),
                    (0.478 * direction, 4.159, 0.654),
                ],
                0.03,
            ),
        )
        node(
            pin + "_stud",
            side,
            "gold",
            gem(0.065, 0.092, 6),
            (0.478 * direction, 4.067, 0.721),
        )
        node(
            pin + "_drop",
            side,
            "gold",
            lathe([(0, 0), (0.033, 0.12), (0.01, 0.159), (0.045, 0.191), (0, 0.257)], 8),
            (0.392 * direction, 3.829, 0.703),
            vertical,
        )

# Real folded leaves with three lobes, swept stems, scattered at uneven
# intervals on paths traced over the masonry. Keep the opposite pier readable.
ivy = collection()
outline = [
    (0, 0.27),
    (-0.32, 0.42),
    (-0.64, 0.377),
    (-0.721, 0.13),
    (-0.499, 0.04),
    (-0.648, -0.238),
    (-0.34, -0.265),
    (0, -0.991),
    (0.34, -0.265),
    (0.648, -0.238),
    (0.499, 0.04),
    (0.721, 0.13),
    (0.64, 0.377),
    (0.32, 0.42),
]
relief(
    ivy,
    [(x, y, 0.11 * abs(x) + y * 0.098) for x, y in outline],
    (0, -0.057, 0.195),
    (0, -0.057, -0.039),
)
leaf = recipe("ivy_leaf", ivy)
node("garden")


def foliage(parent, i, x, y, z, fall=False):
    hue = rng.choice(
        ["moss", "russet", "russet", "brass"] if fall else ["ivy", "ivy", "moss", "sprouts"]
    )
    r = rng.uniform(0.064, 0.142) if not fall else rng.uniform(0.048, 0.108)
    rot = (
        (-85, rng.uniform(-7, 7), rng.uniform(-180, 180))
        if fall
        else (rng.uniform(-51, 28), rng.uniform(-46, 49), rng.uniform(-76, 76))
    )
    node(parent + "_leaf_" + str(i), parent, hue, leaf, (x, y, z), rot, (r, r, r))


def vine(key, points, n):
    node(key, "garden", "moss", wire(points, 0.018, 4))
    for i in range(n):
        t = (i + rng.random()) * (len(points) - 1) / n
        a, b = points[int(t) : int(t) + 2]
        x, y, z = [u + (v - u) * (t - int(t)) for u, v in zip(a, b)]
        foliage(
            key,
            i,
            x + rng.uniform(-0.082, 0.082),
            y + rng.uniform(-0.073, 0.073),
            z + rng.uniform(0.021, 0.071),
        )


vine(
    "west_clematis",
    [
        (-2.992, 0.532, 0.867),
        (-2.852, 0.93, 0.749),
        (-2.613, 1.543, 0.728),
        (-2.662, 1.962, 0.729),
        (-2.572, 2.305, 0.531),
        (-2.618, 3.081, 0.569),
        (-2.464, 3.562, 0.55),
        (-2.629, 3.91, 0.488),
        (-2.699, 4.66, 0.689),
        (-2.57, 5.148, 0.638),
        (-2.764, 5.611, 0.72),
    ],
    86,
)
vine(
    "west_runner",
    [
        (-2.694, 5.159, 0.556),
        (-2.772, 4.979, 0.137),
        (-2.637, 4.662, -0.123),
        (-2.641, 3.981, 0.069),
        (-2.637, 3.795, 0.29),
        (-2.612, 3.35, 0.174),
    ],
    39,
)
vine(
    "arch_ivy",
    [
        (-2.748, 5.539, 0.738),
        (-2.554, 6.072, 0.684),
        (-2.496, 6.683, 0.667),
        (-2.127, 7.067, 0.679),
        (-1.731, 7.527, 0.681),
        (-1.387, 7.698, 0.684),
        (-1.234, 8.094, 0.634),
    ],
    51,
)
vine(
    "east_runner",
    [
        (2.91, 0.517, 0.798),
        (2.632, 0.824, 0.727),
        (2.538, 1.383, 0.676),
        (2.663, 1.814, 0.69),
        (2.495, 2.078, 0.549),
        (2.554, 2.556, 0.478),
    ],
    37,
)
vine(
    "east_arch",
    [
        (2.756, 4.912, 0.613),
        (2.619, 5.388, 0.771),
        (2.639, 5.865, 0.687),
        (2.469, 6.463, 0.638),
        (2.138, 6.827, 0.691),
    ],
    31,
)
for side, sign in [("west", -1), ("east", 1)]:
    bed = node(side + "_bed", "garden")
    for i in range(34):
        foliage(
            bed,
            i,
            sign * rng.uniform(1.612, 4.238),
            0.58 + rng.uniform(0, 0.064),
            rng.uniform(0.833, 1.201),
        )
    for i in range(42):
        tier = rng.randrange(3)
        foliage(
            bed,
            34 + i,
            sign * rng.uniform(1.017, 4.309),
            0.195 + tier * 0.18,
            rng.uniform(1.667, 1.932) - tier * 0.355,
            True,
        )
    # A few broken stones interrupt the regular stair ends.
    for i in range(12):
        y = rng.choice([0.179, 0.357])
        w = rng.uniform(0.066, 0.123)
        node(
            bed + "_chip_" + str(i),
            bed,
            rng.choice(["marl", "ashlar"]),
            gem(w, 0.139, 6),
            (
                sign * rng.uniform(3.564, 4.411),
                y + 0.031,
                rng.uniform(1.325, 1.539) if y > 0.2 else rng.uniform(1.687, 1.819),
            ),
            (-84, rng.uniform(-10, 10), rng.uniform(-180, 180)),
        )


def rounded(v):
    if isinstance(v, float):
        return round(v, 5)
    if isinstance(v, (list, tuple)):
        return [rounded(e) for e in v]
    if isinstance(v, dict):
        return {k: rounded(e) for k, e in v.items()}
    return v


doc = {
    "version": 1,
    "id": "gate",
    "name": "Observatory Gate — High Noon",
    "brief": "A noon dial spans the weathered observatory. Fifteen dressed stones form the opening between twin pairs of lanterns. A thin meridian crosses the sky between the rays of a gilded compass.",
    "parameters": {
        "azimuth": {"value": 25, "unit": "deg", "min": -90, "max": 90, "description": "Rotation of the meridian and both pivots, in degrees. The dial, stones and plumb line stay fixed."},
        "pendulum": {"value": 0.49, "unit": "m", "min": 0.3, "max": 0.8, "description": "Length of the plumb line, in metres. The bob follows its end."},
        "trim": {"value": 0.024, "unit": "m", "min": 0.012, "max": 0.036, "description": "Radius of the arch moldings, in metres. The dependent trim sections scale with it."},
        "spire": {"value": 1, "unit": "ratio", "min": 0.6, "max": 1.6, "description": "Height multiplier shared by the roofs, spires and finials."},
    },
    "provenance": {
        "kind": "designed",
        "authoring": "scripts/author/gate.py",
        "note": "A fantasy architecture study. Rear facades, stone courses and lanterns are designed.",
    },
    "materials": materials,
    "recipes": recipes,
    "parts": parts,
}


def compact(v):
    return json.dumps(rounded(v), ensure_ascii=False, separators=(",", ":"))


# Each part and each recipe gets a separate line for local edits and diffs.
target = Path(__file__).resolve().parents[2] / "examples/gate.json"
if __name__ == "__main__":
    lines = []
    for k, v in doc.items():
        if k in ("materials", "recipes"):
            text = (
                "{\n"
                + ",\n".join(
                    "    " + compact(name) + ": " + compact(data) for name, data in v.items()
                )
                + "\n  }"
            )
        elif k == "parts":
            text = "[\n" + ",\n".join("    " + compact(p) for p in v) + "\n  ]"
        else:
            text = compact(v)
        lines.append("  " + compact(k) + ": " + text)
    target.write_text("{\n" + ",\n".join(lines) + "\n}\n", encoding="utf-8")
    print(f"{len(parts)} parts, {len(recipes)} recipes")
