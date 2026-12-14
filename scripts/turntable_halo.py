#!/usr/bin/env python3
"""Measure the Guardian's halo from the fit views of the turntable workspace and
build it as editable VCL parts on the photogrammetry base.

Steps, all from `fit` views (see docs/turntable-photogrammetry.md):
1. the outer edge as a 3D circle fitted to the silhouettes;
2. the ray count from a periodogram of the unwrapped back views;
3. the plane and rim thickness from the base's outer-ring voxels;
4. the ornaments' tips from the silhouettes.
Ring radii come from the unwrapped back views and are fixed below. The inner
ring's and rays' thickness are designed. The halo region of the held-out
views scores the base, the base with the measured halo and, optionally, the
hand-made model placed as in scripts/turntable_photogrammetry.py.

Needs the output directory of scripts/turntable_photogrammetry.py (photo.npy,
report.json) and the same Python packages.
"""
import argparse
import json
import pathlib
import sys

import cv2
import numpy as np
from scipy.optimize import minimize

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import turntable_photogrammetry as tp  # noqa: E402

G = tp.R
# Radii in units of the outer radius, read on the unwrapped back views (radial profile printed in the report).
RADII = {"outer": (0.81, 1.00), "inner": (0.54, 0.60), "ray_base": 0.60, "ray_tip": 0.79, "ray_half_width_px": 2.7,
         "ornament": (0.78, 0.93, None, 0.08), "inlay": (0.85, 0.95, 1.05, 0.045)}
BACK = ("y160", "y170", "y190", "y200")


def frame_of(a, b):
    n = np.array([np.sin(a) * np.cos(b), np.sin(b), np.cos(a) * np.cos(b)])
    u = np.cross([0, 1, 0], n)
    u /= np.linalg.norm(u)
    return n, u, np.cross(n, u)


