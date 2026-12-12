"""Rebuild the standalone owl VCL. Dimensions here are millimetres, angles degrees."""

import json
from math import cos, sin, tau
from pathlib import Path


def finish(color, metal=0.79, rough=0.22):
    return {
        "color": [round(c / 255, 4) for c in bytes.fromhex(color)],
        "metallic": metal,
        "roughness": rough,
        "smooth": metal > 0.2,
        "grain": 0.43 if metal > 0.4 else 0.06,
    }


palette = {
    "gold": finish("f9ba6c"),
    "brass": finish("c57a35"),
    "bronze": finish("733822"),
    "copper": finish("c56232"),
    "sepia": finish("59362c"),
    "lacquer": finish("a21728", 0.48),
    "wine": finish("5f1522", 0.52),
    "verdigris": finish("11626f", 0.57),
    "steel": finish("10343e", 0.7),
    "iron": finish("272b37"),
    "onyx": finish("0c1220", 0.22, 0.1),
    "ivory": finish("ffffef", 0),
    "crystal": finish("06acbd", 0.16, 0.12),
    "azure": finish("265dac", 0.33, 0.13),
}
palette["crystal"].update(transmission=0.58, emission=0.035)
palette["ivory"].update(emission=0.68)
palette["glass"] = dict(finish("20bfcf", 0.28, 0.15), emission=0.07)
parts = []
recipes = {}


def mm(v):
    if isinstance(v, (list, tuple)):
        return [mm(x) for x in v]
    if isinstance(v, (float, int)):
        return round(v * 0.001, 7)
    return v


def linear(param, scale, offset=0):
    return {"param": param, "scale": scale, "offset": offset}


def part(
    key,
    parent=None,
    material=None,
    shape=None,
    pos=None,
    rot=None,
    scale=None,
    name=None,
):
    item = {"id": key, "name": name or key.replace("_", " ").capitalize()}
    if parent:
        item["parent"] = parent
    if shape:
        item["shape"] = {"recipe": shape} if isinstance(shape, str) else shape
        item["material"] = material
    if pos:
        item["position"] = mm(pos)
    if rot:
        item["rotation"] = rot
    if scale:
        item["scale"] = scale
    parts.append(item)
    return key


def recipe(key, shape, **params):
    recipes[key] = {"parameters": params, "shape": shape}


def turn(profile, n=64):
    return {"kind": "lathe", "profile": mm(profile), "segments": n}


def rim(inner, outer, depth, bevel=2, n=64):
    return turn(
        [
            (inner, 0),
            (outer - bevel, 0),
            (outer, bevel),
            (outer, depth - bevel),
            (outer - bevel, depth),
            (inner + bevel, depth),
            (inner, depth - bevel),
        ],
        n,
    )


def stone(r, n=12, depth=None):
    return {"kind": "gem", "radius": mm(r), "depth": mm(depth or r * 1.35), "sides": n}


def wire(path, r, end=None, n=12, steps=4):
    return {
        "kind": "sweep",
        "path": mm(path),
        "radius": mm(r),
        "end_radius": mm(end or r),
        "segments": n,
        "subdivisions": steps,
    }


def repeat(count, motif, radius=0, z=0, phase=0):
    return {
        "kind": "radial",
        "count": count,
        "motif": motif,
        "offset": mm([0, radius, z]),
        "phase_degrees": phase,
    }


def studs(count, radius, r, z, phase=0):
    return repeat(
        count,
        turn([(0, -r), (r, -r), (r, r * 0.28), (0.73 * r, r * 0.68), (0, 0.81 * r)], 8),
        radius,
        z,
        phase,
    )


def bevel(profile, depth, width):
    return {"kind": "bevel", "profile": mm(profile), "depth": mm(depth), "width": mm(width)}


def prism(profile, depth):
    return {"kind": "extrude", "profile": mm(profile), "depth": mm(depth)}


def interpolate(stations, samples=4):
    """Catmull-Rom interpolation through the measured stations of a curved part."""
    nodes = [stations[0], *stations, stations[-1]]
    for i in range(len(stations) - 1):
        for j in range(samples):
            t = j / samples
            yield [
                b
                + 0.5 * t * ((c - a) + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)))
                for a, b, c, d in zip(*nodes[i : i + 4])
            ]
    yield stations[-1]


def cap(key, parent, pos, r, material="gold"):
    return part(key, parent, material, stone(r, 8), pos)


def loft(sections):
    """Stitch parallel, consistently ordered sections into a capped shell."""
    n = len(sections[0])
    faces = []
    for i in range(len(sections) - 1):
        for j in range(n):
            a, b = i * n + j, i * n + (j + 1) % n
            faces.extend([[a, b, b + n], [a, b + n, a + n]])
    k = (len(sections) - 1) * n
    for j in range(1, n - 1):
        faces.extend([[0, j + 1, j], [k, k + j, k + j + 1]])
    return {
        "kind": "surface",
        "positions": mm([p for ring in sections for p in ring]),
        "indices": faces,
    }


# Three open-work wheels in the chest share their tooth, web and hub profiles.
recipe("gear", repeat(32, bevel([(-6, 80), (-4, 95), (4, 95), (6, 80)], 12, 1.3)))
recipe("drive", rim(69, 84, 15, 2.5))
recipe(
    "spokes",
    repeat(8, prism([(-14, 9), (-5, 58), (-12, 73), (12, 73), (5, 58), (14, 9)], 10)),
)
recipe(
    "pin",
    turn(
        [
            (0, -18),
            (21, -18),
            (24, 5),
            (24, 15),
            (22, 18),
            (15, 18),
            (15, 24),
            (12, 27),
            (0, 27),
        ],
        32,
    ),
)
recipe("gear_studs", studs(16, 76, 2.7, 15))


