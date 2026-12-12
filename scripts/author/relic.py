"""Regenerate the Meridian VCL source with Python 3.

Dimensions here are millimetres. Keep all evaluated meshes in the Rust core.
Each radial motif belongs to one named, independently editable component.
"""

import json
from math import pi, sin
from pathlib import Path

doc = {
    "version": 1,
    "id": "relic",
    "name": "Celestial Relic — The Meridian",
    "provenance": {
        "kind": "designed",
        "authoring": "scripts/author/relic.py",
        "note": "Ornamental pendant. The reverse, suspension, settings and wheel train are designed.",
    },
    "parameters": {
        "relief": {"value": 0.002, "unit": "m", "min": 0.0005, "max": 0.004, "description": "Height of the raised graduations, hour markers, inlay, ridge, compass stones and sunburst, in metres. Check the fine scrolls after a change."},
        "wire": {"value": 0.00145, "unit": "m", "min": 0.0007, "max": 0.0025, "description": "Tube radius of both rear orbit wires, in metres."},
        "orbit": {"value": 0.002, "unit": "m", "min": 0.001, "max": 0.004, "description": "Opposite vertical lift of the two orbit wires, in metres; it separates them where they cross. Check the crossings in profile when it approaches the wire radius."},
        "jewel": {"value": 0.021, "unit": "m", "min": 0.01, "max": 0.024, "description": "Radius of the central star stone, in metres. Smaller values reveal more of the gold setting; inspect the bezel and claws after a change."},
    },
    "materials": {},
    "parts": [],
}
doc["brief"] = (
    "A gilt observatory pendant with an open clockwork dial. Paired arcs rise above the wheel train. Reserve the strongest colour for the polar stone, then echo it in the four compass points and the cap of a suspended blue counterweight."
)


def mm(x):
    if isinstance(x, (tuple, list)):
        return [mm(v) for v in x]
    if isinstance(x, (int, float)):
        return round(x / 1000, 7) or 0
    return x


def add(id, name, mat=None, shape=None, parent="dial", pos=None, rot=None, scale=None):
    node = {"id": id, "name": name}
    if parent:
        node.update(parent=parent)
    if pos:
        node.update(position=mm(pos))
    if rot:
        node.update(rotation=rot)
    if scale:
        node.update(scale=scale)
    if mat:
        node.update(material=mat)
    if shape:
        node.update(shape=shape)
    doc["parts"].append(node)


def lathe(seg, profile):
    return {"kind": "lathe", "segments": seg, "profile": mm(profile)}


def extrude(depth, profile):
    return {"kind": "extrude", "depth": mm(depth), "profile": mm(profile)}


def sweep(path, r, end=None, seg=6, sub=2, closed=False):
    shape = {
        "kind": "sweep",
        "path": mm(path),
        "radius": mm(r),
        "segments": seg,
        "subdivisions": sub,
    }
    if closed:
        shape["closed"] = True
    if end:
        shape["end_radius"] = mm(end)
    return shape


def gem(sides, r, depth):
    return {"kind": "gem", "radius": mm(r), "sides": sides, "depth": mm(depth)}


def radial(count, shape, phase=0, pos=None):
    shape = {"kind": "radial", "count": count, "motif": shape}
    if phase:
        shape["phase_degrees"] = phase
    if pos:
        shape["offset"] = mm(pos)
    return shape


def kite(width, base, middle, tip, back, front):
    # Four kite faces on the obverse and reverse
    return {
        "kind": "surface",
        "positions": mm(
            [
                (0, base, 0),
                (width, middle, 0),
                (0, tip, 0),
                (-width, middle, 0),
                (0, middle, front),
                (0, middle, -back),
            ]
        ),
        "indices": [
            [0, 1, 4],
            [1, 2, 4],
            [2, 3, 4],
            [3, 0, 4],
            [1, 0, 5],
            [2, 1, 5],
            [3, 2, 5],
            [0, 3, 5],
        ],
    }


