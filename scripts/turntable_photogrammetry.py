#!/usr/bin/env python3
"""Image-first reconstruction test on a calibrated turntable workspace.

Builds, from the `fit` views only, a visual hull and a photogrammetry base
(plane-sweep stereo fused by free-space carving), measures a round part as a
lathe from the silhouettes, and scores every result on the `holdout` views.
Optional: relative depth maps from scripts/depth_anything.py, a one-image
baseline and an existing model placed by its silhouettes.

Camera model (VRE convention, parallel camera, pitch 0): view k sees the
world point (X, Y, Z), in pixels, at x = cx + X cos(psi) - Z sin(psi) and
y = cy - Y, where psi is the view's camera yaw. Nearness t runs along
d = (sin psi, 0, cos psi). See docs/turntable-photogrammetry.md.

Dependencies (all optional to VRE): numpy, opencv-python-headless, scipy,
scikit-image, trimesh and fast-simplification.
"""
import argparse
import base64
import json
import pathlib
import sys
import time

import cv2
import numpy as np
from scipy import ndimage
from scipy.optimize import minimize

R = 200  # half extent of the X/Z grid in pixels


def load(workspace):
    ws = json.load(open(workspace))
    if len(ws["sources"]) != 1:
        sys.exit("expected one sheet source")
    sheet = cv2.imread(str(pathlib.Path(workspace).parent / ws["sources"][0]["file"]))
    views = []
    for v in ws["views"]:
        x0, y0, x1, y1 = v["window_px"]
        mask = np.zeros((y1 - y0, x1 - x0), np.uint8)
        for poly in v["silhouette"]["outer"]:
            cv2.fillPoly(mask, [np.round(np.array(poly) - [x0, y0]).astype(np.int32)], 1)
        for poly in v["silhouette"].get("holes", []) or []:
            cv2.fillPoly(mask, [np.round(np.array(poly) - [x0, y0]).astype(np.int32)], 0)
        views.append(dict(id=v["id"], role=v["role"], psi=np.radians(v["camera"]["yaw_deg"]),
                          img=sheet[y0:y1, x0:x1].copy(), mask=mask.astype(bool)))
    return views


def iou(a, b):
    return float((a & b).sum() / (a | b).sum())


def angle_gap(a, b):
    d = abs(np.degrees(a - b)) % 360
    return min(d, 360 - d)


def axis_column(views):
    """Turntable axis column from fit views 180 degrees apart, mirrored onto each other."""
    fit = [v for v in views if v["role"] == "fit"]
    pairs = [(a, b) for i, a in enumerate(fit) for b in fit[i + 1:] if angle_gap(a["psi"], b["psi"]) > 179]
    w = fit[0]["mask"].shape[1]
    xs = np.arange(w)

    def score(cx):
        src = np.round(2 * cx - xs).astype(int)
        ok = (src >= 0) & (src < w)
        total = 0.0
        for a, b in pairs:
            m = np.zeros_like(b["mask"])
            m[:, ok] = b["mask"][:, src[ok]]
            total += iou(a["mask"], m)
        return total / len(pairs)

    cands = np.arange(w / 2 - 40, w / 2 + 40, 0.5)
    scores = [score(c) for c in cands]
    i = int(np.argmax(scores))
    return float(cands[i]), float(scores[i]), len(pairs)


def grid(step=1.0):
    c = np.arange(-R, R + 1e-9, step)
    X, Z = np.meshgrid(c, c, indexing="xy")
    return c, X, Z


def project_x(X, Z, psi, cx):
    return cx + X * np.cos(psi) - Z * np.sin(psi)


def hull(views, cx):
    c, X, Z = grid()
    h, w = views[0]["mask"].shape
    occ = np.ones((h, len(c), len(c)), bool)
    for v in views:
        x = np.round(project_x(X, Z, v["psi"], cx)).astype(int)
        inside = (x >= 0) & (x < w)
        col = v["mask"][:, np.clip(x, 0, w - 1).ravel()].reshape(h, *X.shape)
        occ &= col & inside[None]
    return occ


