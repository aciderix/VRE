"""Rebuild examples/sanctuary.json from the repository root with Python 3."""

import json
from math import cos, degrees, pi, sin, sqrt, tau
from pathlib import Path
from random import Random

rng = Random(311)
uniform, choice = rng.uniform, rng.choice

doc = {
    "version": 4,
    "id": "sanctuary",
    "name": "Abandoned Sanctuary — The Drowned Sun",
    "brief": "A forgotten solar shrine on a flooded basalt terrace. The east drum has fallen, the west lantern is tilting and the bell has lost its tongue. Keep the solar eye visible through the broken court. A wild maple is slowly overtaking the eaves.",
    "provenance": {
        "kind": "designed",
        "authoring": "scripts/author/sanctuary.py",
        "note": "Imagined flood, overgrowth and damage. Turquoise glass represents standing water.",
    },
    "parameters": {
        "tide": {"value": 0.12, "unit": "m", "min": 0.0, "max": 0.3, "description": "Water height, in metres. The floating lilies rise with it; the historical high-water mark of the patina is separate."},
        "sun_turn": {"value": 16, "unit": "deg", "min": -180, "max": 180, "description": "Rotation of the broken solar ring, in degrees."},
        "bell_swing": {"value": -6, "unit": "deg", "min": -25, "max": 25, "description": "Tilt of the bell around its hanging point, in degrees."},
        "wire": {"value": 0.025, "unit": "m", "min": 0.01, "max": 0.04, "description": "Radius of the chime cords, in metres."},
    },
    "materials": {},
    "recipes": {},
    "parts": [],
}
for key, hexvalue in {
    "basalt": "25313c",
    "slate": "49606a",
    "limestone": "dac092",
    "sand": "b19876",
    "ivory": "ffe0a2",
    "cedar": "bc3018",
    "bark": "592f1a",
    "red": "bc4124",
    "patina": "378582",
    "jade": "1c6164",
    "dusk": "183442",
    "gold": "f2b64c",
    "brass": "af6132",
    "amber": "ffeaa0",
    "pool": "20c5b8",
    "foam": "9adbbe",
    "lichen": "87972e",
    "moss": "485d2e",
    "grass": "babc43",
    "scarlet": "fa1710",
    "carmine": "85102a",
    "orange": "ff541e",
    "honey": "ff9330",
    "ruby": "b90524",
    "redleaf": "ff2721",
    "sap": "9d5631",
    "umber": "6b392a",
    "opal": "26edff",
    "rose": "ff739c",
    "petal": "ffe2e2",
    "charcoal": "172433",
    "wet": "1a5260",
    "white": "dffffa",
    "glint": "ffe387",
}.items():
    mat = {
        "color": [round(c / 255, 3) for c in bytes.fromhex(hexvalue)],
        "roughness": 0.81,
    }
    if key in ["brass", "gold", "amber", "jade", "patina", "dusk", "pool", "foam"]:
        mat.update(
            metallic=0.6 if key != "pool" else 0.17,
            roughness=0.29 if key in ("gold", "pool", "foam") else 0.43,
        )
    doc["materials"][key] = mat


def part(id, name, parent=None, pos=None, shape=None, mat=None, rot=None, scale=None, *, free_role=None):
    n = {"id": id, "name": name}
    for k, v in {
        "parent": parent,
        "position": pos,
        "shape": shape,
        "material": mat,
        "rotation": rot,
        "scale": scale,
    }.items():
        if v:
            n[k] = v
    if free_role:
        n["role"] = free_role
        n["provenance"] = {"kind": "designed", "evidence": "scripts/author/sanctuary.py"}
        n["relations"] = [{"kind": "free"}]
    doc["parts"].append(n)
    return id


def ext(profile, d):
    return {"kind": "extrude", "profile": profile, "depth": d}


def rotp(x, y, a):
    return [x * cos(a) - y * sin(a), x * sin(a) + y * cos(a)]


def lathe(p, n=16):
    return {"kind": "lathe", "segments": n, "profile": p}


def urn(id, name, p, pos, mat, parent="court", n=16, rotation=(-90, 0, 0), scale=None):
    return part(id, name, parent, pos, lathe(p, n), mat, rotation, scale)


def sweep(path, r, r2=None, sub=3):
    return dict(
        kind="sweep", path=path, radius=r, subdivisions=sub, **({"end_radius": r2} if r2 else {})
    )


def stem(id, name, path, r, r2=None, mat="bark", parent="maple", sub=3):
    return part(id, name, parent, None, sweep(path, r, r2, sub), mat)


def radial(sh, n, ph=0):
    return {"kind": "radial", "count": n, "motif": sh, "phase_degrees": ph}


def rec(name, shape, **parameters):
    doc["recipes"][name] = {"shape": shape, "parameters": parameters}


def ref(name, **args):
    return {"recipe": name, "args": args}


part("court", "The flood court")
urn(
    "rock",
    "Dark basalt promontory",
    [
        [0, -1.15],
        [2.65, -1.15],
        [3.4, -0.92],
        [3.42, -0.8],
        [3.94, -0.44],
        [4.06, -0.15],
        [3.88, -0.09],
        [0, -0.09],
    ],
    (0, 0, 0),
    "basalt",
    n=13,
    scale=[1, 1, 1],
)
urn(
    "strata",
    "Sediment seam",
    [[3.41, -0.8], [3.59, -0.76], [3.68, -0.58], [3.7, -0.54], [3.1, -0.54]],
    (0, 0, 0),
    "slate",
    n=13,
    scale=[1.1, 1, 1],
)
urn(
    "pavement",
    "Flooded pavement",
    [[0, -0.17], [4.23, -0.17], [4.27, -0.11], [4.17, 0.08], [0, 0.08]],
    (0, 0, 0),
    "slate",
    n=16,
)
urn(
    "water",
    "Turquoise tidal pool",
    [[0, -0.06], [4.09, -0.06], [4.13, 0], [0, 0]],
    [0, "$tide", 0],
    "pool",
    n=80,
)
urn(
    "kerb",
    "Chipped stone curb",
    [[4, 0.025], [4.16, 0.025], [4.25, 0.04], [4.23, 0.09], [4.09, 0.103]],
    (0, 0, 0),
    "brass",
    n=48,
)
part(
    "merlons",
    "Sluice gate caps",
    "court",
    [0, 0.045, 0],
    radial(ext([(-0.27, 4), (0.27, 4), (0.23, 4.35), (-0.23, 4.35)], 0.058), 16),
    "limestone",
    [-90, 0, 0],
)
# Chipped slabs with flattened corners
rec(
    "slab",
    ext(
        [
            [-1, -0.72],
            [-0.81, -1],
            [0.85, -1],
            [1, -0.87],
            [1, 0.59],
            [0.86, 1],
            [-0.96, 1],
            [-1, 0.9],
        ],
        "$height",
    ),
    height=0.14,
)
doc["recipes"]["slab"]["shape"].update(kind="bevel", width=0.026)


def slab(id, name, x, y, z, w, d, h, mat, rot=0, parent="court"):
    part(
        id,
        name,
        parent,
        [x, y, z],
        ref("slab", height=h),
        mat,
        [-90, 0, rot],
        [w, d, 1],
    )


slab("isle", "Sanctum podium", 0, 0.02, -0.64, 2.95, 1.56, 0.54, "basalt")
slab("ledge", "Carved apron", 0, 0.4, -0.64, 3.04, 1.7, 0.15, "sand")
slab("dais", "Upper paving stones", 0, 0.55, -0.64, 2.98, 1.6, 0.11, "limestone")
for i, (y, z) in enumerate([(0.08, 2.48), (0.23, 2), (0.37, 1.54), (0.51, 1.08)]):
    slab(
        "step" + str(i),
        "Tread " + str(i + 1),
        0.01 * i,
        y,
        z,
        1.45 - i * 0.07,
        0.3,
        0.15,
        ("sand", "limestone")[i % 2],
        i % 2,
    )
for i, (x, z) in enumerate([(-0.35, 3.11), (0.53, 3.04), (0.25, 3.62)]):
    slab(
        "shard" + str(i),
        "Displaced stepping stone",
        x,
        0.04,
        z,
        0.53,
        0.27,
        0.15,
        ("sand", "limestone")[i % 2],
        [-9, 15, -18][i],
    )