def gear(key, parent, pos, s, tooth, hub, spin=0):
    part(key, parent, pos=pos, rot=[0, 0, spin], scale=[s, s, s])
    part(key + "_gear", key, tooth, "gear")
    part(key + "_drive", key, tooth, "drive")
    part(key + "_spokes", key, hub, "spokes", [0, 0, 1])
    part(
        key + "_web_line",
        key,
        "bronze",
        repeat(8, wire([(0, 18, 11), (0, 44, 11.3), (0, 71, 11)], 1.9, 0.7, n=6, steps=1)),
    )
    part(key + "_pin", key, tooth, "pin")
    part(key + "_spindle", key, "gold", "gear_studs")
    part(key + "_boss", key, "bronze", rim(4, 17, 10, 3, 24), [0, 0, 21])
    cap(key + "_screw", key, [0, 0, 30], 8)
    part(key + "_bead", key, "brass", rim(66, 71, 8, 2, 48), [0, 0, 6])


def pedestal():
    # Turned plinth and a continuous frieze of gold arcs between enamel ribs.
    part("pedestal", name="Observatory perch")
    up = [-90, 0, 0]
    part(
        "stand",
        "pedestal",
        "bronze",
        turn(
            [
                (0, 0),
                (387, 0),
                (401, 6),
                (404, 11),
                (404, 32),
                (398, 38),
                (375, 40),
                (360, 49),
                (326, 110),
                (325, 133),
                (320, 144),
                (0, 144),
            ],
            112,
        ),
        rot=up,
    )
    part(
        "trim",
        "stand",
        "brass",
        turn(
            [
                (360, 31),
                (403, 31),
                (406, 35),
                (405, 39),
                (394, 41),
                (386, 49),
                (377, 50),
                (373, 56),
                (361, 56),
            ]
        ),
        [0, 0, 0],
    )
    part("frieze", "stand", "steel", turn([(320, 48), (367, 48), (341, 115), (317, 115)]))
    part(
        "pilasters",
        "stand",
        "copper",
        repeat(32, wire([(0, 371, 49), (0, 346, 115)], 14, 10, 8, 1)),
    )
    part(
        "swags",
        "stand",
        "gold",
        repeat(
            32,
            wire(
                [
                    (0, 347, 109),
                    (17, 350, 105),
                    (34, 362, 79),
                    (49, 371, 65),
                    (66, 367, 62),
                ],
                3,
                n=8,
            ),
        ),
    )
    part("pip", "stand", "gold", studs(32, 368, 6, 79, 5.625))
    part("socket", "stand", "brass", rim(384, 406, 10, 3), [0, 0, 4])
    part("frieze_studs", "stand", "brass", studs(64, 404, 3, 18))
    part(
        "seat",
        "stand",
        "wine",
        turn(
            [
                (0, 100),
                (350, 100),
                (356, 104),
                (357, 115),
                (355, 121),
                (340, 127),
                (339, 136),
                (313, 154),
                (0, 154),
            ]
        ),
    )
    part(
        "perch",
        "stand",
        "brass",
        turn(
            [
                (0, 124),
                (343, 124),
                (343, 130),
                (329, 135),
                (329, 143),
                (317, 148),
                (312, 157),
                (297, 160),
                (0, 160),
            ]
        ),
    )
    part("deck", "stand", "iron", rim(14, 290, 9, 3), [0, 0, 154])
    part("deck_studs", "stand", "gold", studs(44, 329, 6, 138))
    part("deck_beading", "stand", "gold", studs(56, 354, 6, 114))
    part("deck_chase", "stand", "gold", rim(313, 334, 9, 3), [0, 0, 138])
    part("deck_bead", "stand", "gold", rim(347, 359, 9, 3), [0, 0, 99])
    part(
        "lock",
        "pedestal",
        "iron",
        turn([(0, -55), (67, -49), (74, -27), (74, 0), (68, 7), (0, 7)]),
        [0, 82, 371],
        [-13, 0, 0],
    )
    part("lock_band", "lock", "gold", rim(62, 71, 12, 3))
    gear("winder", "lock", [0, 0, 9], 0.65, "brass", "gold", 12)


