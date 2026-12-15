"""VRE depth protocol 1. Trusted adapter, no model downloads or custom ops."""
import json
from pathlib import Path
import sys
import numpy as np
from PIL import Image
import onnxruntime as ort

folder, model, backend = sys.argv[1:]
folder = Path(folder)
provider = {"cpu": "CPUExecutionProvider", "cuda": "CUDAExecutionProvider"}[backend]
if provider not in ort.get_available_providers():
    raise RuntimeError(f"unavailable inference provider {provider}")
opts = ort.SessionOptions()
opts.intra_op_num_threads = 2
opts.inter_op_num_threads = 1
session = ort.InferenceSession(model, opts, providers=[provider])
if session.get_providers()[0] != provider:
    raise RuntimeError("failed to initialize selected provider")
session.disable_fallback()
mean = np.array([0.485, 0.456, 0.406], dtype=np.float32)
std = np.array([0.229, 0.224, 0.225], dtype=np.float32)
request = json.loads((folder / "request.json").read_text())
assert request["version"] == 1
resolution = request["resolution"]
if resolution not in (518, 1036):
    raise ValueError("invalid input resolution")
for i, frame in enumerate(request["frames"]):
    width, height, left, top, size = frame
    img = Image.frombytes("RGB", (width, height), (folder / f"{i}.rgb").read_bytes())
    square = img.crop((left, top, left + size, top + size))
    pixels = np.asarray(square.resize((resolution, resolution), Image.Resampling.BICUBIC), np.float32)
    tensor = ((pixels / 255.0 - mean) / std).transpose(2, 0, 1)[None]
    depth = session.run(None, {session.get_inputs()[0].name: tensor})[0]
    if depth.shape != (1, resolution, resolution) or not np.isfinite(depth).all():
        raise ValueError("invalid inverse depth")
    depth.astype("<f4").tofile(folder / f"{i}.depth")
(folder / "response.json").write_text(json.dumps({
    "version": 1, "provider": provider, "runtime": ort.__version__,
    "frames": len(request["frames"])
}))