# Structural frame
part("house", "The empty belfry", "court", [0, 0.66, -0.64])
rec(
    "pier",
    lathe(
        [
            [0, 0],
            [0.45, 0],
            [0.45, 0.14],
            [0.39, 0.21],
            [0.35, 0.25],
            [0.33, 0.45],
            [0.36, 0.51],
            [0.36, 0.55],
            [0, 0.55],
        ],
        10,
    ),
)
rec(
    "post",
    lathe(
        [
            [0, 0.44],
            [0.247, 0.44],
            [0.247, 0.6],
            [0.236, 0.75],
            [0.218, 3.3],
            [0.288, 3.41],
            [0.28, 3.51],
            [0, 3.51],
        ],
        12,
    ),
)
rec(
    "collar",
    lathe(
        [
            [0.213, 0],
            [0.266, 0],
            [0.27, 0.048],
            [0.251, 0.08],
            [0.251, 0.19],
            [0.27, 0.205],
            [0.27, 0.25],
            [0.207, 0.25],
        ],
        12,
    ),
)
for prefix, x, z in [
    ("west", -1.8, 0.84),
    ("east", 1.8, 0.84),
    ("northwest", -1.8, -0.84),
    ("northeast", 1.8, -0.84),
]:
    group = part(prefix, "Belfry pillar · " + prefix, "house", [x, 0, z])
    for key, title, h, y, mat in [
        ("plinth", "Octagonal plinth", "pier", 0, "sand"),
        ("post", "Vermilion column", "post", 0, "cedar"),
        ("foot", "Copper foot", "collar", 0.57, "patina"),
        ("band", "Crown binding", "collar", 3.04, "gold"),
    ]:
        part(prefix + "_" + key, title, group, [0, y, 0], ref(h), mat, [-90, 0, 0])
    part(
        prefix + "_corbel",
        "Wing corbel",
        group,
        [0, 3.27, -0.27],
        ext(
            [
                [-0.62, 0.45],
                [-0.62, 0.32],
                [-0.44, 0.32],
                [-0.28, 0.09],
                [-0.2, 0],
                [0.2, 0],
                [0.28, 0.09],
                [0.44, 0.32],
                [0.62, 0.32],
                [0.62, 0.45],
            ],
            0.54,
        ),
        "red",
    )
    if z > 0:
        part(
            prefix + "_brace",
            "Bowed diagonal brace",
            group,
            [0, 3.35, 0],
            ext([[0.13, 0], [0.85, 0], [0.22, -0.67], [0.13, -0.67]], 0.11),
            "brass",
            [0, 0 if x < 0 else 180, 0],
        )
        part(
            prefix + "_peg",
            "Exposed golden cap",
            group,
            [0, 3.48, 0.287],
            {"kind": "gem", "radius": 0.122, "depth": 0.083, "sides": 8},
            "gold",
        )


# The rooftop is assembled from sweeping profiles over two slopes. Layered ends meet ridge and flared horns.
def roofline(height):
    return [
        [-2.95, height + 0.44],
        [-2.65, height + 0.25],
        [-2.05, height + 0.14],
        [-1.42, height + 0.06],
        [-0.65, height + 0.01],
        [0, height],
        [0.65, height + 0.01],
        [1.42, height + 0.06],
        [2.05, height + 0.14],
        [2.65, height + 0.25],
        [2.95, height + 0.44],
    ]


def tilecourse(id, name, y, w, z, d, mat, span=1):
    p = roofline(0)
    part(
        id,
        name,
        "house",
        [0, y, z],
        ext(p + [[x, k + w * (0.34 if abs(x) > 2.94 else 1)] for x, k in p[::-1]], d),
        mat,
        None,
        [span, 1, 1],
    )


tilecourse("lintel", "Inner lintel", 3.59, 0.23, -1.115, 2.23, "cedar", 0.89)
tilecourse("shade", "Carved soffit", 3.79, 0.132, -1.46, 2.92, "brass")
tilecourse("nose", "Glazed eaves", 3.89, 0.114, -1.6, 3.2, "jade", 1.04)
for i in range(5):
    m = 1.55 - i * 0.279
    tilecourse(
        "course" + str(i),
        "Green tile course " + str(i + 1),
        3.99 + i * 0.127,
        0.163,
        -m,
        m * 2,
        "patina" if i % 2 == 0 else "jade",
        1 - i * 0.069,
    )
tilecourse("crest", "Bronze crest", 4.61, 0.14, -0.185, 0.37, "gold", 0.76)
# Gable crowns
for s, side in ((1, "east"), (-1, "west")):
    stem(
        side + "_finial",
        "Cast wave ridge end",
        [
            [s * 1.68, 4.9, 0],
            [s * 2.08, 5.02, 0],
            [s * 2.33, 5.34, 0],
            [s * 2.22, 5.48, 0],
            [s * 2.12, 5.37, 0],
        ],
        0.12,
        0.032,
        "gold",
        "house",
        5,
    )
    stem(
        side + "_eave",
        "Carved roof horn",
        [[s * 2.65, 4.29, 1.51], [s * 3.0, 4.47, 1.51], [s * 3.23, 4.77, 1.51]],
        0.087,
        0.012,
        "gold",
        "house",
    )
    for j in range(2):
        dz = 1.55 - j * 0.5
        yy = 4.21 + j * 0.2
        xx = s * (2.76 - j * 0.1)
        stem(
            side + "_rope" + str(j),
            "Belfry cord",
            [(xx, yy, dz), (xx, yy - 0.59 + j * 0.22, dz)],
            "$wire",
            None,
            "gold",
            "house",
        )
        urn(
            side + "_chime" + str(j),
            "Beaten copper chime",
            [
                [0.088, 0],
                [0.145, 0],
                [0.11, 0.048],
                [0.067, 0.202],
                [0, 0.214],
                [0, 0.145],
                [0.059, 0.14],
            ],
            (xx, yy - 0.71 + j * 0.22, dz),
            "brass",
            "house",
            10,
        )
        part(
            side + "_tag" + str(j),
            "Prayer tag",
            "house",
            [xx, yy - 1.14 + j * 0.22, dz],
            ext(
                [[-0.065, 0.46], [0.065, 0.46], [0.067, 0], [0, 0.09], [-0.065, 0]],
                0.022,
            ),
            "red",
            [0, 0, 3 * s],
        )
# Gold tear drops round the arch
part("sun", "The broken solar clock", "house", [0, 2.025, -0.18], rot=[0, "$sun_turn", 0])
urn(
    "sunring",
    "Hollow jade oculus",
    [
        [1.136, -0.135],
        [1.224, -0.164],
        [1.32, -0.098],
        [1.32, 0.081],
        [1.273, 0.156],
        [1.155, 0.145],
        [1.136, 0.084],
    ],
    (0, 0, 0),
    "jade",
    "sun",
    48,
    (0, 0, 0),
)
for i, r in enumerate([1.13, 1.29]):
    urn(
        "fillet" + str(i),
        "Gilded bead",
        [[r - 0.013, 0.12], [r + 0.04, 0.11], [r + 0.045, 0.16], [r, 0.19]],
        (0, 0, 0),
        "gold",
        "sun",
        48,
        (0, 0, 0),
    )
