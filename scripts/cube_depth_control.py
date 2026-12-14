"""Re-estimate relative depth on VRE's own renders at the cube fit cameras."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "examples/cube/oriented.json"
WORKSPACE = ROOT / "references/cube/oriented.json"
VRE = ROOT / "target/release/vre"


def read(path):
    return json.loads(path.read_bytes())


def vre(*args):
    return json.loads(subprocess.check_output([VRE, *args]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("replay", type=Path, help="directory produced by docs/depth.md with q8.onnx and six reports")
    args = parser.parse_args()
    out = args.replay / "control"
    out.mkdir(exist_ok=False)
    workspace = out / "control.json"
    sources, views = [], []
    original = {}
    for view in read(WORKSPACE)["views"]:
        if view["role"] != "fit":
            continue
        name = view["id"]
        original[name] = read(args.replay / f"{name}-report.json")["data"]
        # Use the saved beauty camera. Only the image content changes.
        image = out / f"{name}.png"
        camera = out / f"{name}.camera.json"
        camera.write_text(json.dumps(read(args.replay / f"maps/{name}.json")["camera"]), encoding="utf-8")
        vre("render", PROJECT, image, camera)
        left, top, right, bottom = view["window_px"]
        size = [right-left, bottom-top]
        sources.append(dict(id=name, file=image.name, kind="image", size_px=size,
                            sha256=hashlib.sha256(image.read_bytes()).hexdigest(),
                            origin="VRE oriented cube render with translated original mask"))
        silhouette = {kind: [[[x-left, y-top] for x, y in loop] for loop in loops]
                      for kind, loops in view["silhouette"].items()}
        views.append(dict(id=name, source=name, role="fit", visibility="complete", origin="agent",
                          orientation=view["orientation"], camera=view["camera"],
                          window_px=[0, 0, *size], silhouette=silhouette))
    workspace.write_text(json.dumps(dict(id="synthetic_control", format="vre-views-1",
                                         views=views, sources=sources)), encoding="utf-8")
    settings = read(PROJECT.with_name("compare.json"))
    comparison = out / "compare.json"
    result = vre("call", PROJECT, "compare_views", json.dumps(dict(settings, detail="parts")),
                 out / "fit.png", "--views", workspace)
    comparison.write_text(json.dumps(result), encoding="utf-8")
    subprocess.run([sys.executable, Path(__file__).with_name("depth_anything.py"),
                    "--weights", args.replay / "q8.onnx", "--workspace", workspace,
                    "--comparison", comparison, "--out", out / "maps", *original], check=True)
    for name, baseline in original.items():
        report = vre("call", PROJECT, "compare_depth", out / f"maps/{name}.json",
                     out / f"{name}-check.png", "--views", workspace)
        trial = report["data"]
        for key in ("view", "camera", "document_sha256", "weights_sha256", "overlap_px"):
            if trial[key] != baseline[key]:
                raise ValueError(f"{name} control changed {key}")
        (out / f"{name}-report.json").write_text(json.dumps(report), encoding="utf-8")
        print(name, "reference vs render", [(row["spearman"], row["local_order"][0]["agreement"])
                                             for row in (baseline, trial)])


if __name__ == "__main__":
    main()