def foot(side, sign):
    key = side + "_foot"
    part(key, "pedestal", pos=[sign * 134, 155, -14], rot=[0, sign * 7, 0])
    part(
        side + "_ankle",
        key,
        "copper",
        turn(
            [
                (0, -5),
                (43, -5),
                (53, 7),
                (55, 39),
                (39, 63),
                (35, 157),
                (64, 165),
                (64, 205),
                (0, 212),
            ],
            36,
        ),
        [0, 36, 13],
        [-112, 0, 0],
    )
    part(
        key + "_cuff",
        side + "_ankle",
        "brass",
        turn(
            [
                (32, 57),
                (51, 57),
                (56, 60),
                (56, 67),
                (50, 70),
                (48, 93),
                (52, 96),
                (52, 103),
                (48, 107),
                (32, 107),
            ],
            36,
        ),
    )
    part(
        key + "_knee",
        side + "_ankle",
        "iron",
        turn([(0, -46), (43, -43), (55, -26), (57, 36), (51, 56), (0, 60)], 32),
        [0, 0, 145],
        [0, sign * 90, 0],
    )
    part(key + "_knee_ring", key + "_knee", "brass", rim(28, 51, 13, 4, 36), [0, 0, 52])
    part(key + "_knee_pin", key + "_knee", "bronze", "pin", [0, 0, 52])
    part(key + "_cuff_pins", side + "_ankle", "gold", studs(12, 48, 5, 81))
    part(
        key + "_heel",
        key,
        "bronze",
        wire([(0, 41, 20), (0, 40, -36), (0, 17, -101), (0, 4, -117)], 32, 4),
    )
    part(
        key + "_knuckle",
        key,
        "verdigris",
        turn([(0, -45), (37, -43), (49, -21), (52, 0), (48, 27), (33, 46), (0, 49)], 32),
        [0, 45, 19],
        [0, 90, 0],
    )
    for i in range(3):
        toe = key + f"_{i+1}"
        part(toe, key, "bronze", "toe", [(i - 1) * 33, 0, 0], [0, (i - 1) * 16, 0])
        part(toe + "_ring", toe, "brass", rim(17, 30, 16, 4, 18), [0, 39, 68])
        part(toe + "_band", toe, "brass", "talon_band", [0, 44, 138])
        part(
            toe + "_nail",
            toe,
            "gold",
            "talon",
            [0, 0, 137],
            scale=[1, 1, 1 if sign * (i - 1) <= 0 else 0.7],
        )


recipe("toe", wire([(0, 39, 12), (0, 35, 69), (0, 45, 109), (0, 44, 154)], 30, 22, 18))
recipe(
    "talon_band",
    turn(
        [
            (0, -28),
            (26, -28),
            (28, -24),
            (28, -17),
            (24, -15),
            (24, 0),
            (28, 4),
            (28, 15),
            (25, 18),
            (0, 18),
        ],
        24,
    ),
)
recipe(
    "talon",
    wire([(0, 44, 10), (0, 49, 39), (0, 42, 69), (0, 20, 90), (0, -3, 98)], 24, 1, 16),
)


def body():
    part("body", pos=[0, 607, 0], name="Hour wheel housing")
    part(
        "hull",
        "body",
        "bronze",
        turn(
            [
                (0, -355),
                (89, -346),
                (162, -319),
                (212, -282),
                (258, -222),
                (295, -138),
                (310, -52),
                (307, 32),
                (290, 96),
                (267, 151),
                (233, 199),
                (192, 231),
                (0, 237),
            ],
            96,
        ),
        scale=[1, 1.035, 1],
    )
    part(
        "belly",
        "body",
        "wine",
        turn(
            [
                (262, -145),
                (296, -144),
                (313, -58),
                (318, -26),
                (315, 25),
                (296, 97),
                (259, 156),
                (244, 179),
                (234, 151),
            ]
        ),
        scale=[1, 1.035, 1],
    )
    part(
        "girdle",
        "body",
        "brass",
        turn(
            [
                (270, 80),
                (309, 80),
                (312, 86),
                (309, 97),
                (280, 153),
                (274, 155),
                (267, 155),
            ]
        ),
    )
    part("bib", "body", "verdigris", turn([(255, 85), (313, 92), (287, 142), (269, 145)]))
    part(
        "bib_inlay",
        "body",
        "gold",
        repeat(
            40,
            wire([(-12, 310, 99), (0, 302, 116), (10, 293, 132)], 3, 1, n=8, steps=2),
        ),
    )
    part(
        "chest",
        "body",
        "brass",
        turn(
            [
                (0, 190),
                (201, 144),
                (266, 144),
                (275, 153),
                (273, 169),
                (243, 224),
                (242, 250),
                (238, 258),
                (0, 244),
            ],
            96,
        ),
        [0, 0, 0],
    )
    part(
        "well",
        "body",
        "onyx",
        turn([(0, 228), (232, 228), (234, 258), (208, 263), (0, 260)]),
    )
    part("rib", "body", "bronze", rim(212, 247, 44, 6, 96), [0, 0, 228])
    part("fence", "body", "verdigris", rim(207, 239, 25, 5, 96), [0, 0, 257])
    part("polish", "body", "gold", rim(201, 210, 12, 3, 96), [0, 0, 270])
    part("rivets", "body", "brass", studs(30, 224, 8, 283))
    # Smaller movement behind the three main dials.
    for i, (x, y, r) in enumerate([(108, -2, 0.53), (-56, -104, 0.58), (17, 124, 0.66)]):
        key = f"escapement_{i}"
        part(
            key,
            "body",
            "sepia",
            "gear",
            [x, y, 256],
            [0, 0, linear("minute", 0.5 + i * -0.6)],
            [r, r, 0.41],
        )
        part(key + "_web", key, "bronze", "spokes")
        part(key + "_rim", key, "bronze", "drive")
        part(key + "_pin", key, "copper", "pin")
    part(
        "winding_rack",
        "body",
        "bronze",
        repeat(72, prism([(-4, 189), (-6, 206), (6, 206), (4, 189)], 10), z=264),
    )
    gear("gear_minute", "body", [-61, 26, 268], 1.22, "brass", "gold", "$minute")
    gear(
        "gear_second",
        "body",
        [93, -77, 268],
        0.79,
        "lacquer",
        "brass",
        linear("minute", -1, 4),
    )
    gear(
        "gear_hour",
        "body",
        [103, 91, 268],
        0.67,
        "gold",
        "brass",
        linear("minute", -1, 6),
    )
    part(
        "balance",
        "body",
        "brass",
        rim(5, 24, 16, 4, 32),
        [-61, 26, 300],
        [0, 0, linear("minute", 0.28, -18)],
    )
    part("rod", "balance", "gold", wire([(0, 0, 4), (0, -164, 4)], 9, 6))
    part("bob", "balance", "brass", rim(27, 44, 22, 5), [0, -166, 0])
    part("weight", "balance", "crystal", stone(31), [0, -166, 19])
    # Rear winding hatch with a raised sun motif.
    part(
        "hatch",
        "body",
        "steel",
        turn([(0, -70), (204, -82), (195, -48), (157, -19), (99, 6), (0, 9)]),
        [0, 0, -356],
        [0, 180, 0],
    )
    part("hatch_bead", "hatch", "brass", rim(157, 171, 15, 4), [0, 0, -37])
    part(
        "rays",
        "hatch",
        "gold",
        repeat(
            12,
            wire([(-18, 50, 12), (0, 87, 9), (12, 125, -6), (0, 165, -24)], 6, 1, n=8),
        ),
    )
    part("catch", "hatch", "brass", rim(24, 62, 18, 4), [0, 0, 7])
    part("catch_jewel", "hatch", "crystal", stone(32), [0, 0, 23])
    part("hatch_studs", "hatch", "gold", studs(36, 179, 6, -34))
    part("hatch_band", "hatch", "brass", rim(193, 210, 21, 5), [0, 0, -80])
    part(
        "case_filigree",
        "hatch",
        "gold",
        repeat(
            32,
            wire([(24, 254, -124), (13, 239, -110), (0, 225, -94), (-18, 210, -73)], 3, 2),
        ),
    )
    part("case_reed", "hatch", "wine", rim(229, 264, 31, 6), [0, 0, -133])
    part("case_reed_inlay", "hatch", "gold", rim(253, 268, 16, 5), [0, 0, -124])
    part("moon_phase", "hatch", "gold", rim(114, 122, 10, 3), [0, 0, -12])
    part("moon_studs", "hatch", "brass", studs(12, 118, 5, -2, 15))
    # Fine beading gathers the breast into the rim of the clock.
    part(
        "rib_darts",
        "body",
        "bronze",
        repeat(
            36,
            wire([(0, 274, 166), (6, 264, 184), (12, 252, 205), (16, 245, 222)], 4, 1.3),
        ),
    )
    part("rib_bead", "body", "gold", rim(255, 266, 10, 3), [0, 0, 182])
    part("second_bead", "body", "gold", rim(237, 251, 12, 4), [0, 0, 228])
    part("third_bead", "body", "gold", rim(242, 250, 10, 3), [0, 0, 251])
    part("eyelets", "body", "gold", studs(30, 224, 3.8, 290))
    part("inner_scale", "body", "gold", studs(60, 193, 2.4, 275))
    part("pellet", "balance", "gold", stone(11), [0, 0, 16])
    part("bob_studs", "balance", "gold", studs(12, 36, 3, 22), [0, -166, 0])


