"""Bundle local, trusted filigree.v1 layers into a standalone WebGL 2 review."""
import base64
import hashlib
import io
import json
from pathlib import Path
import sys

from PIL import Image

parent, root, output, *checks = map(Path, sys.argv[1:])
audit = json.loads(checks[0].read_bytes()) if checks else {}
assets = []


def encode(data):
    return base64.b64encode(data).decode()


for path in sorted(root.glob("*/filigree.json"), key=lambda p: (p.parent.name != "pendentif", p)):
    doc = json.loads(path.read_bytes())
    summary = doc["summary"]
    if not summary["parts"]:
        continue
    asset = summary["asset"]
    frame = doc["reference"]
    assert asset == path.parent.name and frame["id"] == f'frame-{frame["frame"]:06}'
    rgb = parent / asset / frame["id"] / "source.png"
    assert hashlib.sha256(rgb.read_bytes()).hexdigest() == doc["history"][0]["source_png_sha256"]
    buf = io.BytesIO()
    Image.open(rgb).save(buf, "WEBP", quality=96, method=3)
    model = (path.parent / "model.glb").read_bytes()
    assert hashlib.sha256(model).hexdigest() == doc["sha256"]["model.glb"]
    raw = (path.parent / "details.json").read_bytes()
    assert hashlib.sha256(raw).hexdigest() == doc["sha256"]["details.json"]
    details = json.loads(raw)
    if asset in audit:
        check = audit[asset]
        assert check["model_sha256"] == doc["sha256"]["model.glb"]
        if "parent_pairs" in check:
            summary["contacts"] = len(check["parent_pairs"])
            for p in details["parts"]:
                p["contacts"] = [q for i, q in check["parent_pairs"] if i == p["id"]]
    for p in details["parts"]:
        if "knots" in p:
            knots = p.pop("knots")
            p["radius"] = [fn(k["radius_px"] for k in knots) for fn in (min, max)]
            p["shift"] = max(abs(k["weave_px"]) for k in knots)
        p.pop("inner_outer_px", None)
    assets.append(dict(summary=summary, frame=frame, glb=encode(model),
                       photo=encode(buf.getvalue()), **details))
assert assets
template = Path(__file__).with_suffix(".html").read_text()
output.write_text(template.replace("__DATA__", json.dumps(assets).replace("<", r"\u003c")))