part(
    "hourlines",
    "Gilt gnomons",
    "sun",
    [0, 0, 0.137],
    radial(ext([[-0.08, 1.22], [0, 1.47], [0.08, 1.22], [0, 1.14]], 0.068), 24),
    "gold",
)
part(
    "stars",
    "Crystal hour markers",
    "sun",
    [0, 0, 0.193],
    radial(ext([[0, 1.19], [0.043, 1.23], [0, 1.29], [-0.043, 1.23]], 0.027), 12),
    "amber",
)
part(
    "mount",
    "Sundial suspension",
    "house",
    [0, 3.78, 1.447],
    ext([[0, -0.416], [0.33, 0], [0, 0.37], [-0.33, 0]], 0.18),
    "gold",
)
part(
    "jewel",
    "North star",
    "mount",
    [0, 0, 0.192],
    {"kind": "gem", "radius": 0.2, "depth": 0.16, "sides": 8},
    "opal",
)
part(
    "pendulum",
    "Wandering votive bell",
    "house",
    [0, 3.63, 0.69],
    rot=[0, 0, "$bell_swing"],
)
stem("hanging", "Bell cord", [[0, 0, 0], [0, -0.89, 0]], 0.042, None, "brass", "pendulum")
urn(
    "handle",
    "Bell bail",
    [[0.125, -0.04], [0.176, -0.04], [0.176, 0.04], [0.125, 0.04]],
    (0, -0.97, 0),
    "gold",
    "pendulum",
    16,
    (0, 0, 0),
)
urn(
    "bell",
    "Patinated lost bell",
    [
        [0.53, 0],
        [0.6, 0],
        [0.64, 0.073],
        [0.54, 0.18],
        [0.43, 0.68],
        [0.4, 0.8],
        [0.28, 0.9],
        [0.094, 0.95],
        [0.073, 1.01],
        [0, 1.01],
        [0, 0.85],
        [0.215, 0.826],
        [0.354, 0.74],
    ],
    (0, -2.066, 0),
    "patina",
    "pendulum",
    24,
)
for i, (r, h) in enumerate([(0.62, 0.073), (0.54, 0.185), (0.445, 0.66), (0.41, 0.761)]):
    urn(
        "ribbon" + str(i),
        "Bell band",
        [
            [r - 0.03, -0.034],
            [r + 0.022, -0.032],
            [r + 0.018, 0.035],
            [r - 0.044, 0.038],
        ],
        (0, -2.066 + h, 0),
        "gold",
        "pendulum",
        24,
    )
part(
    "flame",
    "Flame ornament band",
    "pendulum",
    [0, -2.058, 0],
    radial(ext([[-0.078, 0.522], [0, 0.561], [0.078, 0.522], [0, 0.49]], 0.156), 16),
    "gold",
    [-90, 0, 0],
)
# Pair of lanterns
for sign, card in [(1, "eastern"), (-1, "western")]:
    p = part(
        card,
        "Sun lantern",
        "court",
        [sign * 2.12, 0.15, 2.02],
        rot=[0, 0, 0 if sign == 1 else 12],
    )
    urn(
        p + "_base",
        "Limestone base",
        [
            [0, 0],
            [0.54, 0],
            [0.48, 0.21],
            [0.38, 0.26],
            [0.288, 0.31],
            [0.193, 0.46],
            [0.18, 0.88],
            [0.245, 0.97],
            [0.51, 1.097],
            [0.44, 1.22],
            [0, 1.22],
        ],
        (0, 0, 0),
        "sand",
        p,
        8,
    )
    urn(
        p + "_halo",
        "Honey glass",
        [[0, 0], [0.28, 0], [0.245, 0.41], [0, 0.41]],
        (0, 1.22, 0),
        "amber",
        p,
        8,
    )
    urn(
        p + "_cap",
        "Stone cap",
        [
            [0, 0],
            [0.545, 0],
            [0.56, 0.053],
            [0.458, 0.13],
            [0.23, 0.239],
            [0.1, 0.42],
            [0.13, 0.53],
            [0, 0.61],
        ],
        (0, 1.63, 0),
        "slate",
        p,
        8,
    )
    part(
        p + "_cage",
        "Window tracery",
        p,
        [0, 1.2, 0],
        radial(ext([[-0.046, 0.23], [0.046, 0.23], [0.038, 0.33], [-0.038, 0.33]], 0.48), 6),
        "brass",
        [-90, 0, 0],
    )
# broken tower
urn(
    "stump",
    "Lost column",
    [[0, 0], [0.45, 0], [0.47, 0.22], [0.35, 0.34], [0.32, 0.87], [0, 0.87]],
    [2.98, 0.09, 1.02],
    "sand",
    "court",
    10,
)
urn(
    "drum",
    "Fallen drum",
    [[0, 0], [0.33, 0], [0.35, 0.78], [0.4, 0.95], [0.32, 1.05], [0, 1.05]],
    [3.62, 0.414, -1.23],
    "limestone",
    "court",
    10,
    [-3, -7, 7],
)
part("maple", "Wild maple", "court", [-3.48, 0.09, -0.26])
stem(
    "trunk",
    "Ancient trunk",
    [
        [0.23, -0.17, 0],
        [0.26, 0.9, 0.16],
        [-0.42, 1.93, -0.33],
        [0.045, 2.72, -0.31],
        [-0.37, 3.8, -0.25],
        [0.52, 5.63, -0.046],
        [1.13, 6.64, -0.77],
        [2.6, 7.22, -0.31],
    ],
    0.43,
    0.053,
)
stem(
    "twine",
    "Forked stem",
    [
        [-0.17, 0.23, 0.33],
        [-0.38, 1.42, 0.09],
        [-0.14, 2.4, -0.01],
        [-0.36, 3.8, -0.22],
        [-1.42, 4.35, -0.73],
        [-1.67, 5.05, -0.3],
    ],
    0.217,
    0.035,
)
stem(
    "west_limb",
    "Cantilever branch",
    [
        [-0.36, 2.04, -0.22],
        [-0.99, 2.98, 0.034],
        [-1.18, 3.63, 0.43],
        [-1.96, 4.04, 0.5],
    ],
    0.18,
    0.053,
)
stem(
    "top_limb",
    "Canopy branch",
    [
        [0.366, 5.28, -0.067],
        [-0.21, 5.8, -0.03],
        [-1.11, 5.97, 0.2],
        [-1.38, 6.03, 0.22],
    ],
    0.18,
    0.023,
)
stem(
    "low_limb",
    "Low bough over the steps",
    [[-0.4, 1.05, 0.049], [0.2, 2.23, 0.51], [0.3, 3.02, 1], [1.23, 3.62, 1.2]],
    0.165,
    0.034,
)
stem(
    "sprout",
    "Reaching toward the sun",
    [[0.93, 6.43, -0.43], [1.11, 7.52, -0.65], [1.74, 7.63, -0.45]],
    0.124,
    0.047,
)
for i, path in enumerate(
    [
        [
            [0, 1.5, 0.09],
            [0.05, 0.77, 0.332],
            [0.49, 0.62, 1.1],
            [0.62, 0.45, 1.86],
            [0.35, 0.04, 2.54],
        ],
        [
            [-0.36, 1.28, -0.15],
            [-0.55, 0.48, 0.06],
            [-0.61, 0.12, 0.63],
            [-0.68, 0.083, 1.62],
        ],
        [
            [0.06, 1.62, 0.1],
            [0.37, 0.96, 0.35],
            [0.91, 0.54, 0.11],
            [1.48, 0.5, 0.56],
            [1.78, 0.53, 1.66],
            [1.56, 0.052, 2.59],
        ],
        [[0.087, 0.79, 0.07], [0.42, 0.6, -0.83], [1.07, 0.1, -1.62]],
        [
            [0.34, 0.79, 0.74],
            [0.128, 0.48, 1.23],
            [0.41, 0.2, 1.84],
            [0.16, -0.036, 2.17],
        ],
        [
            [1.12, 0.51, 0.22],
            [1.69, 0.55, 0.63],
            [2.0, 0.57, 0.96],
            [2.22, 0.55, 1.11],
            [2.74, 0.19, 2.33],
        ],
    ]
):
    stem("root" + str(i), "Exposed root", path, 0.164 - i * 0.016, 0.024)


# Crown clusters share a folded palmate blade, with seven lobes around one vein junction.
# The blades curl down at the tips. Each spray turns independently around its twig.
def leaf_shape(pitch=0):
    outline = [
        (0, -0.12),
        (0.04, 0.18),
        (0.34, 0.08),
        (0.24, 0.23),
        (0.57, 0.34),
        (0.4, 0.42),
        (0.76, 0.72),
        (0.43, 0.64),
        (0.49, 0.81),
        (0.27, 0.69),
        (0.46, 1.14),
        (0.13, 0.84),
        (0.17, 0.99),
        (0, 1.39),
    ]
    outline += [(-x, y) for x, y in outline[-2:0:-1]]
    pts = []
    for x, y in outline:
        z = 0.12 * sin(y * 3) - 0.21 * abs(x) - 0.19 * y * y
        pts.append([x, *rotp(y, z, pitch)])
    return {
        "kind": "surface",
        "positions": pts + [[0, *rotp(0.36, 0.14, pitch)]],
        "indices": [[len(pts), j, (j + 1) % len(pts)] for j in range(len(pts))],
    }


rec("leaf", leaf_shape())
for n, pitch in enumerate([-0.12, 0.41, 0.83]):
    spray = radial(leaf_shape(pitch), 5, 7 + n * 23)
    rec(
        "spray" + str(n),
        dict(radial(spray, 7 + n, 11 * n), offset=[0.13, 1.56 - 0.17 * n, 0.24 * n]),
    )