def mirror(points):
    return points + [(-x, y) for x, y in reversed(points[1:-1])]


def relief(off):
    return {"param": "relief", "offset": mm(off)}


gold, bronze, electrum, turquoise, enamel, sapphire, gilt, umber = (
    "gold",
    "bronze",
    "electrum",
    "turquoise",
    "enamel",
    "sapphire",
    "gilt",
    "umber",
)


def mat(id, color, metallic, roughness):
    doc["materials"][id] = {"color": color, "metallic": metallic, "roughness": roughness}


mat(electrum, [1.0, 0.885, 0.62], 0.7, 0.22)
mat(gilt, [0.84, 0.48, 0.175], 0.85, 0.29)
mat(umber, [0.21, 0.096, 0.065], 0.7, 0.43)
mat(enamel, [0.032, 0.29, 0.415], 0.28, 0.215)
mat(bronze, [0.48, 0.24, 0.102], 0.85, 0.4)
mat(gold, [0.92, 0.63, 0.3], 0.85, 0.24)
mat(turquoise, [0.018, 0.695, 0.73], 0.08, 0.10)
mat(sapphire, [0.05, 0.385, 0.875], 0.085, 0.10)

# Front and reverse dials share the stepped bronze case.
add("dial", "Hollow astronomical dial", parent=None)
add(
    "rim",
    "Stepped bronze rim",
    bronze,
    lathe(
        112,
        [
            (58, -12),
            (64, -17),
            (74, -17),
            (79, -12),
            (80, -7),
            (80, 4),
            (77, 7),
            (58, 6),
        ],
    ),
)
add(
    "chapter",
    "Midnight enamel annulus",
    enamel,
    lathe(112, [(59.5, 5), (75, 6), (75, 7.1), (66, 7), (59.5, 7.23)]),
)
add(
    "lip",
    "Chamfered gold lip",
    gold,
    lathe(
        112,
        [
            (73, 6),
            (80, 4),
            (81.5, 5),
            (81, 7),
            (80, 8.5),
            (79.5, 8.5),
            (79, 7),
            (75, 7),
            (74.5, 8.4),
            (73.5, 8.4),
        ],
    ),
)
add(
    "bead",
    "Inner raised welt",
    gold,
    lathe(112, [(56.5, 3), (60, 5), (61, 7.5), (60, 9), (58.5, 9), (56.5, 7)]),
)
add(
    "graduation",
    "Ninety-six fine hour marks",
    electrum,
    radial(96, extrude("$relief", [(-0.42, 72.3), (0.42, 72.3), (0, 69.5)]), 1.875),
    pos=(0, 0, 6.6),
)
add(
    "hours",
    "Champlevé lozenges",
    gold,
    radial(16, extrude("$relief", [(0, 62), (2.3, 66), (0, 70), (-2.3, 66)]), 11.25),
    pos=(0, 0, 6.2),
)
add(
    "zenith",
    "Cut faces on the hours",
    electrum,
    radial(16, kite(2.2, 62, 66, 70, 1.3, 2), 11.25, (0, 0, 8)),
)
add(
    "astrolabe",
    "Four-point ascendants",
    gilt,
    radial(
        8,
        extrude(1.7, mirror([(0, 61.2), (1, 65), (4, 66), (1, 67), (0, 70.8)])),
        22.5,
        (0, 0, 6.9),
    ),
)
add(
    "satellites",
    "Heavenly bodies",
    gold,
    radial(8, gem(6, 1.3, 2.4), 22.5, (0, 66, 8.7)),
)
add(
    "skirt",
    "Reverse gold gallery",
    gilt,
    lathe(
        96,
        [
            (59, -12),
            (63, -18),
            (70, -19),
            (76, -16),
            (80, -10),
            (78, -9),
            (73, -14),
            (64, -15),
        ],
    ),
)
add("case", "Equatorial gallery", parent="dial")
add(
    "flute",
    "Oxidised fluting",
    umber,
    lathe(96, [(78, -10), (80.5, -8), (80.5, 4), (79, 5)]),
    "case",
)
add(
    "cincture",
    "Equatorial moulding",
    gilt,
    lathe(96, [(79, -9), (81.2, -9), (81.5, -7), (80.1, -5.7)]),
    "case",
)
add(
    "band",
    "Crown moulding",
    gold,
    lathe(96, [(79, 0.5), (81, 1), (81.6, 2.7), (80, 3.8)]),
    "case",
)
add(
    "pearls",
    "Punches in the outer lip",
    bronze,
    radial(64, lathe(5, [(0, -0.8), (1.2, 0), (0.7, 1), (0, 1.1)]), 0, (0, 77, 7.5)),
    "case",
)
add(
    "vine",
    "Scalloped wave on the crown",
    gilt,
    radial(
        32,
        sweep(
            [
                (-7.6, 76.45, 7.5),
                (-4.3, 77, 7.6),
                (0, 78.35, 7.4),
                (4.5, 77.35, 7.5),
                (7.7, 76.45, 7.5),
            ],
            0.53,
            seg=4,
            sub=2,
        ),
    ),
    "case",
)
add(
    "boss",
    "Raised escutcheons around the case",
    gold,
    radial(
        32,
        sweep(
            [(0, 79, 4), (0, 81.3, 2), (0, 81, -2.5), (0, 81.1, -8), (0, 78, -12)],
            1.2,
            0.9,
            seg=5,
            sub=1,
        ),
    ),
    "case",
)
add(
    "rivet",
    "Diamonds around the equator",
    gilt,
    radial(32, extrude(6, [(0, 79), (4, 80.3), (0, 82.7), (-4, 80.3)]), 5.625, (0, 0, -5.4)),
    "case",
)
add(
    "retainer",
    "Back retaining collar",
    enamel,
    lathe(80, [(58, -12), (62, -18), (71, -19), (71, -18), (62, -15)]),
    "case",
)
add(
    "reverse",
    "Reverse hour markers",
    gold,
    radial(32, kite(2.2, 62, 66, 70, 2, 1), 5.625, (0, 0, -18.7)),
    "case",
)
add("orbits", "Interwoven orbital filigree")

