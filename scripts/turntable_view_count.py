#!/usr/bin/env python3
"""How many views does an image-first base need? Rebuild the hull and the
photogrammetry base from N evenly spaced fit views of a turntable workspace,
or from named fit views, and score both on the same held-out views as scripts/turntable_photogrammetry.py.

The axis column and the per-view yaw stay those of the full calibration.
Stereo pairs each view with the chosen views within max(30.5, 1.5 x spacing)
degrees; carving still needs 3 votes, so fewer than 3 views leave the hull.
"""
import argparse
import json
import pathlib
import sys
import time

import numpy as np

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import turntable_photogrammetry as tp  # noqa: E402


def pick(views, n):
    fit = [k for k, v in enumerate(views) if v["role"] == "fit"]
    chosen = []
    for i in range(n):
        target = np.radians(-i * 360.0 / n)
        chosen.append(min((k for k in fit if k not in chosen), key=lambda k: tp.angle_gap(views[k]["psi"], target)))
    return sorted(chosen)


def near(views, k, chosen, within):
    return [j for j in chosen if j != k and tp.angle_gap(views[j]["psi"], views[k]["psi"]) <= within]


def score(occ, views, chosen, cx, within):
    w = views[0]["mask"].shape[1]
    rows = []
    for k, v in enumerate(views):
        if v["role"] != "holdout":
            continue
        r = {"view": v["id"], "iou": round(tp.iou(tp.silhouette(occ, v["psi"], cx, w), v["mask"]), 3)}
        src = near(views, k, chosen, within)
        if src:
            r.update(tp.score_prediction(*tp.predict(occ, views, k, cx, src), v))
        rows.append(r)
    keys = sorted({key for r in rows for key in r if key != "view"})
    return {"mean": {key: round(float(np.mean([r[key] for r in rows if key in r])), 3) for key in keys}, "views": rows}


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("workspace")
    ap.add_argument("out", help="JSON report to write")
    ap.add_argument("sets", nargs="+", help="a view count such as 8, or explicit views such as y000+y090")
    ap.add_argument("--axis", type=float, default=236.0, help="axis column from the full calibration")
    a = ap.parse_args()
    views = tp.load(a.workspace)
    report = {}
    ids = [v["id"] for v in views]
    for spec in a.sets:
        t0 = time.time()
        chosen = pick(views, int(spec)) if spec.isdigit() else sorted(ids.index(x) for x in spec.split("+"))
        n = len(chosen)
        within = max(30.5, 1.5 * 360.0 / n)
        occ = tp.hull([views[k] for k in chosen], a.axis)
        entry = {"views": [views[k]["id"] for k in chosen], "stereo_within_deg": within}
        entry["hull"] = score(occ, views, chosen, a.axis, within)
        depth = {}
        for k in chosen:
            nb = near(views, k, chosen, within)
            if not nb:
                continue
            h, w = views[k]["mask"].shape
            front, back = tp.ray_range(occ, views[k]["psi"], a.axis, h, w)
            t, s, s2 = tp.sweep(views, k, nb, a.axis, front, back)
            depth[views[k]["id"]] = np.where(views[k]["mask"] & (s > 0.5) & ((s - s2) > 0.05), t, np.nan)
        photo = tp.carve(occ, [views[k] for k in chosen], depth, a.axis)
        entry["photogrammetry"] = score(photo, views, chosen, a.axis, within)
        entry["seconds"] = round(time.time() - t0)
        report[spec] = entry
        print(spec, "hull", json.dumps(entry["hull"]["mean"]), "photo", json.dumps(entry["photogrammetry"]["mean"]), entry["seconds"], "s", flush=True)
        json.dump(report, open(a.out, "w"), indent=1)


if __name__ == "__main__":
    main()