# Each feather is a lenticular rib with a chamfered lip, a raised field of
# enamel and a line of pierced filigree. Dimensions are local to the hinge.
def feather_plate(inlay):
    stations = (
        [
            (4, 19, 4),
            (52, 58, 8),
            (134, 73, 14),
            (242, 62, 20),
            (330, 40, 17),
            (397, 18, 8),
            (443, 1, -1),
        ]
        if inlay
        else [
            (0, 28, 0),
            (50, 69, 4),
            (132, 81, 10),
            (244, 70, 16),
            (336, 48, 13),
            (410, 22, 4),
            (466, 1, -8),
        ]
    )
    outline = [
        (-1, -0.38),
        (-0.83, -0.65),
        (0, -0.8),
        (0.83, -0.65),
        (1, -0.38),
        (0.99, -0.12),
        (0.92, 0.08),
        (0.52, 0.61),
        (0, 0.88),
        (-0.52, 0.61),
        (-0.92, 0.08),
        (-0.99, -0.12),
    ]
    return loft(
        [
            [(u * w, -y, z + v * (6 + w * 0.22)) for u, v in outline]
            for y, w, z in interpolate(stations, 2)
        ]
    )


recipe("flight", feather_plate(False))
recipe("inlay", feather_plate(True))
recipe(
    "back_rib",
    wire(
        [(0, -60, -17), (0, -145, -14), (0, -232, -6), (0, -326, -6), (0, -414, -13)],
        3,
        1,
        n=8,
    ),
)
recipe(
    "shaft",
    wire(
        [(0, -60, 26), (0, -145, 33), (0, -232, 38), (0, -326, 30), (0, -414, 11)],
        4,
        1,
        n=8,
    ),
)
recipe(
    "lace",
    wire(
        [
            (0, -125, 32),
            (36, -171, 31),
            (33, -209, 32),
            (17, -220, 36),
            (11, -205, 37),
            (24, -205, 34),
            (33, -227, 32),
            (21, -268, 33),
            (0, -294, 34),
            (-29, -317, 25),
            (-19, -342, 26),
            (-8, -328, 29),
        ],
        2.4,
        1,
        n=6,
    ),
)
recipe(
    "pivot",
    turn(
        [
            (0, -94),
            (97, -90),
            (108, -50),
            (117, -32),
            (118, 23),
            (112, 40),
            (101, 48),
            (94, 60),
            (0, 60),
        ]
    ),
)
recipe(
    "seal",
    repeat(12, prism([(-11, 20), (-4, 70), (-9, 90), (9, 90), (4, 70), (11, 20)], 10)),
)