# Interwoven wires on the reverse keep their independent library controls.
for id, name, material, sign in [
    ("ascending", "Rising orbit", electrum, 1),
    ("descending", "Descending orbit", gold, -1),
]:
    lift = "$orbit" if sign == 1 else {"param": "orbit", "scale": -1}
    add(
        id,
        name,
        material,
        {
            "kind": "rosette",
            "petals": 8,
            "radius": mm(46),
            "amplitude": mm(14.5 * sign),
            "wire_radius": "$wire",
            "lift": lift,
        },
        "orbits",
        pos=(0, 0, -7),
    )
add("wheelwork", "Planetary train of the north sky", parent="orbits")


def planet(id, name, metal, shape, z=-4):
    add(id, name, metal, radial(8, shape, 22.5, (0, 44, z)), "wheelwork")


planet(
    "wheel",
    "Eight brass wheels",
    gilt,
    lathe(24, [(9, -1.7), (12, -1.7), (12, 1.55), (9.5, 1.55), (9, 1)]),
)
planet(
    "tooth",
    "Clock teeth",
    gold,
    radial(
        20,
        extrude(2.4, [(-1, 11.8), (1, 11.8), (0.65, 13.4), (-0.65, 13.4)]),
        0,
        (0, 0, -1.2),
    ),
)
planet(
    "spoke",
    "Six-spoke bridges",
    bronze,
    radial(6, extrude(1.8, [(-1.6, 1), (1.6, 1), (0.8, 9.5), (-0.7, 9.5)]), 0, (0, 0, -0.9)),
)
planet(
    "arbor",
    "Turned axles",
    gold,
    lathe(12, [(0, -5), (3, -5), (3, 2), (2, 2.9), (0, 2.9)]),
)
planet("pin", "Axle caps", umber, gem(6, 1.7, 2.95), z=-0.85)
add(
    "lace",
    "Curls around the equinox",
    gold,
    radial(
        8,
        sweep(
            [
                (0, 29, 6),
                (4.7, 36, 7),
                (7, 44, 10),
                (5, 50, 12),
                (-0.5, 53, 11),
                (-7, 51, 9),
                (-9, 46, 9),
                (-7, 42, 10),
                (-3, 42, 10),
                (-1.8, 45, 11),
                (-3.5, 47, 11),
            ],
            1.8,
            0.66,
            sub=3,
        ),
        22.5,
    ),
    "orbits",
)
add(
    "spandrels",
    "Gilded spiral terminals",
    electrum,
    radial(8, gem(6, 1.35, 2), 22.5, (-3.5, 47, 11.3)),
    "orbits",
)
add(
    "tendrils",
    "Diverging filigree sprays",
    gilt,
    radial(
        8,
        sweep(
            [
                (-8, 47, 9),
                (-12, 46, 8),
                (-14, 50, 8),
                (-11, 54.8, 8),
                (-5, 56.9, 8),
                (3, 55, 9),
                (9, 51, 9),
                (11, 45, 9),
                (10, 41, 9),
                (7, 41, 10),
            ],
            0.95,
            0.48,
            seg=5,
        ),
        22.5,
    ),
    "orbits",
)
add("rays", "Celestial wind rose")