# Forks, exposed roots and fine grain running up the wood
for branch in list(doc["parts"]):
    if branch.get("parent") != "maple":
        continue
    core = branch["shape"]
    core["segments"] = 14
    r = core["radius"]
    for i in range(10 if branch["id"] == "trunk" else 4):
        path = []
        for j, (x, y, z) in enumerate(core["path"]):
            t = j / (len(core["path"]) - 1)
            a = i * 2.39 + t * 7.7 + sin(j) * 0.41
            k = r * (1 - t) * 1.03 + core["end_radius"] * t
            path.append([x + k * sin(a), y + k * 0.16 * cos(a), z + k * cos(a)])
        stem(
            branch["id"] + "_grain" + str(i),
            "Spiral grain",
            path,
            r * 0.24,
            r * 0.015,
            "sap" if i % 3 == 0 else "umber",
            "maple",
            5,
        )
rec(
    "crown",
    dict(
        radial({"kind": "gem", "radius": 0.31, "depth": 0.59, "sides": 5}, 9, 7),
        offset=[0.44, 0, 0],
    ),
)
rec("fan", radial(leaf_shape(0.84), 11, 9))
boughs = [
    (0, 3.2, 1.06, 1.02),
    (0.88, 3.53, 1.1, 0.81),
    (-1.85, 4.14, 0.49, 1.09),
    (-1.58, 5.04, -0.32, 1.12),
    (-0.74, 4.78, -0.59, 0.66),
    (-1.38, 6.03, 0.22, 1.29),
    (-0.56, 6.14, 0.08, 1.12),
    (0.33, 6.66, -0.28, 1.15),
    (1.54, 7.53, -0.25, 1.19),
    (2.38, 7.27, -0.31, 1.25),
    (3.36, 7.12, -0.22, 0.67),
    (1.52, 6.91, -0.7, 1.55),
    (0.41, 5.86, 0.125, 0.74),
    (-1.36, 3.78, 0.23, 0.69),
    (-0.86, 5.77, 1.17, 0.92),
    (2.06, 6.71, 0.82, 0.86),
    (-0.25, 4.39, 0.19, 0.57),
    (-2.39, 4.75, 0.65, 0.67),
    (1.13, 7.26, 1.21, 0.68),
    (0.62, 6.61, 0.92, 0.92),
]
for i, (x, y, z, s) in enumerate(boughs):
    group = part(
        "canopy" + str(i),
        "Maple bough",
        "maple",
        [x, y, z],
        rot=[-83 + i % 5 * 4, i % 4 * 7 - 14, i * 77],
        scale=[s, s * 0.94, s * 0.73],
    )
    for j in range(8):
        a = j * 2.39 + i
        r = 0.42 if j < 6 else 0.15
        h = uniform(-0.043, 0.051) + j * 0.086 - 0.13
        tint = (
            choice(["carmine", "ruby"])
            if j < 3
            else choice(["scarlet", "redleaf", "scarlet", "ruby", "orange"])
        )
        f = uniform(0.17, 0.255)
        part(
            f"leaves{i}_{j}",
            "Autumn spray",
            group,
            [cos(a) * r, sin(a) * r, h],
            ref("spray" + str(j % 3)),
            tint,
            [uniform(-34, 29), uniform(-30, 33), uniform(0, 359)],
            [f, f, f],
        )
    part(
        "crown" + str(i),
        "Fan of supporting twigs",
        group,
        [0, 0, -0.12],
        radial(
            dict(
                sweep([[0, 0, 0], [0.12, 0.34, 0.09], [0, 0.66, 0.28]], 0.027, 0.007, 2),
                segments=5,
            ),
            7,
        ),
        "bark",
    )
for i in range(21):
    x, y, z = choice(boughs)[:3]
    f = uniform(0.067, 0.153)
    part(
        "fall" + str(i),
        "Windfall",
        "maple",
        [x + uniform(-0.68, 0.64), y - uniform(0.78, 2.1), z + 0.53],
        ref("leaf"),
        choice(["redleaf", "scarlet", "orange"]),
        [uniform(-30, 36), uniform(-56, 43), uniform(0, 359)],
        [f] * 3,
        free_role="falling leaf",
    )

# Drooping roots and leaves catching on the frame
for i, path in enumerate(
    [
        [
            [-1.6, 5.22, 0.91],
            [-1.19, 4.81, 1.05],
            [-1.05, 4.28, 0.98],
            [-1.3, 3.65, 0.63],
            [-1.54, 3.33, 0.55],
            [-1.88, 2.75, 0.39],
            [-2.06, 2.71, -0.017],
        ],
        [
            [-2.64, 5.36, 0.62],
            [-2.12, 3.95, 0.49],
            [-1.75, 3.68, 0.67],
            [-1.13, 4.25, 0.84],
        ],
        [
            [0.86, 5.31, -0.23],
            [1.63, 5.068, 0.66],
            [1.76, 4.79, 1.07],
            [1.94, 4.31, 1.006],
            [1.72, 3.77, 0.61],
            [1.56, 3.21, 0.1],
            [1.82, 2.92, -0.12],
            [2.06, 2.43, 0.21],
            [1.82, 1.96, 0.5],
        ],
        [
            [1.72, 3.77, 0.61],
            [1.97, 3.24, 0.59],
            [2.19, 2.63, 0.46],
            [2.43, 2.29, 0.35],
        ],
        [
            [-0.33, 4.89, 0.94],
            [-0.48, 4.55, 0.96],
            [-0.35, 4.11, 0.95],
            [-0.51, 3.89, 0.9],
        ],
    ]
):
    stem("vine" + str(i), "Ivy creeper", path, 0.057, 0.016, "moss", "court", 4)
    for j, (x, y, z) in enumerate(path[1:]):
        part(
            "ivy" + str(i) + "_" + str(j),
            "Ivy leaf",
            "court",
            [x, y, z],
            ext(
                [
                    [0, 0],
                    [0.13, 0.061],
                    [0.12, 0.18],
                    [0.2, 0.3],
                    [0.03, 0.22],
                    [-0.043, 0.13],
                ],
                0.02,
            ),
            "lichen" if j % 2 else "grass",
            [0, 0, 150 if j % 2 else 173],
        )
# patches of moss
for i, (x, y, z, w) in enumerate(
    [
        (-2.81, 0.67, 0.67, 0.58),
        (-2.62, 0.65, -0.65, 0.74),
        (-1.87, 0.69, 0.37, 0.45),
        (2.78, 0.69, 0.044, 0.48),
        (2.4, 0.69, 0.78, 0.26),
        (-2.66, 0.25, 1.27, 0.41),
        (-3.64, 0.26, 0.12, 0.56),
        (2.08, 0.24, 2.12, 0.72),
        (3.61, 0.14, -0.94, 0.39),
        (-2.16, 0.22, 1.79, 0.65),
        (-1.26, 0.62, 0.96, 0.32),
    ]
):
    part(
        "clump" + str(i),
        "Moss clump",
        "court",
        [x, y, z],
        ref("crown"),
        "moss",
        [-90, 0, 12 * i],
        [w, w, 0.44 * w],
    )
    part(
        "frond" + str(i),
        "Ferns",
        "court",
        [x, y + 0.071, z],
        ref("fan"),
        "lichen",
        [-60, 0, 12 * i],
        [w * 0.73, w, 0.55],
    )
# Tufts of lotus pads and lilies
for i, (x, z) in enumerate(
    [
        (-1.85, 2.94),
        (-1.3, 3.17),
        (1.25, 2.84),
        (2.67, 1.62),
        (1.91, 3.28),
        (-3.01, 2.04),
    ]
):
    p = part("pond" + str(i), "Drowned court", "court", [x, "$tide", z])
    urn(
        "pad" + str(i),
        "Lotus pad",
        [[0, 0], [0.36, 0], [0.33, 0.052], [0, 0.044]],
        (0, 0, 0),
        "moss",
        p,
        9,
    )
    part(
        "lily" + str(i),
        "Water lily",
        p,
        [0, 0.08, 0],
        radial(ext([[0, 0], [0.052, 0.088], [0, 0.22], [-0.052, 0.088]], 0.05), 7),
        "honey" if i % 2 else "amber",
        [-90, 0, 0],
    )
    urn(
        "bud" + str(i),
        "Lotus heart",
        [[0, 0], [0.067, 0], [0.059, 0.063], [0, 0.094]],
        (0, 0.12, 0),
        "honey",
        p,
        7,
    )

