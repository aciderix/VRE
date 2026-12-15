"""Compare four paired sculpt runs. Generate JSON and an offline review with Pillow."""
import hashlib
import json
from pathlib import Path
import sys
from statistics import median

from PIL import Image, ImageDraw, ImageFont

baseline, adjusted = map(Path, sys.argv[1:3])
assets = ["bastet", "cube", "pavillon", "pendentif"]
axes = ["front", "right", "top"]


def load(root, name):
    folder = root / "projets" / name
    raw = (folder / "volume.json").read_bytes()
    project = json.loads(raw)
    audit = json.loads((root / "controles" / name / "report.json").read_bytes())
    assert audit["parent_sha256"] == hashlib.sha256(raw).hexdigest()
    assert audit["asset"] == project["summary"]["asset"] == name
    return project, audit


def compare(name):
    old, new = [load(root, name) for root in (baseline, adjusted)]
    a, b = [v[0] for v in (old, new)]
    assert a["history"][0] == b["history"][0]
    assert a["inputs"] == b["inputs"] and a["reference"] == b["reference"]
    assert a["summary"]["parts"] == b["summary"]["parts"]
    study = dict(b["history"][1]["study"])
    limit = study.pop("seat_px")
    assert a["history"][1]["study"] == study
    for key in ["surface.ply", "layers.bin", "guides.png"]:
        assert a["sha256"][key] == b["sha256"][key]
    assert old[1]["sampling"] == new[1]["sampling"]
    for axis in axes:
        for key in ["center", "size", "eye", "right", "up"]:
            assert old[1]["axes"][axis][key] == new[1]["axes"][axis][key]
    ca, cb = [v["summary"]["art"]["contact"] for v in (a, b)]
    assert ca["samples"] == cb["samples"]
    contacts = {p["id"]: p for p in cb["parts"]}
    before = {p["id"]: p["final_check"] for p in ca["parts"]}
    assert contacts.keys() == before.keys()
    rows = []
    for key, contact in contacts.items():
        result = contact["seat"]
        assert result["max_px"] <= limit + 0.001
        assert before[key]["paired"] == contact["final_check"]["paired"]
        matches = [next((p for p in audit["pairs"] if {p["a"], p["b"]} == {key, "body"}), None)
                   for _, audit in (old, new)]
        volume = [p["mean_volume"] if p else 0 for p in matches]
        rows.append(dict(id=key, volume=volume, fraction=[p["fraction_smaller"] if p else 0 for p in matches],
                         axis_volumes={k: [p["axes"][k]["volume"] if p else 0 for p in matches] for k in axes},
                         reduction=1-volume[1]/volume[0] if volume[0] else None,
                         paired=before[key]["paired"], error_px=[before[key]["after_px"], contact["final_check"]["after_px"]],
                         control=result))
    sums = [sum(row["volume"][i] for row in rows) for i in range(2)]
    checks = [[view["iou_after"] for view in d["summary"]["checks"]] for d in (a, b)]
    return dict(asset=name, parent_sha256=[o["parent_sha256"] for _, o in (old, new)],
                applied=sum(r["control"]["applied"] for r in rows),
                sum_pairwise=sums, reduction=1-sums[1]/sums[0], silhouette_iou=checks,
                samples=ca["samples"], error_px=[ca["after_px"], cb["after_px"]],
                detected=[o["detected"] for _, o in (old, new)], inserts=rows)


data = [compare(asset) for asset in assets]
inserts = [r for d in data for r in d["inserts"]]
total = sum(d["samples"] for d in data)
validation = [r["control"] for r in inserts]
held = sum(r["before"]["paired"] for r in validation)
summary = dict(inserts=len(inserts), applied=sum(d["applied"] for d in data),
               reduced=sum(r["volume"][1] < r["volume"][0] for r in inserts),
               median_reduction=median(r["reduction"] for r in inserts if r["reduction"] is not None),
               moved_vertices=sum(r["vertices"] for r in validation),
               samples=total, error_px=[sum(d["samples"]*d["error_px"][i] for d in data)/total for i in range(2)],
               validation_samples=held,
               validation={key: [sum(r[t]["paired"]*r[t][key] for r in validation)/held for t in ("before", "after")]
                           for key in ("gap_px", "penetration_px", "absolute_px")})
print(json.dumps(summary, indent=2))
for d in data:
    print(d["asset"],d["reduction"],d["silhouette_iou"],[p["id"] for p in d["inserts"] if p["reduction"] <= 0])
(adjusted / "comparaison.json").write_text(json.dumps(dict(summary=summary, assets=data), indent=2)+"\n")

canvas = Image.new("RGB", (1480, 1300), "#101922")
draw = ImageDraw.Draw(canvas)
white, blue, teal, amber = "#f3f5fa", "#b2c5d6", "#70e5cd", "#ffc270"


def text(x, y, string, size=21, fill=white, bold=False):
    font = ImageFont.truetype("DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf", size)
    draw.text((x, y), string, font=font, fill=fill, anchor="lt")


def fmt(number, digits=1):
    return f"{number:.{digits}f}".replace(".", ",")


text(50, 42, "VRE   /   0.8                        AJUSTEMENT DES INSERTS", 18, teal, True)
text(48, 96, "Chevauchement entre les inserts et leur support", 44, white, True)
text(50, 177, "Volume commun estimé par trois projections orthogonales. Chaque objet est comparé à sa propre version 0.7.", 22, blue)
text(52, 248, "OBJET", 17, blue, True)
text(405, 248, "VOLUME RESTANT", 17, blue, True)
text(933, 248, "RÉDUCTION", 17, blue, True)
text(1170, 248, "ÉCART ABSOLU MOYEN", 17, blue, True)
for i, row in enumerate(data):
    y = 287 + 188*i
    draw.rounded_rectangle((38, y, 1440, y+170), radius=16, fill="#192633")
    img = Image.open(adjusted / "controles" / row["asset"] / "front.png")
    img.thumbnail((126, 146), Image.Resampling.LANCZOS)
    canvas.paste(img, (50+(126-img.width)//2, y+(170-img.height)//2))
    text(199, y+49, row["asset"].title(), 29, white, True)
    text(201, y+99, f"{row['applied']} inserts", 21, blue)
    for k, (version, ratio, color) in enumerate([("0.7", 1., "#9aafbf"), ("0.8", 1-row["reduction"], teal)]):
        h = y+48+k*52
        text(403, h, version, 20, color, True)
        draw.rounded_rectangle((467, h-2, 467+420*ratio, h+19), radius=6, fill=color)
    text(930, y+64, "−"+fmt(row["reduction"]*100)+" %", 34, teal, True)
    left, right = row["error_px"]
    text(1174, y+73, fmt(left,3)+" → "+fmt(right,3)+" px", 21, white, True)
text(49, 1072, f"{summary['reduced']} inserts sur {len(inserts)} présentent une baisse du volume commun estimé.", 29, white, True)
text(50, 1138, "Les vignettes signalent les intersections résiduelles de toutes les pièces. Les barres concernent uniquement les inserts.", 21, blue)
text(50, 1184, "L’écart absolu est mesuré sur une grille indépendante. Une correction peut aussi ouvrir un espace local.", 21, blue)
text(50, 1233, "Mesures relatives au cadre de chaque vidéo. Les dimensions physiques restent inconnues.", 21, amber)
canvas.save(adjusted / "comparaison.png")