def ray(id, name, metal, shape, z):
    add(id, name, metal, radial(4, shape), "rays", pos=(0, 0, z))


ray(
    "points",
    "Cardinal rays",
    gold,
    extrude(
        5.2,
        mirror(
            [
                (0, 20),
                (9, 33),
                (6, 44),
                (4.8, 53),
                (5, 57),
                (7, 61),
                (10.2, 66.5),
                (6, 72),
                (4, 77),
                (4.75, 82),
                (0, 101),
            ]
        ),
    ),
    9,
)
ray(
    "cove",
    "Bronze undercut to the wind rose",
    bronze,
    extrude(3.2, mirror([(0, 21), (8, 33), (4, 55), (8, 67), (3.2, 78), (0, 94)])),
    6,
)
ray(
    "inlay",
    "Tapered midnight channels",
    enamel,
    extrude(
        "$relief",
        mirror(
            [
                (0, 24),
                (7.6, 33),
                (4.5, 44),
                (3.4, 53),
                (4, 58),
                (8.3, 66.5),
                (3.6, 73),
                (2.4, 77),
                (3.3, 82),
                (0, 96),
            ]
        ),
    ),
    13.95,
)
ray(
    "ridge",
    "Pale ridges along the meridian",
    electrum,
    kite(2.3, 32, 38, 57, 1, 2.5),
    relief(13.9),
)
ray("spear", "Faceted finials", gold, kite(2.5, 75, 81, 98, 1.5, 2.3), 16)
ray(
    "cusp",
    "Star at the base of each setting",
    gold,
    kite(1.6, 54, 57, 61, 1.35, 1.8),
    16,
)
add(
    "spur",
    "Upper collar rivets",
    electrum,
    radial(4, gem(5, 1.15, 2), 0, (0, 74.1, 16.5)),
    "rays",
)
add(
    "seats",
    "Gilt cups for turquoise",
    gold,
    radial(
        4,
        lathe(24, [(4, 14), (6.1, 15), (6.15, 17.4), (5.5, 18.3), (4.9, 18.3), (4.8, 17)]),
        0,
        (0, 66.5, 0),
    ),
    "rays",
)
add(
    "cardinals",
    "Four turquoise compass points",
    turquoise,
    radial(4, gem(10, 5.25, 8), 0, (0, 66.5, relief(16.05))),
    "rays",
)


# Wind the two halves of each diagonal around its filigree. Offset the
# fine arris and the dark meander from the same analytic centre line.
def arc(u, side=1, across=0, above=0):
    return [
        side * (1 + 11.5 * sin(pi * u) ** 0.93 + across),
        23 + 50 * u,
        15 + 6 * sin(pi * u) - 5 * u + above,
    ]