# Gilded rivets on the lip of the eaves; intermittent gaps after the flood
for i in [-6, -5, -4, -1, 0, 1, 3, 4, 5, 6]:
    x = i * 0.393
    y = 3.88 + 0.031 * x * x
    part(
        "roof_circle" + str(i),
        "Roof medallion",
        "house",
        [x, y, 1.598],
        {"kind": "gem", "radius": 0.053, "depth": 0.057, "sides": 8},
        "gold",
    )
# Piled rocks under the marble dial
for i in range(3):
    slab(
        "stepStone" + str(i),
        "Collapsed altar stones",
        0.79 + i * 0.21,
        0.64 + 0.13 * i,
        -1.23,
        0.37,
        0.31,
        0.16,
        ["slate", "basalt", "sand"][i],
        19 + i * 17,
    )
# forest understory
for i, (x, y, z, sx) in enumerate(
    [
        (-2.51, 0.91, 0.72, 0.48),
        (-1.19, 0.58, 1.34, 0.32),
        (0.68, 0.33, 1.86, 0.26),
        (2.87, 0.49, 1.06, 0.38),
        (-3.59, 0.48, -0.17, 0.71),
        (1.85, 0.83, -0.25, 0.33),
    ]
):
    part(
        "woodruff" + str(i),
        "Temple woodruff",
        "court",
        [x, y, z],
        ref("fan"),
        "grass" if i % 2 else "lichen",
        [-56, 0, 16 * i],
        [sx, sx, 0.54],
    )
# Fine aerial roots
stem(
    "thread",
    "Wild vine",
    [[0.21, 4.87, 0.94], [0.77, 4.31, 1.08], [1.16, 4.3, 0.77], [1.87, 4.76, 0.99]],
    0.026,
    0.018,
    "lichen",
    "court",
)
stem(
    "thread2",
    "Wild vine",
    [[-1.85, 4.26, 0.9], [-2.22, 3.83, 0.9], [-2.46, 4.11, 0.9], [-2.5, 4.65, 0.91]],
    0.026,
    0.018,
    "lichen",
    "court",
)
# Ceremonial flame rising from broken altar, with fallen pieces
part(
    "offering",
    "Broken offering plate",
    "court",
    [-0.7, 0.67, 0.29],
    lathe(
        [
            [0, 0],
            [0.15, 0],
            [0.27, 0.1],
            [0.29, 0.17],
            [0.24, 0.15],
            [0.17, 0.1],
            [0, 0.06],
        ],
        12,
    ),
    "gold",
    [-90, 0, 0],
)
part(
    "lamp",
    "Amber offering",
    "court",
    [-0.7, 0.81, 0.29],
    {"kind": "gem", "radius": 0.091, "depth": 0.19, "sides": 8},
    "amber",
    [-90, 0, 0],
)

stem(
    "clock_peg",
    "Sundial hanger",
    [[0, 1.22, 0], [0, 1.68, 0]],
    0.12,
    None,
    "brass",
    "sun",
)
for sign, title in [(-1, "left"), (1, "right")]:
    stem(
        "brace_" + title,
        "Clock brace",
        [
            [1.151 * sign, 0.016, 0],
            [1.023 * sign, 0.49, 0.01],
            [0.853 * sign, 0.927, 0],
        ],
        0.084,
        0.042,
        "brass",
        "sun",
    )


# The island's gold cloisonné rim is interrupted at three spillways.
def stone(r=1, d=1, n=7):
    return {"kind": "gem", "radius": r, "depth": d, "sides": n}


def coil(n, r, h, wire, lift=0):
    return {
        "kind": "rosette",
        "petals": n,
        "radius": r,
        "amplitude": h,
        "wire_radius": wire,
        "lift": lift,
    }


def circle(id, name, group, y, r, w, mat="gold", n=48):
    urn(
        id,
        name,
        [
            [r - w, 0],
            [r, -w],
            [r + w * 0.7, -w * 0.44],
            [r + w, 0],
            [r + w * 0.62, w * 0.67],
            [r, w],
        ],
        (0, y, 0),
        mat,
        group,
        n,
    )


rim = part("rim", "Cloisonné belt", "court")
urn(
    "drip",
    "Enamel waterline",
    [[3.74, -0.61], [4.12, -0.59], [4.27, -0.23], [4.22, 0.025], [4, 0.01]],
    (0, 0, 0),
    "dusk",
    rim,
    64,
)
for j, (y, r, w, m) in enumerate(
    [
        (-0.63, 4.104, 0.069, "brass"),
        (-0.55, 4.15, 0.036, "gold"),
        (-0.12, 4.257, 0.069, "brass"),
        (-0.05, 4.25, 0.04, "gold"),
        (0.03, 4.17, 0.026, "glint"),
    ]
):
    circle("rim_bead" + str(j), "Rolled moulding", rim, y, r, w, m, 80)
part(
    "arabesque",
    "Wave frieze",
    rim,
    None,
    radial(
        dict(
            sweep(
                [
                    [-0.18, 4.29, -0.32],
                    [-0.26, 4.29, -0.26],
                    [-0.33, 4.29, -0.36],
                    [-0.25, 4.29, -0.43],
                    [-0.11, 4.29, -0.39],
                    [0, 4.29, -0.3],
                    [0.17, 4.29, -0.22],
                    [0.31, 4.29, -0.26],
                    [0.34, 4.29, -0.37],
                    [0.23, 4.29, -0.4],
                    [0.18, 4.29, -0.33],
                ],
                0.027,
                0.013,
                3,
            ),
            segments=5,
        ),
        26,
    ),
    "gold",
    [-90, 0, 0],
)
part(
    "studs",
    "Belt rivets",
    rim,
    None,
    dict(radial(stone(0.049, 0.073, 6), 84), offset=[4.24, 0, 0.056]),
    "gold",
    [-90, 0, 0],
)
for i in range(8):
    a = 15 + 45 * i
    p = part("seal" + str(i), "Guardian seal", rim, rot=[0, a, 0])
    for j, (s, d, m) in enumerate(
        [
            (0.53, 4.27, "brass"),
            (0.461, 4.315, "gold"),
            (0.377, 4.342, "dusk"),
            (0.291, 4.4, "opal"),
        ]
    ):
        part(
            p + "_seal" + str(j),
            "Layered diamond",
            p,
            [0, -0.339, d],
            stone(0.74 * s, 0.32 * s, 4),
            m,
            [0, 0, 0],
            [1, 1.31, 1],
        )
    for k in (-1, 1):
        stem(
            p + "_scroll" + str(k),
            "Repoussé scroll",
            [
                [k * x, y, z]
                for x, y, z in [
                    (0.09, -0.64, 4.28),
                    (0.42, -0.33, 4.33),
                    (0.71, -0.19, 4.28),
                    (0.82, -0.26, 4.24),
                    (0.76, -0.38, 4.24),
                    (0.65, -0.33, 4.25),
                ]
            ],
            0.045,
            0.013,
            "gold",
            p,
        )
# Scattered basalt from the fractured underside, dark wet veins nearest the edge.
for j, (n, d, y, sz) in enumerate(
    [(29, 3.02, -0.64, 0.85), (15, 2, -1, 0.87), (7, 0.85, -1.23, 0.84)]
):
    for i in range(n):
        a = tau * i / n + j
        part(
            f"scree{j}_{i}",
            "Basalt crag",
            "court",
            [d * sin(a), y + uniform(-0.18, 0.18), d * cos(a)],
            stone(1, 1.62, choice([5, 6, 7])),
            choice(["slate", "basalt", "basalt", "charcoal"]),
            [-90 + uniform(-25, 25), uniform(-20, 20), degrees(a)],
            [sz * uniform(0.68, 1.04), sz, sz * uniform(0.72, 1.55)],
        )