def wing(side, sign):
    root = part(
        side + "_wing",
        "body",
        pos=[sign * 274, 123, 40],
        rot=[0, 0, linear("spread", sign)],
    )
    plane = part(side + "_vanes", root, rot=[0, sign * 83, 0])
    # Stagger the primaries front to back. Short coverts overhang two long vanes.
    plume = [
        # x, y, depth, angle, length multiplier, width multiplier, finish
        (64, -30, 6, 11, 1.03, 1.03, "steel"),
        (78, -24, 18, 23, 1.21, 1.2, "verdigris"),
        (91, 7, 32, 34, 1.56, 1.19, "wine"),
        (104, 22, 44, 44, 1.52, 1.22, "steel"),
        (128, 27, 57, 55, 1.42, 1.2, "verdigris"),
        (34, -24, 65, 17, 0.81, 0.9, "verdigris"),
        (50, -21, 77, 33, 1.08, 1.08, "steel"),
        (70, -6, 89, 46, 1.12, 1.05, "verdigris"),
        (100, 10, 101, 58, 0.99, 1.05, "steel"),
        (10, 8, 105, 33, 0.76, 0.98, "verdigris"),
        (28, 15, 118, 52, 0.85, 1.1, "verdigris"),
        (60, 23, 130, 67, 0.66, 0.97, "lacquer"),
    ]
    for i, (x, y, z, angle, length, width, color) in enumerate(plume, 1):
        key = side + f"_feather_{i}"
        part(
            key,
            plane,
            "bronze" if i % 2 else "brass",
            "flight",
            [sign * x, y, z],
            [0, 0, sign * angle],
            [width, length, 0.85],
        )
        part(key + "_inlay", key, color, "inlay")
        part(key + "_quill", key, "brass", "shaft")
        if i in (4, 7, 8, 9, 10, 11, 12):
            part(key + "_filigree", key, "gold", "lace")
        if i <= 5:
            part(
                key + "_reverse",
                key,
                "steel" if i % 2 else "wine",
                "inlay",
                [0, 0, -10],
            )
            part(key + "_spine", key, "gold", "back_rib")
        if i > 5:
            cap(key + "_pin", key, [0, -276, 35], 6)
    # A scalloped cover closes the gap from the bearing to the shoulder.
    part(
        side + "_mantle",
        plane,
        "brass",
        "flight",
        [-sign * 119, 75, 72],
        [0, 0, sign * 79],
        [0.87, 0.79, 0.9],
    )
    part(side + "_pauldron", side + "_mantle", "wine", "inlay")
    part(side + "_tracery", side + "_mantle", "gold", "lace")
    part(side + "_bearing", plane, "bronze", "pivot", [0, 0, 2])
    # Wrap the shoulder from the chest toward the first covert.
    part(
        side + "_yoke",
        plane,
        "wine",
        wire(
            [
                (-sign * 141, 61, 24),
                (-sign * 91, 109, 61),
                (0, 104, 75),
                (sign * 120, 59, 101),
                (sign * 201, -11, 110),
            ],
            34,
            17,
            n=20,
        ),
    )
    part(
        side + "_yoke_band",
        plane,
        "brass",
        wire(
            [
                (-sign * 141, 61, 55),
                (-sign * 91, 109, 92),
                (0, 104, 102),
                (sign * 120, 59, 122),
                (sign * 201, -11, 128),
            ],
            10,
            4,
        ),
    )
    part(
        side + "_yoke_piping",
        plane,
        "gold",
        wire(
            [
                (-sign * 118, 120, 56),
                (-sign * 91, 138, 69),
                (0, 130, 79),
                (sign * 120, 82, 103),
                (sign * 201, 4, 113),
            ],
            5,
            2,
        ),
    )
    for j, (x, y, z) in enumerate([(30, 99, 111), (66, 87, 117), (102, 71, 122), (138, 49, 126)]):
        cap(side + f"_yoke_stud_{j}", plane, [sign * x, y, z], 6, "gold")
    hub = part(
        side + "_shoulder",
        root,
        "wine",
        "pivot",
        [sign * 54, 25, 77],
        [0, sign * 49, 0],
    )
    part(side + "_dial", hub, "iron", rim(4, 99, 15, 3), [0, 0, 57])
    part(side + "_hinge", hub, "brass", rim(79, 106, 35, 6), [0, 0, 48])
    part(side + "_screws", hub, "gold", studs(12, 94, 5, 83))
    part(side + "_turbine", hub, "gold", "seal", [0, 0, 73])
    part(side + "_cap", hub, "brass", rim(12, 37, 22, 5), [0, 0, 78])
    part(side + "_clasp", hub, "crystal", stone(16), [0, 0, 95])
    part(side + "_bearing_lip", hub, "gold", rim(105, 117, 15, 4), [0, 0, 31])
    part(side + "_bearing_back", hub, "brass", rim(100, 120, 11, 3), [0, 0, -21])
    part(side + "_cap_studs", hub, "sepia", studs(8, 27, 3, 100))
    part(
        side + "_supply",
        hub,
        "bronze",
        wire([(sign * 163, -44, -61), (sign * 155, -92, 25)], 19, 17),
    )
    for i, (x, y, z) in enumerate(
        [(155, -92, 25), (90, -194, 72), (-10, -197, 61), (-64, -148, 5)]
    ):
        cap(side + f"_fitting_{i}", hub, [sign * x, y, z], 18, "brass")
    part(
        side + "_pipe_end",
        hub,
        "brass",
        rim(10, 25, 17, 4, 24),
        [sign * 155, -92, 25],
        [28, 0, 0],
    )
    cap(side + "_pipe_end_stone", hub, [sign * 155, -96, 37], 14, "crystal")
    part(
        side + "_conduit",
        hub,
        "copper",
        wire(
            [
                (-sign * 22, -80, -16),
                (-sign * 64, -148, 5),
                (-sign * 10, -197, 61),
                (sign * 90, -194, 72),
                (sign * 155, -92, 25),
            ],
            13,
            n=16,
        ),
    )