def silhouette(occ, psi, cx, w):
    c, X, Z = grid()
    x = np.round(project_x(X, Z, psi, cx)).astype(int).ravel()
    ok = (x >= 0) & (x < w)
    h = occ.shape[0]
    out = np.zeros((h, w), bool)
    flat = occ.reshape(h, -1)
    for y in range(h):
        row = flat[y]
        if row.any():
            out[y, np.unique(x[ok & row])] = True
    return out


def ray_voxels(psi, cx, w, t):
    xs = np.arange(w) - cx
    X = xs * np.cos(psi) + t * np.sin(psi)
    Z = -xs * np.sin(psi) + t * np.cos(psi)
    return np.round(Z + R).astype(int), np.round(X + R).astype(int)


def ray_range(occ, psi, cx, h, w):
    """Front (largest t) and back (smallest t) of an occupancy grid along each pixel's ray."""
    front = np.full((h, w), np.nan)
    back = np.full((h, w), np.nan)
    n = occ.shape[1]
    for t in np.arange(-R, R + 1e-9, 1.0):
        iz, ix = ray_voxels(psi, cx, w, t)
        ok = (ix >= 0) & (ix < n) & (iz >= 0) & (iz < n)
        col = np.zeros((h, w), bool)
        col[:, ok] = occ[:, iz[ok], ix[ok]]
        front = np.where(col, t, front)
        back = np.where(col & np.isnan(back), t, back)
    return front, back


def box(a, k):
    return cv2.boxFilter(a, cv2.CV_32F, (k, k), normalize=True, borderType=cv2.BORDER_REFLECT)


def grey(im):
    return cv2.cvtColor(im, cv2.COLOR_BGR2GRAY).astype(np.float32)


def sweep(views, k, neighbours, cx, front, back, win=7):
    """Plane sweep along rows: best nearness per pixel of view k, its NCC score and the runner-up."""
    I = grey(views[k]["img"])
    h, w = I.shape
    mI = box(I, win)
    vI = box(I * I, win) - mI * mI
    ts = np.arange(np.floor(np.nanmin(back)), np.ceil(np.nanmax(front)) + 1e-9, 1.0)
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    nb = [(grey(views[j]["img"]), views[k]["psi"] - views[j]["psi"]) for j in neighbours]
    vol = np.full((len(ts), h, w), -2, np.float16)
    for i, t in enumerate(ts):
        scores = []
        for J, d in nb:
            mx = (cx + (xx - cx) * np.cos(d) + t * np.sin(d)).astype(np.float32)
            W = cv2.remap(J, mx, yy, cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT, borderValue=0)
            mW = box(W, win)
            vW = box(W * W, win) - mW * mW
            cov = box(I * W, win) - mI * mW
            scores.append(cov / np.sqrt(np.maximum(vI * vW, 1e-3)))
        s = np.sort(np.stack(scores), axis=0)
        agg = s[-2:].mean(axis=0) if len(scores) >= 2 else s[-1]
        inside = (t >= back - 0.5) & (t <= front + 0.5)
        vol[i] = np.where(inside, agg, -2).astype(np.float16)
    best = vol.argmax(axis=0)
    score = np.take_along_axis(vol, best[None], 0)[0].astype(np.float32)
    s0 = np.take_along_axis(vol, np.clip(best - 1, 0, len(ts) - 1)[None], 0)[0].astype(np.float32)
    s2 = np.take_along_axis(vol, np.clip(best + 1, 0, len(ts) - 1)[None], 0)[0].astype(np.float32)
    den = s0 - 2 * score + s2
    with np.errstate(invalid="ignore", divide="ignore"):
        off = np.where(np.abs(den) > 1e-6, 0.5 * (s0 - s2) / den, 0).clip(-0.5, 0.5)
    for d in range(-3, 4):
        np.put_along_axis(vol, np.clip(best + d, 0, len(ts) - 1)[None], -2, 0)
    return ts[best] + off, score, vol.max(axis=0).astype(np.float32)