# Falling water. One tapered sheet with separate twisting glints along its lip.
for i, (angle, w, drop) in enumerate(
    [(-31, 1.01, 1.46), (51, 0.67, 0.95), (-76, 0.52, 0.83), (132, 0.94, 1.2)]
):
    p = part(
        "falls" + str(i),
        "Overflow cascade",
        "court",
        [0, "$tide", 0],
        rot=[0, angle, 0],
    )
    streams = 15 if i == 0 else 11
    for j in range(streams):
        u = (j / (streams - 1) - 0.5) * w
        z = sqrt(4.21**2 - u * u) + uniform(-0.012, 0.025)
        h = drop * uniform(0.64, 1.07)
        x = u + uniform(-0.045, 0.045)
        r = w * 1.23 / streams
        path = [
            [u, 0.005, z - 0.43],
            [u, 0.011, z - 0.15],
            [u, 0.002, z + 0.03],
            [u, -0.091, z + 0.141],
            [u, -0.29, z + 0.182],
            [x, -h * 0.64, z + 0.206],
            [x, -h, z + 0.215],
        ]
        stem(
            p + "_rill" + str(j),
            "Sheet of water",
            path,
            r,
            0.009,
            choice(["pool", "foam", "pool", "pool"]),
            p,
        )
        if j % 2 == 0:
            stem(
                p + "_foam" + str(j),
                "White water",
                [[a, b + r * 0.42, c + r * 0.59] for a, b, c in path[1:]],
                0.018,
                0.004,
                "white",
                p,
            )
            part(
                p + "_drop" + str(j),
                "Droplet",
                p,
                [x, -h - 0.083, z + 0.213],
                stone(0.021, 0.071, 6),
                "foam",
                [-90, 0, 0],
                free_role="water drop",
            )
# Lotus rosettes sit above a concentric ripple at the dynamic waterline.
rec(
    "petals",
    radial(
        {
            "kind": "surface",
            "positions": [
                [0, 0, 0],
                [-0.064, 0.105, 0.061],
                [0, 0.124, 0.03],
                [0.064, 0.105, 0.061],
                [0, 0.235, 0.133],
            ],
            "indices": [[0, 2, 1], [0, 3, 2], [1, 2, 4], [2, 3, 4]],
        },
        9,
    ),
)
for i in range(6):
    p = "pond" + str(i)
    for j, (f, tint) in enumerate([(1.15, "rose"), (0.74, "petal")]):
        part(
            f"bloom{i}_{j}",
            "Lotus petals",
            p,
            [0, 0.064 + 0.018 * j, 0],
            ref("petals"),
            tint,
            [-90, 0, j * 20],
            [f, f, 1.04],
        )
    part(
        "foam" + str(i),
        "Sunlit ripple",
        p,
        [0, 0.004, 0],
        dict(
            sweep(
                [[0.465 * cos(u * 0.14), 0.455 * sin(u * 0.14), 0] for u in range(23)],
                0.008,
                None,
                1,
            ),
            segments=4,
        ),
        "foam",
        [-90, 0, i * 61],
    )

# Join each outer tuft to the nearest branch, excluding the tips already on the wood.
for i, root in [
    (1, [0.3, 3.02, 1]),
    (4, [-0.36, 3.8, -0.22]),
    (5, [-1.11, 5.97, 0.2]),
    (10, [2.6, 7.22, -0.31]),
    (11, [1.13, 6.64, -0.77]),
    (13, [-1.18, 3.63, 0.43]),
    (14, [-0.56, 6.14, 0.08]),
    (15, [1.13, 6.64, -0.77]),
    (16, [-0.37, 3.8, -0.25]),
    (17, [-1.67, 5.05, -0.3]),
    (18, [1.13, 6.64, -0.77]),
    (19, [0.52, 5.63, -0.046]),
]:
    tip = boughs[i][:3]
    x, y, z = [(u + v) / 2 for u, v in zip(tip, root)]
    stem(
        "spur" + str(i),
        "Terminal branch",
        [root, [x - 0.09, y - 0.14, z + 0.053], tip],
        0.063,
        0.017,
    )


# Interlocking roll tile ends and gently flared hips
def rise(u):
    for (x, y), (a, b) in zip(roofline(0), roofline(0)[1:]):
        if x <= u <= a:
            return y + (b - y) * (u - x) / (a - x)
    return 0.44


for i in range(-13, 14):
    u = i * 0.223
    p = [[u * (1 - j * 0.069), 4.101 + j * 0.127 + rise(u), 1.547 - j * 0.279] for j in range(5)]
    p.append([u * 0.7, 4.724 + rise(u), 0])
    stem(
        "tileroll" + str(i),
        "Capped ceramic ridge",
        p + [[x, y, -z] for x, y, z in p[:-1][::-1]],
        0.087,
        0.087,
        "patina",
        "house",
        5,
    )
    x, y, z = p[0]
    urn(
        "tilelip" + str(i),
        "End of half-round tile",
        [
            [0, 0],
            [0.1, 0],
            [0.093, 0.07],
            [0.081, 0.081],
            [0.06, 0.08],
            [0.058, 0.045],
            [0, 0.042],
        ],
        (x, y, z),
        "jade",
        "house",
        10,
        (0, 0, 0),
    )
for j, (h, z, r, c) in enumerate(
    [
        (3.813, 1.464, 0.045, "brass"),
        (3.887, 1.62, 0.029, "gold"),
        (4.704, 0.155, 0.044, "brass"),
    ]
):
    stem(
        "lip" + str(j),
        "Rolled gold fascia",
        [[x * (0.758 if j == 2 else 1), y, z] for x, y in roofline(h)],
        r,
        None,
        c,
        "house",
        6,
    )
for s in [-1, 1]:
    p = "hip" + str(s)
    for k in [-1, 1]:
        stem(
            p + str(k),
            "Swept corner hip",
            [
                [s * 2.18, 5.14, 0],
                [s * 2.38, 4.993, 0.403 * k],
                [s * 2.64, 4.79, 0.991 * k],
                [s * 2.945, 4.606, 1.52 * k],
                [s * 3.13, 4.73, 1.691 * k],
                [s * 3.29, 4.94, 1.8 * k],
            ],
            0.103,
            0.029,
            "gold",
            "house",
            5,
        )
    for j in range(3):
        stem(
            p + "_curl" + str(j),
            "Acanthus bracket",
            [
                [s * (x + 0.48 * j), y + 0.042 * j, 1.433]
                for x, y in [
                    (0.13, 3.65),
                    (0.355, 3.79),
                    (0.62, 3.76),
                    (0.721, 3.64),
                    (0.626, 3.573),
                    (0.551, 3.643),
                    (0.609, 3.688),
                ]
            ],
            0.035,
            0.009,
            "gold",
            "house",
            5,
        )
    stem(
        p + "_fin",
        "Gable scroll",
        [
            [s * x, y, 1.54]
            for x, y in [
                (0, 4.49),
                (0.13, 4.282),
                (0.523, 4.15),
                (0.786, 4.048),
                (0.84, 3.97),
            ]
        ],
        0.055,
        0.019,
        "gold",
        "house",
        5,
    )
    stem(
        p + "_leaf",
        "Gable leaf",
        [
            [s * x, y, 1.563]
            for x, y in [
                (0, 4.07),
                (0.172, 4.232),
                (0.192, 4.47),
                (0.074, 4.58),
                (0.099, 4.724),
            ]
        ],
        0.033,
        0.013,
        "glint",
        "house",
        5,
    )
    stem(
        p + "_line",
        "Vermilion festival rope",
        [
            [s * x, y, 1.293]
            for x, y in [(0.065, 3.84), (0.572, 3.637), (1.239, 3.572), (1.831, 3.814)]
        ],
        0.032,
        None,
        "scarlet",
        "house",
        7,
    )
for j, (y, h, mat) in enumerate(
    [
        (4.14, 0.186, "gold"),
        (4.137, 0.134, "opal"),
        (3.68, 0.145, "gold"),
        (3.68, 0.115, "opal"),
    ]
):
    part(
        "apex" + str(j),
        "Paired flame jewel",
        "house",
        [0, y, 1.633 + j * 0.031],
        stone(h, h * 0.61, 6),
        mat,
        None,
        [1, 1.5, 1],
    )


# Lanterns under the corners, guarded by rings of pierced brass and a silk fringe.
def tassel(p, y):
    urn(
        p + "_knot",
        "Red silk knot",
        [[0, 0], [0.042, 0], [0.069, -0.064], [0.036, -0.151], [0, -0.153]],
        (0, y, 0),
        "scarlet",
        p,
        9,
    )
    part(
        p + "_fringe",
        "Red silk fringe",
        p,
        [0, y - 0.136, 0],
        radial(
            dict(
                sweep(
                    [[0.023, 0, 0], [0.032, 0, 0.138], [0.068, 0.011, 0.32]],
                    0.019,
                    0.011,
                    4,
                ),
                segments=5,
            ),
            12,
        ),
        "scarlet",
        [90, 0, 0],
    )
    circle(p + "_wire", "Binding", p, y - 0.142, 0.045, 0.013)