for side, id, name in [
    (1, "diagonals", "Pierced intercardinal petals"),
    (-1, "return_arch", "Return arches of the equinox"),
]:
    path = [arc(i / 18, side) for i in range(19)]
    shape = {
        "kind": "profile_sweep",
        "up": [0, 0, 1],
        "path": mm(path),
        "profile": mm(
            [
                (-2.5, -1.7),
                (2.5, -1.7),
                (2.5, 0.65),
                (1.85, 1.3),
                (-1.85, 1.3),
                (-2.5, 0.65),
            ]
        ),
    }
    add(id, name, gold, radial(4, shape, 45), "rays")
    add(
        id + "_trim",
        "Electrum arris",
        electrum,
        radial(
            4,
            sweep([arc(i / 18, side, 1.55, 1.2) for i in range(19)], 0.44, seg=4, sub=1),
            45,
        ),
        "rays",
    )
    add(
        id + "_wave",
        "Dark meander",
        bronze,
        radial(
            4,
            sweep(
                [arc(i / 40, side, 0.7 * sin(i * pi / 2), 1.32) for i in range(1, 40)],
                0.29,
                seg=3,
                sub=1,
            ),
            45,
        ),
        "rays",
    )
add(
    "petals",
    "Four pierced tips",
    gilt,
    radial(
        4,
        sweep(
            [
                (-9, 57, 4),
                (-8, 69, 4),
                (-6, 80, 2),
                (0, 90, -1),
                (6, 80, 2),
                (8, 69, 4),
                (9, 57, 4),
            ],
            1.9,
            seg=6,
            sub=2,
        ),
        45,
    ),
    "rays",
)
add(
    "knots",
    "Pale enamel knots",
    electrum,
    radial(4, gem(6, 4.1, 7.5), 45, (0, 65.8, 11)),
    "rays",
)

# Relief is local to the raised central assembly.
add("heart", "Eye of the pole star", pos=(0, 0, 8))
add(
    "socket",
    "Hollow star mount",
    bronze,
    lathe(64, [(16, -18), (21, -21), (26, -19), (29, -14), (29, 5), (26, 14), (18, 14)]),
    "heart",
)
add(
    "collar",
    "Oxidised collar",
    umber,
    lathe(64, [(26, -17), (30, -14), (30, 7), (28, 11)]),
    "heart",
)
add(
    "seat",
    "Turned base of the crown",
    gold,
    lathe(64, [(27, -17), (31, -14), (31, -12), (28, -10)]),
    "heart",
)
add(
    "halo",
    "Stepped enamel halo",
    enamel,
    lathe(64, [(19, 5), (30, 5), (30.5, 9), (28, 14), (19, 14)]),
    "heart",
)
add(
    "sunburst",
    "Gilded sunburst relief",
    gold,
    radial(16, kite(4.9, 17, 26, 36, 6.5, 6), 11.25, (0, 0, relief(12.05))),
    "heart",
)
add(
    "corona",
    "Smaller rays between the flames",
    gilt,
    radial(16, kite(4.6, 19, 25, 32, 4, 4.3), 0, (0, 0, 12.5)),
    "heart",
)
add(
    "roundel",
    "Star circlet",
    gilt,
    lathe(
        64,
        [
            (20, 10),
            (24, 12),
            (26, 16),
            (26, 18),
            (25.5, 19.5),
            (24, 18.9),
            (22.55, 19.5),
            (20, 17),
        ],
    ),
    "heart",
)
add(
    "bezel",
    "Bevelled crown",
    electrum,
    lathe(32, [(18.5, 12), (23, 13), (23, 19), (21, 21), (18.5, 18)]),
    "heart",
)
add(
    "star",
    "Sixteen facet polar sapphire",
    turquoise,
    gem(16, "$jewel", 26),
    "heart",
    pos=(0, 0, 21),
)
add(
    "petites",
    "Eight claw cups",
    gold,
    radial(
        8,
        lathe(12, [(0, 14), (2.45, 15), (2.45, 19.15), (1.9, 20.5), (0, 20.5)]),
        0,
        (0, 23.75, 0),
    ),
    "heart",
)
add(
    "lapis",
    "Turquoise cabochons",
    turquoise,
    radial(8, gem(8, 1.55, 3.8), 0, (0, 23.75, 20.6)),
    "heart",
)
add(
    "claws",
    "Four electrum talons",
    electrum,
    radial(
        4,
        sweep([(0, 24, 17), (0, 20.8, 24), (0, 19.25, 26), (0, 17.1, 28)], 1.65, 0.85),
        45,
    ),
    "heart",
)