def head():
    part("head", "body", pos=[0, 423, 34], rot=[0, -6, "$tilt"], name="Tilt assembly")
    part(
        "mask",
        "head",
        "steel",
        turn(
            [
                (0, -204),
                (127, -195),
                (211, -169),
                (288, -124),
                (323, -77),
                (342, -13),
                (339, 53),
                (307, 113),
                (245, 160),
                (175, 183),
                (95, 197),
                (0, 203),
            ],
            96,
        ),
        [0, 0, -12],
        [-90, 0, 0],
        [1, 0.67, 1],
    )
    part(
        "helmet",
        "mask",
        "wine",
        turn(
            [
                (174, 173),
                (308, 110),
                (311, 116),
                (249, 165),
                (173, 196),
                (70, 210),
                (0, 213),
                (0, 182),
            ]
        ),
    )
    part(
        "nape",
        "mask",
        "brass",
        turn(
            [
                (324, -20),
                (347, -14),
                (348, -3),
                (345, 0),
                (345, 17),
                (348, 19),
                (346, 26),
                (325, 30),
            ]
        ),
    )
    part(
        "neck",
        "mask",
        "bronze",
        turn(
            [
                (0, -238),
                (165, -238),
                (188, -228),
                (186, -213),
                (234, -183),
                (250, -154),
                (0, -150),
            ]
        ),
    )
    part("collar", "mask", "gold", rim(161, 208, 13, 4), [0, 0, -216])
    part("crown", "mask", "brass", rim(282, 310, 13, 4), [0, 0, 113])
    part(
        "crown_piping",
        "mask",
        "gold",
        repeat(
            24,
            wire(
                [
                    (0, 310, 118),
                    (10, 282, 142),
                    (19, 248, 166),
                    (12, 212, 182),
                    (0, 173, 196),
                ],
                3,
                1,
            ),
        ),
    )
    part("crown_studs", "mask", "gold", studs(36, 300, 5, 129))
    part("helmet_rail", "mask", "brass", rim(296, 324, 13, 4), [0, 0, -97])
    part(
        "helmet_flourish",
        "mask",
        "bronze",
        repeat(
            16,
            wire(
                [
                    (0, 348, 25),
                    (28, 338, 53),
                    (41, 322, 83),
                    (26, 317, 96),
                    (4, 324, 85),
                    (11, 329, 72),
                    (14, 327, 78),
                ],
                3,
                1,
                n=8,
            ),
        ),
    )
    part(
        "rostrum",
        "mask",
        "verdigris",
        turn([(329, 0), (349, 2), (350, 12), (349, 15), (325, 17)]),
    )
    part("rostrum_studs", "mask", "gold", studs(64, 348, 5, 8))
    part(
        "helmet_darts",
        "mask",
        "brass",
        repeat(32, wire([(0, 346, -7), (12, 336, -60), (10, 311, -97)], 4, 1)),
    )
    part(
        "crest",
        "head",
        "brass",
        bevel([(0, 23), (79, 135), (0, 226), (-79, 135)], 70, 7),
        [0, 0, 217],
        [15, 0, 0],
    )
    for s in (-1, 1):
        for i, (x, y) in enumerate([(29, 179), (61, 135), (28, 80)]):
            cap(f"crest_{s}_{i}", "crest", [s * x, y, 70], 4)
    part(
        "setting",
        "crest",
        "iron",
        bevel([(0, 47), (52, 135), (0, 201), (-52, 135)], 8, 3),
        [0, 0, 69],
    )
    part("garnet", "crest", "crystal", stone(44, 4, 82), [0, 134, 78], scale=[1, 1.54, 1])
    # Triangular hook with a polished spine. Sections are perpendicular to Y.
    sections = [
        (9, 15, 277, 19),
        (-23, 52, 289, 54),
        (-58, 61, 305, 74),
        (-99, 43, 338, 62),
        (-141, 20, 364, 31),
        (-179, 2, 374, 3),
    ]
    edge = [
        (-1, 0),
        (-0.71, -0.76),
        (0, -1),
        (0.71, -0.76),
        (1, 0),
        (0.92, 0.42),
        (0.53, 0.73),
        (0, 1.06),
        (-0.53, 0.73),
        (-0.92, 0.42),
    ]
    part(
        "beak",
        "head",
        "brass",
        loft([[(x * w, y, z + v * r) for x, v in edge] for y, w, z, r in interpolate(sections)]),
    )
    for i in [-1, 1]:
        part(
            f"naris_{i}",
            "head",
            "sepia",
            wire([(i * 27, -20, 333), (i * 34, -33, 350), (i * 35, -46, 363)], 4, 1, n=10),
        )
    part(
        "culmen",
        "head",
        "gold",
        wire([(0, y, z + r * 1.065) for y, w, z, r in sections], 4, 1),
    )