for x in [-2.7, 2.7]:
    p = part("eaves_light" + str(int(x)), "Hanging lantern", "house", [x, 3.71, 1.26])
    stem(
        p + "_cord",
        "Silken cord",
        [[0, 0.384, 0], [0, -0.123, 0]],
        0.023,
        None,
        "scarlet",
        p,
    )
    urn(
        p + "_frame",
        "Lantern roof",
        [
            [0, -0.18],
            [0.243, -0.18],
            [0.249, -0.117],
            [0.118, -0.048],
            [0.068, 0.004],
            [0, 0.004],
        ],
        (0, 0, 0),
        "gold",
        p,
        8,
    )
    urn(
        p + "_lamp",
        "Oil paper",
        [[0, -0.655], [0.181, -0.629], [0.184, -0.168], [0, -0.167]],
        (0, 0, 0),
        "amber",
        p,
        8,
    )
    part(
        p + "_cage",
        "Pierced cage",
        p,
        [0, -0.655, 0],
        radial(
            ext([[-0.017, 0.169], [0.017, 0.169], [0.016, 0.203], [-0.016, 0.203]], 0.52),
            8,
        ),
        "brass",
        [-90, 0, 0],
    )
    for j in range(2):
        part(
            p + "_cord" + str(j),
            "Lattice",
            p,
            [0, -0.64, 0],
            radial(
                dict(
                    sweep(
                        [
                            [0.136 * (-1) ** j, 0.148, 0],
                            [0.002, 0.181, 0.224],
                            [0.136 * (-1) ** j, 0.148, 0.465],
                        ],
                        0.011,
                        None,
                        1,
                    ),
                    segments=5,
                ),
                8,
            ),
            "gold",
            [-90, 0, 0],
        )
    circle(p + "_base", "Cast base", p, -0.64, 0.177, 0.043, "gold", 8)
    tassel(p, -0.636)
# Gold sunburst inset in the floor below the pendulum
for j, r in enumerate([0.76, 0.81, 0.883]):
    circle("votive" + str(j), "Votive sun ring", "house", 0.013, r, 0.017, "gold")
part(
    "mandala",
    "Sun rays",
    "house",
    None,
    radial(ext([[0, 0.13], [0.067, 0.36], [0, 0.781], [-0.067, 0.36]], 0.018), 24),
    "brass",
    [-90, 0, 0],
)
part(
    "blossom",
    "Inlaid rosette",
    "house",
    [0, 0.023, 0],
    coil(12, 0.496, 0.147, 0.019),
    "gold",
    [-90, 0, 0],
)
part(
    "suncore",
    "Solar enamel",
    "house",
    [0, 0.041, 0],
    stone(0.214, 0.046, 16),
    "amber",
    [-90, 0, 0],
)
# Bell ornament echoes the crest, then repeats in miniature on the columns.
tassel("pendulum", -2.091)
for j, (y, r, n) in enumerate([(-1.781, 0.528, 18), (-1.494, 0.461, 14)]):
    part(
        "dots" + str(j),
        "Cast studs",
        "pendulum",
        [0, y, 0],
        dict(radial(stone(0.042, 0.077), n), offset=[r, 0, 0]),
        "gold",
        [-90, 0, 0],
    )
part(
    "cloud",
    "Cloud frieze",
    "pendulum",
    [0, -1.68, 0],
    radial(
        dict(
            sweep(
                [
                    [-0.14, 0.48, -0.063],
                    [-0.071, 0.487, -0.062],
                    [0, 0.492, 0.065],
                    [0.107, 0.488, 0.046],
                    [0.087, 0.5, -0.011],
                    [0.045, 0.512, -0.008],
                ],
                0.019,
                0.009,
                3,
            ),
            segments=6,
        ),
        11,
    ),
    "gold",
    [-90, 0, 0],
)
for sign, card in [(1, "eastern"), (-1, "western")]:
    circle(card + "_eave", "Reflector", card, 1.655, 0.536, 0.034, "gold", 8)
    circle(card + "_brace", "Brazier", card, 1.21, 0.416, 0.032, "gold", 8)
    circle(card + "_foot", "Ring binding", card, 0.313, 0.324, 0.033, "brass", 8)
    part(
        card + "_shaft",
        "Gilded ribs",
        card,
        [0, 1.67, 0],
        radial(
            dict(
                sweep([[0.534, 0, 0], [0.231, 0, 0.186], [0.11, 0, 0.379]], 0.02, 0.011, 5),
                segments=6,
            ),
            8,
        ),
        "gold",
        [-90, 0, 0],
    )
    for prefix in (["west", "northwest"] if sign < 0 else ["east", "northeast"]):
        for j, (y, r) in enumerate([(0.53, 0.357), (0.805, 0.259), (2.998, 0.236), (3.247, 0.271)]):
            circle(prefix + "_gilt" + str(j), "Gilt ring", prefix, y, r, 0.026, "gold", 16)
        part(
            prefix + "_rib",
            "Pierced collar",
            prefix,
            [0, 0.586, 0],
            radial(
                ext([[0, 0.256], [0.027, 0.262], [0, 0.289], [-0.027, 0.262]], 0.218),
                16,
            ),
            "brass",
            [-90, 0, 0],
        )
        part(
            prefix + "_boss",
            "Sunflower boss",
            prefix,
            [0, 3.113, 0.288],
            coil(8, 0.121, 0.046, 0.023),
            "gold",
        )
        part(
            prefix + "_bossheart",
            "Enamel boss",
            prefix,
            [0, 3.113, 0.286],
            stone(0.082, 0.064, 8),
            "opal",
        )

for key, mat in doc["materials"].items():
    if key in ["brass", "gold", "glint", "patina", "jade", "dusk"]:
        mat.update(
            grain=0.27,
            metallic=0.78 if key in ["gold", "brass", "glint"] else 0.47,
            roughness=0.248 if key in ["gold", "glint"] else 0.41,
            smooth=True,
        )
    if key in ["basalt", "limestone", "slate", "sand", "charcoal"]:
        mat.update(grain=0.86, roughness=0.76)
    if key in ["cedar", "bark", "red", "sap", "umber"]:
        mat.update(smooth=True, grain=0.68, roughness=0.73 if key != "cedar" else 0.43)
    if key in ["opal", "pool", "foam", "white"]:
        mat.update(
            transmission=0.67 if key == "opal" else 0.31,
            metallic=0.086,
            roughness=0.141,
            smooth=key != "opal",
            emission=0.24 if key != "pool" else 0.063,
        )
    # Keep open leaves, lotus petals and bent eaves visible from both sides in a GLB.
    if key in [
        "ruby",
        "scarlet",
        "redleaf",
        "carmine",
        "orange",
        "lichen",
        "moss",
        "rose",
        "petal",
        "patina",
        "jade",
        "grass",
    ]:
        mat.update(double_sided=True)
    if key == "amber":
        mat.update(metallic=0, roughness=0.24, emission=1)
    if key in ["scarlet", "orange", "redleaf", "rose"]:
        mat.update(emission=0.097, grain=0.38)