add(
    "chase",
    "Braided chase around the pole star",
    bronze,
    radial(
        16,
        sweep(
            [
                (-4.75, 23.9, 19.2),
                (-2, 24.85, 19.3),
                (0, 24.5, 19.45),
                (2, 23.45, 19.25),
                (4.75, 23.9, 19.2),
            ],
            0.42,
            seg=4,
        ),
        0,
    ),
    "heart",
)
add(
    "backsight",
    "Retaining ring of the pavilion",
    gold,
    lathe(48, [(16, -16), (19, -21), (22, -21.5), (23, -20), (21, -18)]),
    "heart",
)
add(
    "rear_studs",
    "Pavilion bosses",
    gilt,
    radial(16, gem(5, 1.2, 2.6), 0, (0, 20.7, -21.3)),
    "heart",
)
add(
    "horizon",
    "Gilt bridge across each pair of rings",
    gold,
    radial(4, sweep([(-5, 63, 12), (0, 63, 13), (5, 63, 12)], 1.2, seg=6), 45),
    "rays",
)
add(
    "chronos",
    "The inner hour wheel",
    gilt,
    lathe(96, [(53, -3.3), (56.7, -3.3), (57, 2), (56, 3), (53, 1.9)]),
    "wheelwork",
)
add(
    "idler",
    "Inward facing teeth",
    bronze,
    radial(64, extrude(2.7, [(-1, 51), (1, 51), (1.5, 54), (-1.5, 54)]), 0, (0, 0, -1.25)),
    "wheelwork",
)
add(
    "trellis",
    "Tapered gates beneath the pierced tips",
    gilt,
    radial(
        4,
        sweep(
            [
                (0, 23, 6),
                (5, 32, 6),
                (6, 40, 7),
                (5.5, 50, 5),
                (0, 56, 4),
                (-5.5, 50, 5),
                (-6, 40, 7),
                (-5, 32, 6),
            ],
            1.1,
            seg=6,
            closed=True,
        ),
        45,
    ),
    "rays",
)
add(
    "palmette",
    "Paired astral scrolls",
    electrum,
    radial(
        4,
        sweep(
            [
                (-3, 30, 9),
                (-7, 38, 10),
                (-5.5, 44, 11),
                (0, 46, 11),
                (3, 43, 11),
                (2, 40, 11),
                (0.3, 40, 11),
            ],
            1.15,
            0.42,
            seg=6,
            sub=3,
        ),
        45,
    ),
    "orbits",
)
add(
    "counter_scroll",
    "Trailing tendrils",
    gold,
    radial(
        4,
        sweep(
            [(0, 46, 11), (6, 51, 11), (8, 46, 11), (5, 43, 11), (3, 44, 11)],
            1,
            0.46,
            seg=6,
            sub=3,
        ),
        45,
    ),
    "orbits",
)
add(
    "equator",
    "Fine gilt track inside the annulus",
    electrum,
    lathe(112, [(57.9, 7.7), (59, 8.5), (58.75, 9.3), (58.25, 9.3)]),
)
add(
    "punctuation",
    "Dark points at the foot of the dial",
    bronze,
    radial(48, kite(0.65, 57.8, 59, 60.1, 0.7, 0.7), 3.75, (0, 0, 9.25)),
)
whorl = [
    (0, 54, 15.95),
    (2, 51, 16.3),
    (2.5, 45, 16),
    (3.8, 40, 16.25),
    (5.4, 39, 16.15),
    (6, 41.25, 16),
    (4.5, 42.5, 16),
    (4.1, 41.4, 16),
]
add(
    "tiny_scrolls",
    "Volutes in the arms of the wind rose",
    gold,
    radial(4, sweep(whorl, 0.54, 0.35, seg=5)),
    "rays",
)
add(
    "tiny_scrolls_left",
    "Reflected meridian volutes",
    gold,
    radial(4, sweep([(-x, y, z) for x, y, z in whorl], 0.54, 0.35, seg=5)),
    "rays",
)

