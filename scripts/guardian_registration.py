"""Reproduce the seven-view camera and colour sensitivity study via MCP."""

import argparse
import json
import math
from pathlib import Path
import subprocess

from guardian_blueprint import ROOT, EXAMPLE, draw


def project(drawing, point):
    """Off-axis pixel coordinates relative to the registered origin."""
    pose = drawing["pose"]
    yaw, pitch = (math.radians(pose[k]) for k in ("yaw_deg", "pitch_deg"))
    x, y, z = point
    lateral = x * math.cos(yaw) - z * math.sin(yaw)
    axial = x * math.sin(yaw) + z * math.cos(yaw)
    up = y * math.cos(pitch) - axial * math.sin(pitch)
    depth = y * math.sin(pitch) + axial * math.cos(pitch)
    scale = drawing["px_per_m"] / (1 - pose["inverse_m"] * depth)
    a, b = drawing["origin_px"]
    return a + scale * lateral, b - scale * up


def other_view(binary, out, drawing, points, ribbon):
    # The y010 camera was registered using non-brow landmarks. Its strip
    # crossings have no role in the construction of the three-view patch.
    predicted = [project(drawing, p) for p in points]
    n = len(predicted) // 2
    seeds = [
        [(a + c) / 2, (b + d) / 2]
        for (a, b), (c, d) in zip(predicted[:n], predicted[n:])
    ]
    check = dict(
        part="check",
        detail="full",
        ribbon=ribbon,
        drawings=[dict(drawing, rows_px=[seeds])],
    )
    data = draw(binary, out, "fourth", check)
    if data["status"] != "unknown_depth" or len(data["samples"]) != len(predicted):
        raise ValueError("unexpected single-view drawing")
    errors = [
        s["observations"][0]["mark_px"][1] - p[1]
        for s, p in zip(data["samples"], predicted)
    ]
    return dict(
        view=drawing["view"],
        vertical_errors_px=errors,
        rms_y_px=math.sqrt(sum(e * e for e in errors) / len(errors)),
        max_y_px=max(map(abs, errors)),
    )


def measure(binary, out, drawing, check_camera):
    baseline = drawing["ribbon"]["threshold"]
    studies = []
    for threshold in (baseline, baseline - 6, baseline + 6):
        drawing["ribbon"]["threshold"] = threshold
        data = draw(binary, out, f"strip-{threshold}", drawing)
        summary = {
            k: data[k]
            for k in (
                "status",
                "rms_px",
                "max_error_px",
                "conflicts",
                "weak_contrast_marks",
            )
        }
        points = [s["point_m"] for s in data["samples"]]
        if threshold == baseline:
            reference = points
            if data["status"] != "candidate":
                raise ValueError("baseline rejected, inspect conflicts")
            document = data["document"]
            fourth = other_view(binary, out, check_camera, points, drawing["ribbon"])
        summary["threshold"] = threshold
        summary["max_change_m"] = max(
            math.dist(a, b) for a, b in zip(reference, points)
        )
        studies.append(summary)
    return dict(fourth=fourth, sensitivity=studies), document


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/vre")
    parser.add_argument("out", type=Path, help="new output directory")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    request = json.loads((EXAMPLE / "guardian-register.json").read_bytes())
    registration = draw(
        args.binary, args.out, "registration", request, "register_views"
    )
    cameras = {d["view"]: d for d in registration["drawings"]}
    info = {
        k: registration[k]
        for k in (
            "workspace_sha256",
            "trials",
            "bounds_hit",
            "lens_at_ceiling",
            "drawings",
        )
    }
    strips = [json.loads((EXAMPLE / "brow.json").read_bytes())]
    strips.extend(json.loads((EXAMPLE / "iris.json").read_bytes()))
    info["strips"] = {}
    parts = []
    for drawing in strips:
        part = drawing["part"]
        dest = args.out / part
        dest.mkdir()
        for d in drawing["drawings"]:
            d.update(cameras[d["view"]])
        study, doc = measure(args.binary, dest, drawing, cameras["y010"])
        info["strips"][part] = study
        parts.extend(doc["parts"])
    # These are construction sheets. Give each a diagnostic material.
    doc.update(
        id="registered_patches", name="Guardian measurement patches", parts=parts
    )
    doc["materials"]["brow"] = dict(color=[0.89, 0.65, 0.28], double_sided=True)
    parts[0]["material"] = "brow"
    source = args.out / "registered.json"
    source.write_text(json.dumps(doc, indent=2) + "\n")
    subprocess.run(
        [args.binary, "export", source, args.out / "registered.glb", "indexed"],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    print(json.dumps(info, indent=2))


if __name__ == "__main__":
    main()