recipe(
    "visor",
    turn(
        [
            (0, -160),
            (135, -126),
            (162, -71),
            (168, -53),
            (168, -31),
            (163, -23),
            (162, 7),
            (157, 18),
            (0, 18),
        ],
        80,
    ),
)
recipe("goggle", rim(111, 142, 36, 6, 80))
recipe("ticks", repeat(44, bevel([(-6, 137), (-9, 160), (9, 160), (6, 137)], 22, 2)))
recipe(
    "iris",
    turn(
        [
            (0, -9),
            ("$radius", -10),
            ("$radius", 2),
            (linear("radius", 0.79), 12),
            (linear("radius", 0.5), 16),
            (0, 17),
        ],
        96,
    ),
    radius=0.075,
)
recipe(
    "pupil",
    turn([(0, -8), (51, -8), (50, 1), (46, 8), (42, 12), (34, 16), (22, 18), (0, 19)], 72),
)
recipe(
    "rays",
    repeat(68, wire([(0, 47, 17), (0, 71, 12.5), (4, 91, 3)], 2.3, 0.7, n=6, steps=1)),
)
recipe(
    "iris_flashes",
    repeat(34, wire([(2, 54, 16.3), (3, 72, 13.2), (7, 85, 6.7)], 1.2, 0.25, n=5, steps=1)),
)
recipe("limbus", turn([(80, 0), (95, -1), (95, 2), (90, 4), (86, 6), (80, 10)], 80))


def eye(side, sign):
    eye_id = part(side + "_eye", "head", "iron", "visor", [sign * 168, 0, 217], [0, sign * 8, 0])
    part(side + "_case", eye_id, "bronze", rim(142, 172, 26, 4, 80), [0, 0, -15])
    part(side + "_bezel", eye_id, "gold", rim(152, 165, 14, 3, 80), [0, 0, 8])
    part(side + "_lens_band", eye_id, "brass", rim(162, 170, 10, 3), [0, 0, -49])
    part(side + "_ticks", eye_id, "bronze", "ticks", [0, 0, 19])
    part(side + "_socket", eye_id, "brass", "goggle", [0, 0, 18])
    part(side + "_scale", eye_id, "gold", rim(105, 115, 19, 3, 80), [0, 0, 37])
    part(side + "_screws_face", eye_id, "sepia", studs(24, 128, 4.7, 54))
    part(side + "_porcelain", eye_id, "steel", rim(3, 110, 24, 3), [0, 0, 22])
    moving = part(
        side + "_orbit",
        eye_id,
        "glass",
        {"recipe": "iris", "args": {"radius": "$iris"}},
        ["$gaze", 0, 46],
    )
    radius = [linear("iris", 1000 / 91), linear("iris", 1000 / 91), 1]
    part(side + "_streaks", moving, "azure", "rays", scale=radius)
    part(side + "_flashes", moving, "gold", "iris_flashes", scale=radius)
    part(side + "_limbus", moving, "verdigris", "limbus", scale=radius)
    part(side + "_focus", moving, "steel", rim(44, 55, 9, 3), [0, 0, 10])
    part(side + "_eye_fillet", eye_id, "gold", rim(139, 144, 11, 2), [0, 0, 38])
    part(
        side + "_eye_divisions",
        eye_id,
        "sepia",
        repeat(
            24,
            bevel([(-1, 133), (-2, 137), (2, 137), (1, 133)], 4, 0.6),
            z=51,
            phase=7.5,
        ),
    )
    part(side + "_pupil", moving, "onyx", "pupil", [0, 0, 17])
    part(
        side + "_glint",
        moving,
        "ivory",
        bevel([(-8, -7), (-10, 6), (10, 9), (8, -8)], 6, 2),
        [-18, 26, 30],
        [-24, -8, 0],
    )
    part(side + "_spark", moving, "ivory", stone(3), [-29, 15, 33])
    # Side winding ports and copper line to the thorax.
    port = part(
        side + "_port",
        "head",
        "bronze",
        rim(8, 94, 49, 7),
        [sign * 306, 1, -32],
        [0, sign * 90, 0],
    )
    part(side + "_wheel", port, "gold", "gear", [0, 0, 48])
    part(side + "_port_ring", port, "brass", "drive", [0, 0, 48])
    part(side + "_port_face", port, "brass", "spokes", [0, 0, 49])
    part(side + "_port_hub", port, "gold", rim(15, 35, 17, 5), [0, 0, 55])
    part(side + "_port_pin", port, "crystal", stone(20), [0, 0, 69])
    part(side + "_port_studs", port, "bronze", "gear_studs", [0, 0, 48])
    for i, (x, y, z) in enumerate([(140, -44, 0), (228, -131, -70), (196, -228, -90)]):
        cap(side + f"_pipe_collar_{i}", port, [sign * x, y, z], 16, "brass")
    part(
        side + "_pipe",
        port,
        "copper",
        wire(
            [
                (0, 0, 29),
                (sign * 140, -44, 0),
                (sign * 228, -131, -70),
                (sign * 196, -228, -90),
                (sign * 117, -298, -77),
            ],
            12,
        ),
    )