def carve(occ, views, depths, cx, margin=3.0, need=3, erode=4):
    """Remove voxels that at least `need` views see as empty in front of a measured surface."""
    h, nz, nx = occ.shape
    votes = np.zeros(occ.shape, np.uint8)
    kernel = np.ones((2 * erode + 1, 2 * erode + 1), np.uint8)
    for v in views:
        t = depths.get(v["id"])
        if t is None:
            continue
        w = v["mask"].shape[1]
        inner = cv2.erode(v["mask"].astype(np.uint8), kernel).astype(bool)
        conf = inner & np.isfinite(t)
        if not conf.any():
            continue
        tt = np.where(conf, t, np.inf)
        for s in np.arange(np.floor(np.min(t[conf]) + margin), R + 1e-9, 1.0):
            iz, ix = ray_voxels(v["psi"], cx, w, s)
            ok = (ix >= 0) & (ix < nx) & (iz >= 0) & (iz < nz)
            ys, xs = np.nonzero(conf & (s > tt + margin) & ok[None, :])
            if len(ys):
                np.add.at(votes, (ys, iz[xs], ix[xs]), 1)
    return occ & (votes < need)


def predict(occ, views, target, cx, sources, tol=2.0):
    """Predict a view's image from other views through the occupancy's front surface."""
    tv = views[target]
    h, w = tv["mask"].shape
    ft, _ = ray_range(occ, tv["psi"], cx, h, w)
    xs = np.arange(w) - cx
    X = xs[None, :] * np.cos(tv["psi"]) + ft * np.sin(tv["psi"])
    Z = -xs[None, :] * np.sin(tv["psi"]) + ft * np.cos(tv["psi"])
    acc = np.zeros((h, w, 3))
    n = np.zeros((h, w))
    yy = np.repeat(np.arange(h)[:, None], w, 1).astype(np.float32)
    for j in sources:
        v = views[j]
        fj, _ = ray_range(occ, v["psi"], cx, h, w)
        xj = cx + X * np.cos(v["psi"]) - Z * np.sin(v["psi"])
        tj = X * np.sin(v["psi"]) + Z * np.cos(v["psi"])
        xi = np.round(np.nan_to_num(xj, nan=-1)).astype(int)
        ok = np.isfinite(ft) & (xi >= 0) & (xi < w)
        fr = np.full((h, w), np.nan)
        rows = np.nonzero(ok)
        fr[rows] = fj[rows[0], xi[rows]]
        vis = ok & (np.abs(fr - tj) <= tol)
        col = cv2.remap(v["img"].astype(np.float32), np.nan_to_num(xj, nan=-1).astype(np.float32), yy, cv2.INTER_LINEAR)
        acc[vis] += col[vis]
        n[vis] += 1
    return np.where(n[..., None] > 0, acc / np.maximum(n, 1)[..., None], np.nan), n


def score_prediction(pred, n, view, win=7):
    m = view["mask"] & (n > 0)
    P = grey(np.nan_to_num(pred).astype(np.uint8))
    I = grey(view["img"])
    mP, mI = box(P, win), box(I, win)
    cov = box(P * I, win) - mP * mI
    ncc = cov / np.sqrt(np.maximum((box(P * P, win) - mP ** 2) * (box(I * I, win) - mI ** 2), 1e-3))
    return dict(mae=round(float(np.abs(P - I)[m].mean()), 2), ncc=round(float(np.median(ncc[m])), 3),
                cover=round(float(m.sum() / view["mask"].sum()), 3))


def neighbours(views, k, within=30.5, exclude_self=True):
    return [j for j, v in enumerate(views) if v["role"] == "fit" and (j != k or not exclude_self)
            and angle_gap(v["psi"], views[k]["psi"]) <= within]