# The jump rings turn about Y. The drop is modelled in the link frame.
add(
    "loop",
    "Hanging bail",
    gold,
    lathe(
        48,
        [
            (10, -2),
            (11, -3.2),
            (13, -3.2),
            (14, -2),
            (14, 2),
            (13, 3.2),
            (11, 3.2),
            (10, 2),
        ],
    ),
    pos=(0, 112, 3),
)
add(
    "intaglio",
    "Oxidised recess around the bail",
    umber,
    lathe(48, [(11, 3), (13, 3), (12.8, 3.5), (11.2, 3.5)]),
    "loop",
)
add(
    "punch",
    "Stamped chevrons around the bail",
    electrum,
    radial(
        28,
        extrude(
            0.55,
            [
                (-1, 11.25),
                (0.5, 11.95),
                (-1, 12.7),
                (-1, 12.3),
                (-0.2, 11.95),
                (-1, 11.55),
            ],
        ),
        0,
        (0, 0, 3.4),
    ),
    "loop",
)
add(
    "clasp",
    "Captive link",
    gilt,
    lathe(32, [(4, -1.8), (5, -2.5), (7, -2.3), (8, 0), (7, 2.3), (5, 2.5), (4, 1.8)]),
    pos=(0, 97, 5),
    rot=(0, 90, 0),
    scale=(1.35, 1, 1),
)
add(
    "inset",
    "Enamel inset on the clasp",
    enamel,
    lathe(32, [(7, -1), (8.2, -0.8), (8.2, 0.8), (7, 1)]),
    "clasp",
)
add(
    "stirrup",
    "Upper suspension eye",
    gold,
    lathe(24, [(3, -2), (5, -2), (6, 0), (4, 2), (3, 2)]),
    pos=(0, 89, 6),
)
add(
    "link",
    "Counterweight link",
    gold,
    lathe(32, [(4.6, -1), (6, -1.6), (7, 0), (6, 1.6), (4.6, 1)]),
    pos=(0, -103, 10),
)
add(
    "jump",
    "Pivoted counterweight eye",
    gilt,
    lathe(24, [(2.8, -1), (4, -1.5), (5, 0), (4, 1.5), (2.8, 1)]),
    "link",
    pos=(0, -8, 0),
    rot=(0, 90, 0),
)
add(
    "drop",
    "Suspended sapphire",
    sapphire,
    gem(8, 12.6, 20),
    "link",
    pos=(0, -33, 0),
    scale=(1, 1.67, 1),
)
add(
    "cage",
    "Open gold pendulum cage",
    gold,
    sweep(
        [
            (0, -10, 0),
            (8.7, -17, 0),
            (13, -34, 0),
            (8, -46, 0),
            (0, -55, 0),
            (-8, -46, 0),
            (-13, -34, 0),
            (-8.7, -17, 0),
        ],
        1.1,
        seg=6,
        sub=3,
        closed=True,
    ),
    "link",
)
add(
    "cap",
    "Turned cap of the drop",
    bronze,
    lathe(32, [(0, -10), (5, -10), (6, -12), (6, -14), (11, -22), (10, -23), (0, -22)]),
    "link",
    rot=(-90, 0, 0),
)
add(
    "cap_lip",
    "Gilt pendulum lip",
    gold,
    lathe(32, [(9, -20), (12, -22), (12, -23), (9, -23)]),
    "cap",
)
add(
    "cap_bands",
    "Ball finial",
    gold,
    lathe(32, [(0, -13), (6.5, -13), (6.5, -12), (5, -11), (5, -10), (3, -9), (0, -9)]),
    "cap",
)
add(
    "cap_flutes",
    "Pendant crown fluting",
    gold,
    radial(
        8,
        sweep(
            [(0, 4, -12), (0, 6, -14), (0, 10.8, -21), (0, 11.5, -23), (0, 11.6, -28)],
            1.15,
            0.42,
            seg=5,
            sub=2,
        ),
        0,
    ),
    "cap",
)
add(
    "cap_seat",
    "Setting for the small drop stone",
    gold,
    lathe(20, [(0, -3), (4, -1), (4, 1), (3, 2), (0, 2)]),
    "link",
    pos=(0, -17.5, 8.4),
    rot=(-32, 0, 0),
)
add(
    "cap_gem",
    "Small turquoise on the drop",
    turquoise,
    gem(8, 3.2, 5),
    "cap_seat",
    pos=(0, 0, 2.05),
)
add(
    "finial",
    "Lowest point of the pendulum",
    gold,
    lathe(8, [(0, -59), (5.5, -49), (1, -50), (0, -50)]),
    "link",
    rot=(-90, 0, 0),
)

