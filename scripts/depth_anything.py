"""Optional local Depth Anything V2 Small adapter. See docs/depth.md."""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import re
import sys
import time

# onnx-community/depth-anything-v2-small at 4472b7362082ad9968fee890ca0f1e5aca36b93d
MODELS = {
    "afb6a5c28f3b6bf1618c6e43f02073ef9dfdc70e937502d51603e57b0a1df10c": "fp32",
    "fcf51f1b230362b28690bb9d1809bf0431f29cad20534e3f589bd7285547f20d": "q8",
}


def select(ws, names, *, blueprint=False):
    if not 1 <= len(set(names)) == len(names) <= 16:
        raise ValueError("supply 1 to 16 distinct construction views")
    pairs = []
    for name in names:
        if not re.fullmatch(r"[a-zA-Z0-9_-]{1,80}", name):
            raise ValueError("invalid view ID")
        view = next((v for v in ws["views"] if v["id"] == name), None)
        if not view or view.get("role") != "fit" or view.get("visibility", "complete") != "complete":
            raise ValueError(f"{name} must be a complete construction view")
        if not view.get("camera") or (not blueprint and not view.get("silhouette")):
            raise ValueError(f"{name} needs a camera and comparison mode also needs a silhouette")
        src = next((s for s in ws["sources"] if s["id"] == view["source"]), None)
        if not src or Path(src["file"]).name != src["file"] or not src["file"].lower().endswith(".png"):
            raise ValueError(f"{name} needs a plain PNG filename")
        x, y, r, b = view["window_px"]
        w, h = src["size_px"]
        if not (0 <= x < r <= w and 0 <= y < b <= h and w*h <= 64*1024**2
                and 16 <= min(r-x, b-y) and max(r-x, b-y) <= 1024):
            raise ValueError(f"invalid or oversized crop for {name}")
        pairs.append((view, src))
    return pairs


def checked(path, maximum, digests):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > maximum:
        raise ValueError(f"expected a bounded local file at {path}")
    data = path.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    if digest not in digests:
        raise ValueError(f"SHA-256 mismatch for {path.name}")
    return data, digest


def infer(session, crop):
    import numpy as np
    from PIL import Image

    # Preserve aspect, round both axes to patch boundaries and bound attention memory.
    factor = min(518 / min(crop.size), 980 / max(crop.size))
    size = tuple(max(1, round(n * factor / 14)) * 14 for n in crop.size)
    rgb = np.asarray(crop.resize(size, Image.Resampling.BICUBIC), dtype=np.float32) / 255
    rgb -= np.array([0.485, 0.456, 0.406], dtype=np.float32)
    rgb /= np.array([0.229, 0.224, 0.225], dtype=np.float32)
    inputs = np.ascontiguousarray(rgb.transpose(2, 0, 1)[None])
    result = session.run(["predicted_depth"], {"pixel_values": inputs})[0]
    if result.shape != (1, size[1], size[0]) or not np.isfinite(result).all():
        raise ValueError("invalid output shape or non-finite depth")
    depth = np.asarray(Image.fromarray(result[0]).resize(crop.size, Image.Resampling.BICUBIC))
    span = np.ptp(depth)
    if not np.isfinite(span) or span <= 0:
        raise ValueError("no relative depth range")
    return np.rint((depth - depth.min()) / span * 255).astype(np.uint8).tobytes(), size


def fit_cameras(ws, pairs, comparison):
    # vre-views-1 omits the revision on some new workspaces. Rust defaults it to zero.
    if comparison["preview"] or (comparison["workspace"], comparison["revision"]) != (ws["id"], ws.get("revision", 0)):
        raise ValueError("use a saved comparison from the same reference workspace")
    cameras = {row["id"]: row["render_camera"] for row in comparison["views"]}
    for view, _ in pairs:
        camera = cameras[view["id"]]
        x, y, r, b = view["window_px"]
        if (camera["width"], camera["height"]) != (r-x, b-y):
            raise ValueError("use native crop resolution in compare_views")
    return cameras


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--weights", type=Path, required=True)
    parser.add_argument("--workspace", type=Path, required=True)
    reports = parser.add_mutually_exclusive_group(required=True)
    reports.add_argument("--comparison", type=Path, help="saved compare_views CLI result")
    reports.add_argument("--blueprint", type=Path, help="saved views CLI result before modelling")
    parser.add_argument("--out", type=Path, required=True, help="new directory")
    parser.add_argument("views", nargs="+")
    args = parser.parse_args()
    ws = json.loads(args.workspace.read_bytes())
    pairs = select(ws, args.views, blueprint=bool(args.blueprint))
    report = json.loads((args.comparison or args.blueprint).read_bytes())
    comparison = report if args.blueprint else report["data"]
    if args.blueprint:
        if (comparison["id"], comparison["revision"]) != (ws["id"], ws.get("revision", 0)):
            raise ValueError("use a views report from the same workspace")
        cameras = {}
    else:
        cameras = fit_cameras(ws, pairs, comparison)
    model, digest = checked(args.weights, 100_000_000, MODELS)
    import onnxruntime as ort
    from PIL import Image
    ort.disable_telemetry_events()
    options = ort.SessionOptions()
    options.intra_op_num_threads = 3
    session = ort.InferenceSession(model, options, providers=["CPUExecutionProvider"])
    args.out.mkdir(parents=True, exist_ok=False)
    for view, src in pairs:
        raw, _ = checked(args.workspace.parent / src["file"], 16*1024**2, [src["sha256"]])
        with Image.open(io.BytesIO(raw), formats=["PNG"]) as source:
            if list(source.size) != src["size_px"] or source.is_animated:
                raise ValueError("invalid source dimensions or animation")
            region = source.crop(view["window_px"]).convert("RGBA")
            crop = Image.alpha_composite(Image.new("RGBA", region.size, "white"), region).convert("RGB")
        started = time.monotonic()
        values, size = infer(session, crop)
        name = view["id"]
        request = dict(view=name, workspace_sha256=comparison["workspace_sha256"],
                       source_sha256=src["sha256"], window_px=view["window_px"],
                       estimator=f"Depth Anything V2 Small {MODELS[digest]} ONNX Runtime {ort.__version__} CPU {size[0]}x{size[1]}",
                       weights_sha256=digest,
                       near_white_u8=base64.b64encode(values).decode("ascii"))
        if cameras:
            request["camera"] = cameras[name]
        with (args.out / f"{name}.png").open("xb") as file:
            Image.frombytes("L", crop.size, values).save(file, format="PNG")
        with (args.out / f"{name}.json").open("x", encoding="utf-8") as file:
            json.dump(request, file, allow_nan=False)
        print(json.dumps({"view": name, "input_px": size, "seconds": round(time.monotonic()-started, 3),
                          "map_sha256": hashlib.sha256(values).hexdigest()}), flush=True)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, ImportError, RuntimeError) as error:
        sys.exit(f"depth adapter: {error}")