def evaluate(name, occ, views, cx, images=True):
    w = views[0]["mask"].shape[1]
    rows = []
    for k, v in enumerate(views):
        if v["role"] != "holdout":
            continue
        r = {"view": v["id"], "iou": round(iou(silhouette(occ, v["psi"], cx, w), v["mask"]), 3)}
        if images:
            r.update(score_prediction(*predict(occ, views, k, cx, neighbours(views, k)), v))
        rows.append(r)
    mean = {key: round(float(np.mean([r[key] for r in rows])), 3) for key in rows[0] if key != "view"}
    print(name, json.dumps(mean), flush=True)
    return {"mean": mean, "views": rows}


def frame(occ, height_m, foot_m):
    rows = np.nonzero(occ.any(axis=(1, 2)))[0]
    top, bottom = int(rows.min()), int(rows.max()) + 1
    return height_m / (bottom - top), bottom, foot_m


def surface_edit(occ, part_id, name, evidence, scale, bottom, foot, step=3, faces=140000):
    import trimesh
    from skimage import measure
    h = occ.shape[0] // step * step
    n = occ.shape[1] // step * step
    g = occ[:h, :n, :n].reshape(h // step, step, n // step, step, n // step, step).mean(axis=(1, 3, 5))
    g = np.pad(ndimage.gaussian_filter(g.astype(np.float32), 0.7), 1)
    verts, tri, _, _ = measure.marching_cubes(g, 0.5)
    verts = (verts - 1) * step
    pos = np.c_[(verts[:, 2] - R) * scale, foot + (bottom - verts[:, 0]) * scale, (verts[:, 1] - R) * scale]
    mesh = trimesh.Trimesh(pos, tri[:, ::-1], process=True)
    if len(mesh.faces) > faces:
        mesh = mesh.simplify_quadric_decimation(face_count=faces)
    v = np.round(mesh.vertices, 5)
    f = mesh.faces
    a, b, c = v[f[:, 0]], v[f[:, 1]], v[f[:, 2]]
    keep = (0.5 * np.linalg.norm(np.cross(b - a, c - a), axis=1) > 1e-9) & (f[:, 0] != f[:, 1]) & (f[:, 1] != f[:, 2]) & (f[:, 0] != f[:, 2])
    mesh = trimesh.Trimesh(v, f[keep], process=True)
    mesh.remove_unreferenced_vertices()
    part = {"id": part_id, "name": name, "role": "measured base",
            "provenance": {"kind": "inferred", "evidence": evidence},
            "shape": {"kind": "surface", "positions": np.round(mesh.vertices, 5).tolist(),
                      "indices": mesh.faces.tolist()}}
    return {"revision": 0, "label": name, "changes": [{"op": "upgrade", "version": 4}, {"op": "put", "part": part}]}, len(mesh.faces)


def lathe_part(views, cx, y0, y1, scale, bottom, foot):
    """A round part between rows y0 and y1: radius per row from the fit silhouettes, centre offset by least squares."""
    fit = [v for v in views if v["role"] == "fit"]
    psi = np.array([v["psi"] for v in fit])
    A = np.c_[np.cos(psi), -np.sin(psi)]
    radius, centres, spread = [], [], []
    for y in range(y0, y1 + 1):
        left = np.array([cx - np.nonzero(v["mask"][y])[0].min() + 0.5 for v in fit])
        right = np.array([np.nonzero(v["mask"][y])[0].max() + 0.5 - cx for v in fit])
        diam = left + right
        radius.append(np.median(diam) / 2)
        spread.append(np.percentile(diam, 90) - np.percentile(diam, 10))
        centres.append(np.linalg.lstsq(A, (right - left) / 2, rcond=None)[0])
    radius = np.convolve(np.pad(radius, 2, mode="edge"), np.ones(5) / 5, mode="valid")
    ex, ez = np.median(np.array(centres), axis=0)
    ys = np.arange(y0, y1 + 1)
    Y = lambda y: foot + (bottom - y) * scale
    prof = ([[0.0, round(Y(y1 + 0.5), 5)]] + [[round(float(r) * scale, 5), round(Y(y + 0.5), 5)] for y, r in zip(ys[::-1], radius[::-1])]
            + [[0.0, round(Y(y0 - 0.5), 5)]])
    part = {"id": "pedestal", "name": "Pedestal", "role": "measured part",
            "provenance": {"kind": "inferred", "evidence": f"Lathe measured from the fit silhouettes: median radius per row {y0}-{y1}, centre ({ex:.1f}, {ez:.1f}) px from the turntable axis, {scale:.6f} m per px."},
            "position": [round(float(ex) * scale, 5), 0.0, round(float(ez) * scale, 5)], "rotation": [-90, 0, 0],
            "shape": {"kind": "lathe", "segments": 96, "profile": prof}}
    w = views[0]["mask"].shape[1]
    scores = []
    for v in views:
        if v["role"] != "holdout":
            continue
        xc = cx + ex * np.cos(v["psi"]) - ez * np.sin(v["psi"])
        lathe = np.abs(np.arange(w)[None, :] + 0.5 - xc) <= radius[:, None]
        scores.append({"view": v["id"], "iou": round(iou(lathe, v["mask"][y0:y1 + 1]), 3)})
    stats = {"rows": [y0, y1], "radius_px": [round(float(radius.min()), 1), round(float(radius.max()), 1)],
             "centre_px": [round(float(ex), 1), round(float(ez), 1)], "diameter_spread_px_median": round(float(np.median(spread)), 1),
             "holdout_iou_mean": round(float(np.mean([s["iou"] for s in scores])), 3), "holdout": scores}
    return part, radius, (ex, ez), stats


def depth_maps(views, mapdir):
    out = {}
    for v in views:
        p = pathlib.Path(mapdir) / f"{v['id']}.json"
        if v["role"] == "fit" and p.exists():
            h, w = v["mask"].shape
            m = json.load(open(p))
            out[v["id"]] = np.frombuffer(base64.b64decode(m["near_white_u8"]), np.uint8).reshape(h, w).astype(np.float64)
    return out


def affine(x, y, iterations=10):
    wgt = np.ones_like(x)
    for _ in range(iterations):
        a, b = np.linalg.lstsq(np.c_[x, np.ones_like(x)] * wgt[:, None], y * wgt, rcond=None)[0]
        r = y - (a * x + b)
        s = 1.4826 * np.median(np.abs(r)) + 1e-6
        wgt = 1 / np.maximum(1, np.abs(r) / (2 * s))
    return a, b


def one_image(view, u, cx):
    """One view only: silhouette plus relief, depth range from a round-object prior, mirrored about the axis plane."""
    h, w = view["mask"].shape
    cols = np.nonzero(view["mask"].any(0))[0]
    width = cols.max() - cols.min()
    rel = np.where(view["mask"], u, np.nan)
    lo, hi = np.nanpercentile(rel, 5), np.nanpercentile(rel, 95)
    c, X, Z = grid()
    x = np.round(project_x(X, Z, view["psi"], cx)).astype(int)
    t = X * np.sin(view["psi"]) + Z * np.cos(view["psi"])
    ok = (x >= 0) & (x < w)
    xi = np.clip(x, 0, w - 1)
    out = {}
    for name, front in (("slab", np.where(view["mask"], width / 2, np.nan)),
                        ("depth", np.where(view["mask"], (rel - lo) / (hi - lo) * width / 2, np.nan))):
        occ = np.zeros((h, len(c), len(c)), bool)
        for y in range(h):
            f = front[y, xi]
            occ[y] = view["mask"][y, xi] & ok & (t <= f) & (t >= -f)
        out[name] = occ
    return out


def place_model(glb, views, cx, start):
    """Fit scale, translation and yaw of a mesh to the fit silhouettes only."""
    import trimesh
    mesh = trimesh.load(glb, force="mesh")
    if len(mesh.faces) > 40000:
        mesh = mesh.simplify_quadric_decimation(face_count=40000)
    V, F = mesh.vertices, mesh.faces
    fit = [v for v in views if v["role"] == "fit"]
    h, w = fit[0]["mask"].shape

    def transform(p):
        s, tx, ty, tz, yaw = p
        X = V[:, 0] * np.cos(yaw) + V[:, 2] * np.sin(yaw)
        Z = -V[:, 0] * np.sin(yaw) + V[:, 2] * np.cos(yaw)
        return np.c_[s * X + tx, s * V[:, 1] + ty, s * Z + tz]

    def sil(P, psi):
        x = cx + P[:, 0] * np.cos(psi) - P[:, 2] * np.sin(psi)
        y = (h - 1) - P[:, 1]
        m = np.zeros((h, w), np.uint8)
        cv2.fillPoly(m, list(np.round(np.stack([x[F], y[F]], -1) * 4).astype(np.int32)), 1, shift=2)
        return m.astype(bool)

    def score(p, vs):
        P = transform(p)
        return np.mean([iou(sil(P, v["psi"]), v["mask"]) for v in vs])

    rows = np.nonzero(fit[0]["mask"].any(1))[0]
    s0 = (rows.max() - rows.min()) / (V[:, 1].max() - V[:, 1].min())
    p0 = np.array([s0, start[0], (h - 1 - rows.max()) - s0 * V[:, 1].min(), start[1], 0.0])
    step = np.array([0.05 * s0, 10.0, 10.0, 10.0, 0.1])
    simplex = lambda p, k: np.vstack([p] + [p + np.eye(5)[i] * step[i] / k for i in range(5)])
    r = minimize(lambda q: -score(q, fit[::3]), p0, method="Nelder-Mead",
                 options=dict(maxiter=150, xatol=0.1, fatol=1e-4, initial_simplex=simplex(p0, 1)))
    r = minimize(lambda q: -score(q, fit), r.x, method="Nelder-Mead",
                 options=dict(maxiter=100, xatol=0.05, fatol=1e-5, initial_simplex=simplex(r.x, 4)))
    P = transform(r.x)
    rows = [{"view": v["id"], "iou": round(iou(sil(P, v["psi"]), v["mask"]), 3)} for v in views if v["role"] == "holdout"]
    return {"params": [round(float(x), 4) for x in r.x], "fit_iou": round(float(-r.fun), 3),
            "mean": {"iou": round(float(np.mean([x["iou"] for x in rows])), 3)}, "views": rows}


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("workspace")
    ap.add_argument("out", help="new directory")
    ap.add_argument("--depth", help="maps from scripts/depth_anything.py for the fit views")
    ap.add_argument("--one-image", default="y000", help="fit view for the one-image baseline (needs --depth)")
    ap.add_argument("--model", help="a VRE-exported GLB to place by its silhouettes and score")
    ap.add_argument("--pedestal", nargs=2, type=int, default=[446, 490], help="rows of the round pedestal")
    ap.add_argument("--height-m", type=float, default=1.22526, help="metric height given to the subject")
    ap.add_argument("--foot-m", type=float, default=-0.789, help="Y of the subject's lowest row")
    a = ap.parse_args()
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=False)
    t0 = time.time()
    views = load(a.workspace)
    fitidx = [k for k, v in enumerate(views) if v["role"] == "fit"]
    fit = [views[k] for k in fitidx]
    cx, mirror, pairs = axis_column(views)
    report = {"workspace": a.workspace, "fit_views": len(fit), "holdout_views": len(views) - len(fit),
              "axis_column_px": cx, "opposite_mirror_iou": round(mirror, 3), "opposite_pairs": pairs}
    print("axis", cx, "mirror IoU", round(mirror, 3), flush=True)
    occ = hull(fit, cx)
    report["hull"] = evaluate("hull", occ, views, cx)
    stereo = {}
    for k in fitidx:
        h, w = views[k]["mask"].shape
        front, back = ray_range(occ, views[k]["psi"], cx, h, w)
        t, s, s2 = sweep(views, k, neighbours(views, k), cx, front, back)
        stereo[views[k]["id"]] = (t, s, s2)
    depth = {i: np.where((s > 0.5) & ((s - s2) > 0.05) & views[[v["id"] for v in views].index(i)]["mask"], t, np.nan)
             for i, (t, s, s2) in stereo.items()}
    photo = carve(occ, fit, depth, cx)
    report["photogrammetry"] = evaluate("photogrammetry", photo, views, cx)
    smooth = ndimage.gaussian_filter(photo.astype(np.float32), 1.5) > 0.5
    report["photogrammetry_smoothed"] = evaluate("photogrammetry smoothed", smooth, views, cx)
    scale, bottom, foot = frame(photo, a.height_m, a.foot_m)
    edit, faces = surface_edit(photo, "photo_base", "Photogrammetry base",
                               "Plane-sweep stereo on the fit views (window 7, fit neighbours within 30 degrees), fused by free-space carving of the 1 px visual hull "
                               "(NCC > 0.5, margin > 0.05, 3 votes, 4 px silhouette border ignored), marching cubes at 3 px. Generated witness: sides and back come from an AI-generated video.",
                               scale, bottom, foot)
    json.dump(edit, open(out / "base_edit.json", "w"))
    part, radius, centre, stats = lathe_part(views, cx, *a.pedestal, scale, bottom, foot)
    json.dump({"revision": 1, "label": "Add the measured pedestal", "changes": [{"op": "put", "part": part}]}, open(out / "pedestal_edit.json", "w"))
    report["base_triangles"] = faces
    report["metres_per_px"] = round(scale, 6)
    report["pedestal"] = stats
    print("pedestal", json.dumps({k: v for k, v in stats.items() if k != "holdout"}), flush=True)
    if a.depth:
        maps = depth_maps(views, a.depth)
        align, mono, combined = {}, {}, {}
        for v in fit:
            u = maps[v["id"]]
            t, s, s2 = stereo[v["id"]]
            conf = v["mask"] & (s > 0.6) & ((s - s2) > 0.1)
            ka, kb = affine(u[conf], t[conf].astype(np.float64))
            r = t[conf] - (ka * u[conf] + kb)
            align[v["id"]] = {"corr": round(float(np.corrcoef(u[conf], t[conf])[0, 1]), 3), "median_px": round(float(np.median(np.abs(r))), 1),
                              "p90_px": round(float(np.percentile(np.abs(r), 90)), 1), "span_px": round(float(np.percentile(t[conf], 95) - np.percentile(t[conf], 5)), 1)}
            hf, _ = ray_range(occ, v["psi"], cx, *v["mask"].shape)
            ok = v["mask"] & np.isfinite(hf)
            ha, hb = np.linalg.lstsq(np.c_[u[ok], np.ones(ok.sum())], hf[ok], rcond=None)[0]
            mono[v["id"]] = np.where(v["mask"], ha * u + hb, np.nan)
            combined[v["id"]] = np.where(np.isfinite(depth[v["id"]]), depth[v["id"]], np.where(v["mask"], ka * u + kb, np.nan))
        report["depth_alignment"] = {"median_corr": round(float(np.median([x["corr"] for x in align.values()])), 3),
                                     "median_error_px": round(float(np.median([x["median_px"] for x in align.values()])), 1),
                                     "median_p90_px": round(float(np.median([x["p90_px"] for x in align.values()])), 1), "views": align}
        report["depth_only"] = evaluate("depth maps only", carve(occ, fit, mono, cx), views, cx)
        report["stereo_and_depth"] = evaluate("stereo and depth", carve(occ, fit, combined, cx), views, cx)
        one = [v for v in views if v["id"] == a.one_image][0]
        for name, o in one_image(one, maps[one["id"]], cx).items():
            report[f"one_image_{name}"] = evaluate(f"one image ({name})", o, views, cx, images=False)
    if a.model:
        report["model"] = place_model(a.model, views, cx, centre)
        print("model", json.dumps(report["model"]["mean"]), flush=True)
    report["seconds"] = round(time.time() - t0)
    json.dump(report, open(out / "report.json", "w"), indent=1)
    np.save(out / "photo.npy", photo)
    print("done", report["seconds"], "s", flush=True)


if __name__ == "__main__":
    main()
