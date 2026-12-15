"""Render a compact overview of the four independent VRE overlap controls."""
import hashlib
import json
from pathlib import Path
import sys
from PIL import Image, ImageDraw, ImageFont

root = Path(sys.argv[1])
version = sys.argv[2] if len(sys.argv) > 2 else "0.7"
assets = ["bastet", "cube", "pavillon", "pendentif"]
axes = ["front", "right", "top"]
data = {name: json.loads((root / name / "report.json").read_text()) for name in assets}
totals = {key: sum(item[key] for item in data.values())
          for key in ["piece_count", "pair_count", "detected", "three_axes"]}
canvas = Image.new("RGB", (1480, 1640), "#0c121c")
draw = ImageDraw.Draw(canvas)
white, blue, teal = "#f3f5fa", "#afc0d4", "#75e0cc"

def label(x, y, string, size=20, fill=white, bold=False):
    font = ImageFont.truetype("DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf", size)
    draw.text((x, y), string, font=font, fill=fill, anchor="lt")

label(44, 38, f"VRE    /    {version}                                   CONTRÔLE DES ASSEMBLAGES", 18, teal, True)
label(42, 87, "Où les pièces se chevauchent-elles ?", 47, white, True)
label(44, 162, f"{totals['piece_count']} pièces     /     {totals['pair_count']} paires examinées     /     "
      f"{totals['detected']} intersections estimées, dont {totals['three_axes']} repérées sur les trois axes", 23, blue)
label(44, 238, "ASSEMBLAGE", 17, blue, True)
for k, name in enumerate(["FACE", "PROFIL DROIT", "DESSUS"]):
    label(434 + k*338, 238, name, 17, blue, True)
summary = {}
for i, (name, item) in enumerate(data.items()):
    y = 273 + 291*i
    draw.rounded_rectangle((36, y, 1444, y+278), radius=16, fill="#121821")
    label(57, y+27, name.title(), 33, white, True)
    label(58, y+82, f"{item['piece_count']} pièces   ·   {item['pair_count']} paires", 20, blue)
    label(58, y+118, f"{item['three_axes']} paires sur les trois axes", 20, teal, True)
    worst = item["pairs"][0]
    ratio = f"{100 * worst['fraction_smaller']:.2f} %".replace(".", ",")
    label(58, y+185, "Part commune la plus élevée", 18, blue)
    label(58, y+218, f"{worst['a']}  /  {worst['b']}   ·   {ratio}", 18, white, True)
    summary[name] = {key:item[key] for key in totals}
    summary[name]["largest_fraction"] = worst
    for k, axis in enumerate(axes):
        file = root / name / (axis + ".png")
        assert hashlib.sha256(file.read_bytes()).hexdigest() == item["axes"][axis]["png_sha256"]
        im = Image.open(file)
        im.thumbnail((309, 250), Image.Resampling.LANCZOS)
        canvas.paste(im, (425+k*338+(310-im.width)//2, y+(278-im.height)//2))
for x, color, caption in [(47, "#ffbb34", "Moins de 1 px"), (325, "#ff4f4e", "1 px ou plus")]:
    draw.ellipse((x, 1473, x+19, 1492), fill=color)
    label(x+35, 1472, caption, 21, white, True)
label(607, 1474, "Épaisseur commune maximale le long du rayon, même sous la surface.", 19, blue)
label(46, 1531, "Le pourcentage rapporte le volume commun estimé au volume de la plus petite pièce de la paire.", 21, blue)
label(46, 1573, "Les vues proviennent des maillages. Le contrôle par échantillonnage peut manquer des détails fins.", 21, blue)
canvas.save(root / "assemblages.png")
(root / "bilan.json").write_text(json.dumps({"totals": totals, "assets": summary}, indent=2)+"\n")