def brow(side, sign):
    # A swept eyebrow leads into two upturned, backward-curving vanes.
    rings = [
        (8, 65, 257, 31, 44),
        (72, 131, 263, 38, 61),
        (160, 169, 242, 38, 76),
        (227, 171, 193, 36, 77),
        (315, 147, 143, 39, 84),
        (369, 161, 88, 41, 70),
        (417, 211, 45, 34, 41),
        (458, 294, 3, 1, 1),
    ]

    def section(x, y, z, h, w):
        return [
            (sign * x, y + cos(i * tau / 12) * h, z + sign * sin(i * tau / 12) * w)
            for i in range(12)
        ]

    part(
        side + "_ear",
        "head",
        "lacquer",
        loft([section(*station) for station in interpolate(rings)]),
    )
    part(
        side + "_brow",
        "head",
        "gold",
        wire([(sign * x, y - 0.46 * h, z + 0.88 * w) for x, y, z, h, w in rings], 10, 2),
    )
    part(
        side + "_brow_trim",
        "head",
        "bronze",
        wire([(sign * x, y + 0.46 * h, z + 0.88 * w) for x, y, z, h, w in rings], 6, 1),
    )
    for j, (x, y, z, h, w) in enumerate(rings[1:-1]):
        cap(side + f"_plume_stud_{j}", "head", [sign * x, y, z + w], 4)
    part(
        side + "_plume_line",
        "head",
        "copper",
        wire([(sign * x, y, z + w) for x, y, z, h, w in rings], 2, 1),
    )
    part(
        side + "_ear_inner",
        "head",
        "wine",
        loft(
            [
                section(x, y + h * 0.94, z - 12, h * 0.52, w * 0.55)
                for x, y, z, h, w in interpolate(rings[1:-1])
            ]
            + [section(456, 291, 0, 1, 1)]
        ),
    )
    part(
        side + "_ear_barb",
        "head",
        "brass",
        loft(
            [
                section(236, 136, 194, 30, 44),
                section(299, 115, 198, 33, 56),
                section(376, 103, 166, 30, 44),
                section(429, 121, 125, 24, 32),
                section(486, 155, 90, 1, 1),
            ]
        ),
    )
    part(
        side + "_ear_barb_inlay",
        "head",
        "bronze",
        wire(
            [
                (sign * 274, 124, 251),
                (sign * 311, 113, 251),
                (sign * 373, 104, 212),
                (sign * 432, 121, 156),
                (sign * 473, 145, 106),
            ],
            3,
            1,
        ),
    )


def tail():
    # A shorter fan of rectrices slopes backward, clear of the winding hatch.
    for i in range(-2, 3):
        length = 1.16 - abs(i) * 0.08
        key = f"tail_{i}"
        part(
            key,
            "body",
            "bronze",
            "flight",
            [i * 85, -114, -169],
            [51, 0, i * 9],
            [1.13, length, 1.2],
        )
        part(key + "_field", key, "wine" if abs(i) == 2 else "steel", "inlay")
        part(key + "_reverse", key, "verdigris", "inlay", [0, 0, -10])
        part(key + "_spine", key, "brass", "shaft")
        part(key + "_pin", key, "gold", "back_rib")


def build():
    pedestal()
    body()
    tail()
    head()
    for side, sign in [("left", -1), ("right", 1)]:
        foot(side, sign)
        eye(side, sign)
        brow(side, sign)
        wing(side, sign)
    return {
        "version": 1,
        "id": "automaton",
        "name": "Ancient Automaton — The Night Clerk",
        "brief": "An owl that counts the hours for the observatory. Follow the copper "
        "conduits from the shoulder clocks to the enamelled flight feathers. "
        "The hour and minute gears turn in opposite directions beneath a brass ring.",
        "parameters": {
            "spread": {"value": 10, "unit": "deg", "min": 0, "max": 32, "description": "Outward rotation of both wings, in degrees. Inlays and feather pins follow; check the gap between wing and torso."},
            "minute": {"value": 18, "unit": "deg", "min": -360, "max": 360, "description": "Rotation of the clockwork, in degrees: the gears turn and the pendulum swings. The teeth are decorative; gear contact is not simulated."},
            "gaze": {"value": -0.007, "unit": "m", "min": -0.02, "max": 0.02, "description": "Sideways offset of both pupils, in metres."},
            "tilt": {"value": -4, "unit": "deg", "min": -12, "max": 12, "description": "Tilt of the head, in degrees. Beyond the range the neck joint opens visibly."},
            "iris": {"value": 0.091, "unit": "m", "min": 0.07, "max": 0.11, "description": "Radius of both irises, in metres. It feeds both eye recipes."},
        },
        "provenance": {
            "kind": "designed",
            "authoring": "scripts/author/automaton.py",
            "note": "Imagined clockwork with decorative joints, gearing and rear housing.",
        },
        "materials": palette,
        "recipes": recipes,
        "parts": parts,
    }


if __name__ == "__main__":
    document = build()
    print(len(parts), "nodes")
    path = Path(__file__).resolve().parents[2] / "examples/automaton.json"
    lines = []
    for key, value in document.items():

        def compact(x):
            return json.dumps(x, ensure_ascii=False, separators=(",", ":"))

        if isinstance(value, dict):
            content = (
                "{\n    "
                + ",\n    ".join(f'"{k}": {compact(v)}' for k, v in value.items())
                + "\n  }"
            )
        elif isinstance(value, list):
            content = "[\n    " + ",\n    ".join(map(compact, value)) + "\n  ]"
        else:
            content = compact(value)
        lines.append(f'  "{key}": {content}')
    path.write_text("{\n" + ",\n".join(lines) + "\n}\n", encoding="utf-8")