# The outer roof corners are carried on timber outriggers.
for x in [-1, 1]:
    p = "carriage" + str(x)
    for z in [-1, 1]:
        path = [
            [1.79 * x, 3.04, 0.84 * z],
            [1.81 * x, 3.317, 0.857 * z],
            [2.43 * x, 3.649, 1.103 * z],
            [2.776 * x, 4.031, 1.318 * z],
        ]
        profile = [
            [-0.127, -0.122],
            [0.127, -0.122],
            [0.146, -0.096],
            [0.146, 0.121],
            [-0.146, 0.121],
            [-0.146, -0.096],
        ]
        part(
            p + "_" + str(z),
            "Bent cedar outrigger",
            "house",
            None,
            {
                "kind": "profile_sweep",
                "path": path,
                "profile": profile,
                "up": [0, 0, 1],
                "subdivisions": 5,
            },
            "cedar",
        )
        stem(
            p + "_gilt" + str(z),
            "Gilt bracket",
            [[xx, y - 0.056, zz + 0.119 * z] for xx, y, zz in path],
            0.029,
            None,
            "gold",
            "house",
            5,
        )
        # Side slopes of the hipped roof, with the gilded spine riding over the tiles.
        for j in range(2):
            path = (
                [
                    [2.153 * x, 5.069, 0.023 * z],
                    [2.36 * x, 4.919, 0.437 * z],
                    [2.63 * x, 4.76, 0.964 * z],
                    [2.967 * x, 4.531, 1.521 * z],
                ]
                if j == 0
                else [
                    [2.153 * x, 5.07, 0],
                    [2.483 * x, 4.84, 0],
                    [2.828 * x, 4.668, 0],
                    [3.139 * x, 4.508, 0],
                ]
            )
            if j == 1 and z < 0:
                continue
            stem(
                p + f"_corner{j}_{z}",
                "Gable ridge",
                path,
                0.115,
                None,
                "jade",
                "house",
                6,
            )
        for j in range(2):
            row = []
            for t in (0, 0.333, 0.667, 1):
                for v in (0, 0.333, 0.667, 1):
                    xx = (2.18 + t * 0.91 - 0.07 * sin(pi * t)) * x
                    zz = (0.027 + 1.543 * t) * v * z
                    yy = 5.069 - 0.727 * t + 0.106 * sin(t * pi) + 0.067 * t * t + 0.052 * v * v
                    row.append([xx + j * 0.001, yy - j * 0.107, zz])
            part(
                p + f"_panel{j}_{z}",
                "Hip tiles",
                "house",
                None,
                {"kind": "bezier_patch", "control_points": row, "u_segments": 8, "v_segments": 9},
                "jade" if j else "patina",
            )
# Under-canopy line of flight and the drooping prayer cord.
stem(
    "graft",
    "Back fork",
    [
        [-0.37, 3.8, -0.25],
        [-0.955, 4.87, -0.41],
        [-1.28, 5.34, -0.03],
        [-1.38, 6.03, 0.22],
    ],
    0.131,
    0.031,
)
stem(
    "terminal",
    "Overhang",
    [
        [1.13, 6.64, -0.77],
        [1.41, 7.194, -0.41],
        [2.37, 7.237, -0.226],
        [3.44, 7.089, -0.18],
    ],
    0.127,
    0.034,
)
stem(
    "ribbon",
    "Prayer cord",
    [[-1.53, 4.14, 0.344], [-1.64, 3.578, 0.52], [-1.662, 3.175, 0.51]],
    0.017,
    None,
    "redleaf",
)
part(
    "votive_jewel",
    "Prayer bead",
    "maple",
    [-1.66, 3.038, 0.51],
    stone(0.135, 0.148, 7),
    "opal",
    None,
    [1, 1.23, 1],
)
part("tree_knot", "Silk binding", "maple", [-1.66, 2.918, 0.51])
tassel("tree_knot", 0)
# Split treads, with weathered edges catching sunlight.
for j, (y, z) in enumerate([(0.08, 2.48), (0.23, 2), (0.37, 1.54), (0.51, 1.08)]):
    w = 1.45 - j * 0.07
    stem(
        "tread" + str(j),
        "Bronze threshold",
        [
            [-w + 0.23, y + 0.124, z + 0.29],
            [0, y + 0.124, z + 0.305],
            [w - 0.18, y + 0.124, z + 0.273],
        ],
        0.012,
        None,
        "brass",
        "court",
    )
    for s in [-1, 1]:
        slab(
            f"stair{j}_{s}",
            "Chipped stair cheek",
            s * (w + 0.136),
            y - 0.13,
            z,
            0.182,
            0.284,
            0.371,
            "slate",
            s * 3,
        )
        slab(
            f"coping{j}_{s}",
            "Coping stone",
            s * (w + 0.136),
            y + 0.197,
            z,
            0.211,
            0.317,
            0.086,
            "sand",
            s * 3,
        )
# Wild mats of grass and broken ledge around the submerged courtyard.
rec(
    "tuft",
    dict(radial(radial(leaf_shape(0.74), 7, 8), 7, 26), offset=[0.08, 1.31, 0.04]),
)
for j, (x, y, z, sz) in enumerate(
    [
        (-2.87, 0.389, 1.44, 0.48),
        (-3.33, 0.252, 1.24, 0.39),
        (-3.46, 0.259, -0.77, 0.6),
        (3.36, 0.205, 0.44, 0.61),
        (3.1, 0.19, 1.74, 0.47),
        (2.43, 0.199, 1.94, 0.37),
        (1.69, 0.351, 1.493, 0.286),
        (-1.73, 0.377, 1.619, 0.327),
        (2.592, 0.698, 0.923, 0.279),
        (-3.036, 0.761, -0.5, 0.394),
    ]
):
    part(
        "bank" + str(j),
        "Broken edge",
        "court",
        [x, y - 0.24, z],
        stone(1, 1.45, 7),
        choice(["slate", "basalt", "sand"]),
        [-90 + uniform(-25, 25), uniform(-20, 20), j * 27],
        [sz] * 3,
    )
    for k in range(2):
        part(
            f"grass{j}_{k}",
            "Spray of sedge",
            "court",
            [x + 0.1 * k, y + 0.07 * k, z],
            ref("tuft"),
            "moss" if k == 0 else "lichen",
            [-82 + uniform(-18, 17), uniform(-13, 15), uniform(-96, 92)],
            [sz * (0.42 - 0.087 * k), sz * 0.367, sz * 0.44],
        )
for j in range(13):
    x = choice([-1, 1]) * uniform(0.326, 1.27)
    n = j % 4
    f = uniform(0.067, 0.162)
    part(
        "drift" + str(j),
        "Fallen leaf",
        "court",
        [x, 0.261 + n * 0.149, 2.48 - n * 0.469 + uniform(-0.131, 0.131)],
        ref("leaf"),
        choice(["ruby", "orange", "scarlet"]),
        [-85, 0, uniform(-179, 179)],
        [f, f, f * 0.421],
    )

# The back pond repeats the lily rhythm at a smaller scale.
for j, (x, z) in enumerate([(1.9, -2.81), (-1.3, -2.964), (-0.78, -3.324)]):
    p = part("bay" + str(j), "Back pond", "court", [x, "$tide", z])
    urn(
        "round" + str(j),
        "Lily pad",
        [[0, 0], [0.314, 0], [0.287, 0.043], [0, 0.041]],
        (0, 0, 0),
        "moss",
        p,
        10,
    )
    part(
        "bloom" + str(j),
        "Blossom",
        p,
        [0, 0.037, 0],
        ref("petals"),
        "rose",
        [-90, 0, j * 32],
    )
    part(
        "pollen" + str(j),
        "Flower heart",
        p,
        [0, 0.134, 0],
        stone(0.056, 0.067, 7),
        "honey",
        [-90, 0, 0],
        free_role="pollen",
    )


def tidy(obj):
    if isinstance(obj, dict):
        return {k: tidy(v) for k, v in obj.items()}
    if isinstance(obj, (list, tuple)):
        return [tidy(v) for v in obj]
    if isinstance(obj, float):
        return round(obj, 4)
    return obj


assert len(doc["parts"]) <= 1024
for key in list(doc["materials"]):
    if not any(part.get("material") == key for part in doc["parts"]):
        del doc["materials"][key]
for key in list(doc["recipes"]):
    if not any(part.get("shape", {}).get("recipe") == key for part in doc["parts"]):
        del doc["recipes"][key]
doc = tidy(doc)


def pretty(obj, indent=0):
    comp = json.dumps(obj, ensure_ascii=False, separators=(",", ":"))
    if not isinstance(obj, (dict, list)) or len(comp) < 122 or indent >= 3:
        return comp
    sep = ",\n" + "  " * (indent + 1)
    if isinstance(obj, dict):
        parts = [json.dumps(k) + ": " + pretty(v, indent + 1) for k, v in obj.items()]
    else:
        parts = [pretty(v, indent + 1) for v in obj]
    return comp[0] + "\n" + "  " * (indent + 1) + sep.join(parts) + "\n" + "  " * indent + comp[-1]


target = Path(__file__).resolve().parents[2] / "examples/sanctuary.json"
if __name__ == "__main__":
    target.write_text(pretty(doc) + "\n", encoding="utf-8")