add(
    "taper",
    "Finial setting",
    gilt,
    radial(4, sweep([(0, 4.7, -50), (0, 6, -48), (0, 7.3, -45)], 1.2, 0.36, seg=5), 45),
    "finial",
)
add(
    "drops",
    "Droplet accents at the cap edge",
    gilt,
    radial(8, gem(6, 1.12, 2.65), 22.5, (0, 11.4, -22.3)),
    "cap",
)
add(
    "pendant_scrolls",
    "Small leaves on the cap",
    gold,
    radial(
        8,
        sweep(
            [
                (0, 5.6, -14),
                (2.4, 7.5, -16.3),
                (2.9, 9.25, -19),
                (1.2, 9.75, -19.7),
                (1, 9.5, -18.5),
            ],
            0.51,
            0.35,
            seg=4,
        ),
    ),
    "cap",
)

for id, metal in doc["materials"].items():
    if id in [sapphire, turquoise]:
        metal.update(transmission=0.64)
    else:
        metal.update(grain=0.22 if id in [gold, electrum] else 0.395, smooth=True)


# Keep each named component together, including its placement. Numerical
# arrays in the longer sweeps wrap at control point boundaries.
def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def format_part(part):
    head = compact({k: v for k, v in part.items() if k != "shape"})
    if "shape" not in part:
        return "    " + head
    shape = compact(part["shape"])
    rows = []
    line = ""
    for i, chunk in enumerate(shape.split("],[")):
        if i and len(line) + len(chunk) > 118:
            rows.append(line + "],")
            line = "[" + chunk
        else:
            line += ("],[" if i else "") + chunk
    rows.append(line)
    return "    {\n      " + head[1:-1] + ',\n      "shape":' + "\n        ".join(rows) + "\n    }"


if __name__ == "__main__":
    target = Path(__file__).resolve().parents[2] / "examples" / "relic.json"
    header = json.dumps(
        {k: v for k, v in doc.items() if k not in ("parts", "materials")},
        indent=2,
        ensure_ascii=False,
    )
    palette = ",\n".join(f'    "{name}": {compact(m)}' for name, m in doc["materials"].items())
    bodies = ",\n".join(format_part(part) for part in doc["parts"])
    target.write_text(
        header[:-2]
        + ',\n  "materials": {\n'
        + palette
        + '\n  },\n  "parts": [\n'
        + bodies
        + "\n  ]\n}\n",
        encoding="utf-8",
    )
