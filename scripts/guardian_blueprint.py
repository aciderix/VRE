"""Reproduce the local Guardian study via the VRE MCP server. No source model."""

import argparse
import base64
import json
import math
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
WORKSPACE = ROOT / "references/turntable/guardian/views.json"
EXAMPLE = ROOT / "examples/blueprint"


def draw(binary, out, stem, request, tool="blueprint"):
    # The MCP host takes a path, but no project is opened or created.
    message = dict(
        jsonrpc="2.0",
        id=1,
        method="tools/call",
        params=dict(name=tool, arguments=request),
    )
    reply = subprocess.run(
        [binary, "mcp", out / "unused.vre", "--views", WORKSPACE],
        input=json.dumps(message) + "\n",
        capture_output=True,
        text=True,
        check=True,
    )
    response = json.loads(reply.stdout)
    if "error" in response:
        raise ValueError(response["error"])
    result = response["result"]
    data = json.loads(result["content"][0]["text"])
    if result["isError"]:
        raise ValueError(data)
    (out / f"{stem}.png").write_bytes(
        base64.b64decode(result["content"][1]["data"], validate=True)
    )
    (out / f"{stem}.json").write_text(json.dumps(data, indent=2) + "\n")
    return data


def check_other_view(binary, out, request, model):
    # y010 is a fit image excluded from this construction, not an official holdout.
    # Register once on the same pupil tip. Predict x from the frozen patch.
    view = next(
        v for v in json.loads(WORKSPACE.read_bytes())["views"] if v["id"] == "y010"
    )
    angle = math.radians(view["camera"]["yaw_deg"])
    left, top, *_ = view["window_px"]
    origin = [left + 246.5, top + 190]

    def project(p):
        x, y, z = p
        return [
            origin[0] + 1000 * (x * math.cos(angle) - z * math.sin(angle)),
            origin[1] - 1000 * y,
        ]

    predicted = [project(p) for p in model["parts"][0]["shape"]["positions"]]
    n = len(predicted) // 2
    seeds = [
        [(x + a) / 2, (y + b) / 2]
        for (x, y), (a, b) in zip(predicted[:n], predicted[n:])
    ]
    inspection = dict(
        part="check",
        detail="full",
        ribbon=request["ribbon"],
        drawings=[
            dict(view=view["id"], origin_px=origin, px_per_m=1000, rows_px=[seeds])
        ],
    )
    other = draw(binary, out, "fourth", inspection)
    if other["status"] != "unknown_depth" or len(other["samples"]) != len(predicted):
        raise ValueError("unexpected single-view drawing")
    # Only the vertical crossing was measured independently, not x.
    errors = [
        s["observations"][0]["mark_px"][1] - p[1]
        for s, p in zip(other["samples"], predicted)
    ]
    return dict(
        view=view["id"],
        vertical_errors_px=errors,
        rms_y_px=math.sqrt(sum(e * e for e in errors) / len(errors)),
        max_y_px=max(map(abs, errors)),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/vre")
    parser.add_argument(
        "--depth", type=Path, help="directory of optional preconstruction depth maps"
    )
    parser.add_argument("out", type=Path, help="new directory")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    conflict = draw(
        args.binary,
        args.out,
        "conflict",
        json.loads((EXAMPLE / "conflict.json").read_bytes()),
    )
    if conflict["status"] != "conflict" or "document" in conflict:
        raise ValueError("unexpected proposal from incompatible drawings")
    request = json.loads((EXAMPLE / "brow.json").read_bytes())
    if args.depth:
        for drawing in request["drawings"]:
            drawing["depth"] = json.loads(
                (args.depth / (drawing["view"] + ".json")).read_bytes()
            )
    result = draw(args.binary, args.out, "fit", request)
    if result["status"] != "candidate":
        raise ValueError(result["status"])
    doc = result["document"]
    source = args.out / "inlay.json"
    source.write_text(json.dumps(doc, indent=2) + "\n")
    subprocess.run(
        [args.binary, "export", source, args.out / "inlay.glb", "indexed"],
        stdout=subprocess.DEVNULL,
        check=True,
    )
    stats = {
        key: result[key] for key in ["max_error_px", "rms_px", "weak_contrast_marks"]
    }
    stats["check"] = check_other_view(args.binary, args.out, request, doc)
    print(json.dumps(stats, indent=2))


if __name__ == "__main__":
    main()