def fit_circle(views, cx):
    fit = [v for v in views if v["role"] == "fit"]
    contours = []
    for v in fit:
        cs, _ = cv2.findContours(v["mask"].astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
        pts = np.vstack([c[:, 0, :] for c in cs]).astype(np.float64)
        contours.append(pts[pts[:, 1] < 300])
    th = np.linspace(0, 2 * np.pi, 360, endpoint=False)

    def ellipse(p, psi):
        X, row, Z, a, b, R = p
        n, u, v = frame_of(a, b)
        P = np.array([X, 0, Z])[None] + R * (np.cos(th)[:, None] * u + np.sin(th)[:, None] * v)
        e = np.c_[cx + P[:, 0] * np.cos(psi) - P[:, 2] * np.sin(psi), row - P[:, 1]]
        return e[e[:, 1] < 300]

    def score(p, sigma):
        total = 0.0
        for v, pts in zip(fit, contours):
            e = ellipse(p, v["psi"])
            d = np.sqrt(((pts[:, None, :] - e[None, :, :]) ** 2).sum(-1)).min(1)
            total += np.exp(-d ** 2 / (2 * sigma ** 2)).sum() / len(pts)
        return total / len(fit)

    def run(p, steps, sigma, it):
        simplex = np.vstack([p] + [p + np.eye(6)[i] * s for i, s in enumerate(steps)])
        return minimize(lambda q: -score(q, sigma), p, method="Nelder-Mead",
                        options=dict(maxiter=it, xatol=0.05, fatol=1e-6, initial_simplex=simplex))

    r = run(np.array([0.0, 170.0, -35.0, 0.0, 0.0, 160.0]), [8, 8, 8, 0.08, 0.08, 8], 4.0, 300)
    r = run(r.x, [2, 2, 2, 0.02, 0.02, 2], 2.0, 300)
    X, row, Z, a, b, R = r.x
    return dict(X=X, row=row, Z=Z, yaw=a, tilt=b, R=R, score=-r.fun)


def unwrap(view, centre, row, n, u, v, R, cx):
    rho = np.linspace(0, 1.2, 240)
    theta = np.linspace(0, 2 * np.pi, 720, endpoint=False)
    P = centre[None, None] + R * rho[:, None, None] * (np.cos(theta)[None, :, None] * u + np.sin(theta)[None, :, None] * v)
    x = (cx + P[..., 0] * np.cos(view["psi"]) - P[..., 2] * np.sin(view["psi"])).astype(np.float32)
    y = (row - P[..., 1]).astype(np.float32)
    lab = cv2.cvtColor(cv2.remap(view["img"], x, y, cv2.INTER_LINEAR), cv2.COLOR_BGR2LAB).astype(np.float32)
    return rho, theta, (lab[..., 2] - 128) + 0.5 * (lab[..., 0] - 100)


def rays(golds, rho, theta):
    band = (rho > 0.64) & (rho < 0.76)
    keep = ~((np.degrees(theta) > 215) & (np.degrees(theta) < 325))  # behind the collar
    a = np.mean([g[band] for g in golds], axis=0).mean(0)[keep]
    a = a - a.mean()
    t = theta[keep]
    out = []
    for N in range(16, 41):
        coef = np.linalg.lstsq(np.c_[np.cos(N * t), np.sin(N * t)], a, rcond=None)[0]
        out.append((float(np.hypot(*coef)), N))
    out.sort(reverse=True)
    return out


def base_plane(photo, centre, row, n, u, v, R):
    ys, iz, ix = np.nonzero(photo[: int(row + 1.1 * R)])
    D = np.c_[ix - G, row - ys, iz - G].astype(np.float64) - centre
    s = D @ n
    ip = D - s[:, None] * n
    rho = np.linalg.norm(ip, axis=1) / R
    th = np.degrees(np.arctan2(ip @ v, ip @ u))
    clear = ((th > 75) & (th < 105)) | ((th > -35) & (th < 35)) | ((th > 145) | (th < -145))
    Q = D[clear & (rho > 0.83) & (rho < 0.97) & (np.abs(s) < 25)]
    for _ in range(3):
        m0 = Q.mean(0)
        nn = np.linalg.svd(Q - m0, full_matrices=False)[2][2]
        nn = nn * np.sign(nn[2])
        d = (Q - m0) @ nn
        mad = np.median(np.abs(d - np.median(d)))
        Q = Q[np.abs(d - np.median(d)) < 2.5 * mad + 3]
    d = (Q - Q.mean(0)) @ nn
    return nn, Q.mean(0) + centre, float(np.percentile(d, 95) - np.percentile(d, 5))


def ornament_tips(views, centre, row, a, R, cx):
    side, top = [], []
    for v in views:
        if v["role"] != "fit" or not (tp.angle_gap(v["psi"], 0) <= 31 or tp.angle_gap(v["psi"], np.pi) <= 31):
            continue
        xc = cx + centre[0] * np.cos(v["psi"]) - centre[2] * np.sin(v["psi"])
        rows = range(int(row) - 6, int(row) + 7)
        s = abs(np.cos(v["psi"] - a))
        side += [(xc - min(np.nonzero(v["mask"][y])[0].min() for y in rows)) / s,
                 (max(np.nonzero(v["mask"][y])[0].max() for y in rows) - xc) / s]
        col = int(round(xc))
        top.append(row - np.nonzero(v["mask"][:, col - 3:col + 4].any(1))[0].min())
    return float(np.median(side)) / R, float(np.median(top)) / R


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("workspace")
    ap.add_argument("base", help="output directory of scripts/turntable_photogrammetry.py")
    ap.add_argument("out", help="new directory")
    ap.add_argument("--model", help="the VRE-exported GLB placed in the base's report, to score in the halo region")
    ap.add_argument("--revision", type=int, default=2, help="project revision the halo edit applies to")
    a = ap.parse_args()
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=False)
    views = tp.load(a.workspace)
    base_report = json.load(open(pathlib.Path(a.base) / "report.json"))
    cx = base_report["axis_column_px"]
    photo = np.load(pathlib.Path(a.base) / "photo.npy")
    ids = [v["id"] for v in views]

    circle = fit_circle(views, cx)
    R = circle["R"]
    n0, u0, v0 = frame_of(circle["yaw"], circle["tilt"])
    c0 = np.array([circle["X"], 0.0, circle["Z"]])
    golds = []
    for vid in BACK:
        rho, theta, g = unwrap(views[ids.index(vid)], c0, circle["row"], n0, u0, v0, R, cx)
        golds.append(g)
    keep = ~((np.degrees(theta) > 215) & (np.degrees(theta) < 325))
    radial = np.mean([g[:, keep].mean(1) for g in golds], axis=0)
    orders = rays(golds, rho, theta)
    count = orders[0][1]

    n, point, T = base_plane(photo, c0, circle["row"], n0, u0, v0, R)
    yaw, tilt = float(np.arctan2(n[0], n[2])), float(np.arcsin(n[1]))
    n, u, v = frame_of(yaw, tilt)
    shift = float((point - c0) @ n)
    centre = c0 + shift * n
    row = circle["row"] - shift * n[1]
    centre[1] = 0.0
    side_tip, top_tip = ornament_tips(views, centre, row, yaw, R, cx)
    tip = round((side_tip + top_tip) / 2, 3)

    scale, bottom, foot = tp.frame(photo, 1.22526, -0.789)
    m = lambda px: round(float(px) * scale, 5)
    ring = lambda r0, r1, z0, z1: {"kind": "lathe", "segments": 160, "profile": [[m(r0 * R), m(z0)], [m(r1 * R), m(z0)], [m(r1 * R), m(z1)], [m(r0 * R), m(z1)]]}
    rhombus = lambda r_in, r_mid, r_out, h: [[0, m(r_in * R)], [m(h * R), m(r_mid * R)], [0, m(r_out * R)], [m(-h * R), m(r_mid * R)]]
    rim, thin = (-T / 2, T / 2), (-0.3 * T, 0.3 * T)
    orn = (RADII["ornament"][0], RADII["ornament"][1], tip, RADII["ornament"][3])
    ev = (f"Measured on the fit views of {a.workspace}: outer circle fitted to the silhouettes (radius {R:.1f} px); "
          f"plane (yaw {np.degrees(yaw):.2f}, tilt {np.degrees(tilt):.2f} degrees) and rim thickness {T:.1f} px fitted to the photogrammetry base's outer ring; "
          f"{count} rays from a periodogram of the unwrapped back views (next orders {orders[1][1]}, {orders[2][1]}); ring radii read on those views; "
          f"ornament tips at {tip} of the radius from the silhouettes; inner ring and ray thickness designed; {scale:.6f} m per px.")
    parts = [
        {"id": "halo", "name": "Halo", "position": [m(centre[0]), round(foot + (bottom - row) * scale, 5), m(centre[2])],
         "rotation": [round(-np.degrees(tilt), 3), round(np.degrees(yaw), 3), 0], "provenance": {"kind": "inferred", "evidence": ev}},
        {"id": "halo_outer", "name": "Halo outer ring", "parent": "halo", "material": "gold", "shape": ring(*RADII["outer"], *rim)},
        {"id": "halo_inner", "name": "Halo inner ring", "parent": "halo", "material": "gold", "shape": ring(*RADII["inner"], *thin)},
        {"id": "halo_rays", "name": f"{count} rays", "parent": "halo", "material": "gold", "position": [0, 0, m(thin[0])],
         "shape": {"kind": "radial", "count": count, "phase_degrees": 0, "motif": {"kind": "extrude", "depth": m(thin[1] - thin[0]), "profile": [
             [m(-RADII["ray_half_width_px"]), m(RADII["ray_base"] * R)], [m(RADII["ray_half_width_px"]), m(RADII["ray_base"] * R)], [0, m(RADII["ray_tip"] * R)]]}}},
        {"id": "halo_ornaments", "name": "Four ornaments", "parent": "halo", "material": "gold", "position": [0, 0, m(rim[0])],
         "shape": {"kind": "radial", "count": 4, "phase_degrees": 0, "motif": {"kind": "extrude", "depth": m(T), "profile": rhombus(*orn)}}},
        {"id": "halo_inlays", "name": "Four turquoise inlays", "parent": "halo", "material": "jade", "position": [0, 0, m(rim[0] - 1)],
         "shape": {"kind": "radial", "count": 4, "phase_degrees": 0, "motif": {"kind": "extrude", "depth": m(T + 2), "profile": rhombus(*RADII["inlay"])}}},
    ]
    mats = {"gold": {"color": [0.935, 0.635, 0.301], "metallic": 0.7, "roughness": 0.32, "smooth": True, "grain": 0.29},
            "jade": {"color": [0.05, 0.49, 0.544], "metallic": 0.25, "roughness": 0.39, "smooth": True, "grain": 0.17}}
    changes = [{"op": "material", "id": k, "material": x} for k, x in mats.items()] + [{"op": "put", "part": q} for q in parts]
    json.dump({"revision": a.revision, "label": "Add the measured halo", "changes": changes}, open(out / "halo_edit.json", "w"))

    # the same halo as voxels, and the base with its rough halo slab removed
    halo = np.zeros_like(photo)
    zone = np.zeros_like(photo)
    cc = np.arange(-G, G + 1)
    Xg, Zg = np.meshgrid(cc, cc, indexing="xy")
    period = 2 * np.pi / count
    for y in range(max(0, int(row - 1.25 * R)), min(photo.shape[0], int(row + 1.25 * R) + 1)):
        d = np.stack([Xg - centre[0], np.full(Xg.shape, row - y), Zg - centre[2]], -1).astype(np.float64)
        s = d @ n
        ip = d - s[..., None] * n
        px, py = ip @ u, ip @ v
        rr = np.hypot(px, py) / R
        th = np.arctan2(py, px)
        within = lambda z: (s >= z[0]) & (s <= z[1])
        occ = within(rim) & (rr >= RADII["outer"][0]) & (rr <= RADII["outer"][1])
        occ |= within(thin) & (rr >= RADII["inner"][0]) & (rr <= RADII["inner"][1])
        dth = (th - np.pi / 2 + period / 2) % period - period / 2
        frac = (RADII["ray_tip"] - rr) / (RADII["ray_tip"] - RADII["ray_base"])
        occ |= within(thin) & (rr >= RADII["ray_base"]) & (rr <= RADII["ray_tip"]) & (np.abs(np.sin(dth)) * rr * R <= RADII["ray_half_width_px"] * frac)
        dq = (th - np.pi / 2 + np.pi / 4) % (np.pi / 2) - np.pi / 4
        along, across = rr * np.cos(dq), np.abs(rr * np.sin(dq))
        lim = np.where(along < orn[1], orn[3] * (along - orn[0]) / (orn[1] - orn[0]), orn[3] * (orn[2] - along) / (orn[2] - orn[1]))
        occ |= within(rim) & (along >= orn[0]) & (along <= orn[2]) & (across <= lim)
        halo[y] = occ
        zone[y] = (np.abs(s) <= T / 2 + 3) & (rr >= 0.5) & (rr <= 1.2)
    rest = photo & ~zone
    combined = rest | halo
    edit, faces = tp.surface_edit(rest, "photo_base", "Photogrammetry base",
                                  "Photogrammetry base with the halo's slab removed between 0.5 and 1.2 of its radius; the measured halo parts replace it.",
                                  scale, bottom, foot)
    edit["revision"] = a.revision + 1
    edit["label"] = "Remove the base's rough halo"
    edit["changes"] = [ch for ch in edit["changes"] if ch["op"] != "upgrade"]
    json.dump(edit, open(out / "base_without_halo_edit.json", "w"))

    # held-out scores in the halo's image region
    h, w = photo.shape[0], views[0]["mask"].shape[1]
    ring_th = np.linspace(0, 2 * np.pi, 720)

    def region(psi):
        mk = np.zeros((h, w), np.uint8)
        for side in (-T / 2 - 3, T / 2 + 3):
            for r, val in ((1.2, 1), (0.5, 0)):
                P = centre + side * n + r * R * (np.cos(ring_th)[:, None] * u + np.sin(ring_th)[:, None] * v)
                cv2.fillPoly(mk, [np.round(np.c_[cx + P[:, 0] * np.cos(psi) - P[:, 2] * np.sin(psi), row - P[:, 1]]).astype(np.int32)], val)
        mk = cv2.dilate(mk, np.ones((11, 11), np.uint8)).astype(bool)
        mk[300:] = False
        return mk

    placed = None
    if a.model and "model" in base_report:
        import trimesh
        mesh = trimesh.load(a.model, force="mesh")
        if len(mesh.faces) > 40000:
            mesh = mesh.simplify_quadric_decimation(face_count=40000)
        sc, tx, ty, tz, yw = base_report["model"]["params"]
        V = mesh.vertices
        X = V[:, 0] * np.cos(yw) + V[:, 2] * np.sin(yw)
        Z = -V[:, 0] * np.sin(yw) + V[:, 2] * np.cos(yw)
        placed = (np.c_[sc * X + tx, sc * V[:, 1] + ty, sc * Z + tz], mesh.faces)

    def hand(psi):
        P, F = placed
        x = cx + P[:, 0] * np.cos(psi) - P[:, 2] * np.sin(psi)
        y = (h - 1) - P[:, 1]
        mk = np.zeros((h, w), np.uint8)
        cv2.fillPoly(mk, list(np.round(np.stack([x[F], y[F]], -1) * 4).astype(np.int32)), 1, shift=2)
        return mk.astype(bool)

    fitidx = [k for k, x in enumerate(views) if x["role"] == "fit"]
    rows = []
    for k, view in enumerate(views):
        if view["role"] != "holdout":
            continue
        reg = region(view["psi"])
        truth = view["mask"] & reg
        r = {"view": view["id"]}
        sils = [("base", tp.silhouette(photo, view["psi"], cx, w)), ("base_with_halo", tp.silhouette(combined, view["psi"], cx, w))]
        if placed:
            sils.append(("hand_made", hand(view["psi"])))
        for name, sil in sils:
            sil = sil & reg
            r[f"{name}_iou"] = round(float((sil & truth).sum() / (sil | truth).sum()), 3)
        src = [j for j in fitidx if tp.angle_gap(views[j]["psi"], view["psi"]) <= 30.5]
        for name, o in (("base", photo), ("base_with_halo", combined)):
            pred, cnt = tp.predict(o, views, k, cx, src)
            r[f"{name}_ncc"] = tp.score_prediction(pred, cnt * reg, dict(view, mask=view["mask"] & reg))["ncc"]
        rows.append(r)
        print(json.dumps(r), flush=True)
    mean = {key: round(float(np.mean([r[key] for r in rows])), 3) for key in rows[0] if key != "view"}
    report = {"circle": {k: round(float(x), 4) for k, x in circle.items()}, "rays": count,
              "ray_orders": [{"order": N, "amplitude": round(amp, 2)} for amp, N in orders[:4]],
              "plane": {"yaw_deg": round(np.degrees(yaw), 2), "tilt_deg": round(np.degrees(tilt), 2), "shift_px": round(shift, 2)},
              "rim_thickness_px": round(T, 1), "ornament_tip_r": {"side": round(side_tip, 3), "top": round(top_tip, 3)},
              "radii_r": RADII, "radial_profile": {f"{r_:.2f}": round(float(x), 1) for r_, x in zip(rho[::6], radial[::6])},
              "metres_per_px": round(scale, 6), "base_triangles_without_halo": faces,
              "holdout_halo_region": {"mean": mean, "views": rows}}
    json.dump(report, open(out / "report.json", "w"), indent=1)
    print("mean", json.dumps(mean))


if __name__ == "__main__":
    main()
