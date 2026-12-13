//! A visual hull: the voxels of the subject's bounding box whose centres
//! fall inside the approved silhouette of every view, under the fitted
//! parallel cameras.
//!
//! A hull bounds the subject from outside. It cannot show a recess no
//! silhouette reveals, so the result is labelled inferred, with the views it
//! came from, and every view reports what it alone carved away.
use crate::cameras::{self, Fitted, Grouping};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use vre_core::views::{View, Workspace};
use vre_core::{Error, Result};

/// Arguments of `visual_hull`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Views to intersect, 2 to 512, each with a camera hypothesis and an
    /// approved silhouette. Default: every `fit` view that has both.
    #[serde(default)]
    pub views: Vec<String>,
    /// How views share scales, as in `fit_cameras`. Default `view`: sheets
    /// are often not drawn at one scale.
    #[serde(default = "per_view")]
    pub scale: Grouping,
    /// Voxels along the subject's largest side, 16 to 128. Default 48.
    #[serde(default = "resolution")]
    #[schemars(range(min = 16, max = 128))]
    pub resolution: u16,
    /// The largest side in metres, an assumption until a dimension is
    /// supplied. 0.001 to 1000. Default 1.
    #[serde(default = "metre")]
    #[schemars(range(min = 0.001, max = 1000.0))]
    pub unit_m: f64,
    /// The ID of the proposed part. Default `visual_hull`.
    #[serde(default = "part")]
    pub part: String,
    /// `summary`: the measurements. `full`: also the proposed part and the
    /// changes that add it, which can be large.
    #[serde(default)]
    pub detail: crate::tools::query::Detail,
}

fn per_view() -> Grouping {
    Grouping::View
}
fn resolution() -> u16 {
    48
}
fn metre() -> f64 {
    1.0
}
fn part() -> String {
    "visual_hull".into()
}

/// A view's silhouette as a bitmap over its window.
struct Stencil {
    window: [u32; 4],
    inside: Vec<bool>,
}

impl Stencil {
    /// Even-odd fill of all loops at pixel centres, so holes stay open.
    fn new(view: &View) -> Result<Self> {
        let outline = view.silhouette.as_ref().ok_or_else(|| {
            Error::precondition("this view has no approved silhouette")
                .with_target(&view.id)
                .with_hint("measure it with view_mask and store it with views_edit")
        })?;
        let [l, t, r, b] = view.window_px;
        let (w, h) = (r - l, b - t);
        let mut inside = vec![false; (w * h) as usize];
        let loops: Vec<&Vec<[f64; 2]>> = outline.outer.iter().chain(&outline.holes).collect();
        for y in 0..h {
            let sy = f64::from(t + y) + 0.5;
            let mut crossings = Vec::new();
            for points in &loops {
                for k in 0..points.len() {
                    let (a, c) = (points[k], points[(k + 1) % points.len()]);
                    if (a[1] <= sy) != (c[1] <= sy) {
                        crossings.push(a[0] + (sy - a[1]) / (c[1] - a[1]) * (c[0] - a[0]));
                    }
                }
            }
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.chunks_exact(2) {
                let from = (pair[0] - f64::from(l) - 0.5).ceil().max(0.) as u32;
                let to = (pair[1] - f64::from(l) - 0.5).floor().min(f64::from(w) - 1.);
                if to < 0. {
                    continue;
                }
                for x in from..=(to as u32) {
                    inside[(y * w + x) as usize] = true;
                }
            }
        }
        Ok(Self {
            window: view.window_px,
            inside,
        })
    }

    fn contains(&self, p: [f64; 2]) -> bool {
        let [l, t, r, b] = self.window;
        let (x, y) = (p[0].floor(), p[1].floor());
        if x < f64::from(l) || y < f64::from(t) || x >= f64::from(r) || y >= f64::from(b) {
            return false;
        }
        self.inside[((y as u32 - t) * (r - l) + (x as u32 - l)) as usize]
    }
}

/// The carved grid and what each view contributed.
pub struct Hull {
    /// Cells along X, Y and Z.
    pub cells: [usize; 3],
    /// The size of one cell, in relative units.
    pub voxel: f64,
    /// The box's sides in relative units, the largest 1.
    pub sides: [f64; 3],
    pub occupied: Vec<bool>,
    /// For each view, the voxels inside every other view but outside it.
    pub alone: Vec<usize>,
    /// When nothing remains: views without which something would.
    pub conflicts: Vec<(String, usize)>,
    pub cameras: Vec<Fitted>,
}

impl Hull {
    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.cells[1] + y) * self.cells[0] + x
    }

    fn filled(&self, x: i64, y: i64, z: i64) -> bool {
        let [nx, ny, nz] = self.cells.map(|c| c as i64);
        x >= 0
            && y >= 0
            && z >= 0
            && x < nx
            && y < ny
            && z < nz
            && self.occupied[self.index(x as usize, y as usize, z as usize)]
    }

    /// The centre of a cell in the box's frame, relative units.
    fn centre(&self, x: usize, y: usize, z: usize) -> [f64; 3] {
        [
            -self.sides[0] / 2. + (x as f64 + 0.5) * self.voxel,
            -self.sides[1] / 2. + (y as f64 + 0.5) * self.voxel,
            -self.sides[2] / 2. + (z as f64 + 0.5) * self.voxel,
        ]
    }

    /// Boundary faces merged into rectangles, as triangles in metres: the
    /// largest side measures `unit_m` and the hull rests on y = 0.
    pub fn mesh(&self, unit_m: f64) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<[u32; 3]> = Vec::new();
        let corner = |p: [f64; 3]| -> [f32; 3] {
            [
                ((p[0] * self.voxel - self.sides[0] / 2.) * unit_m) as f32,
                (p[1] * self.voxel * unit_m) as f32,
                ((p[2] * self.voxel - self.sides[2] / 2.) * unit_m) as f32,
            ]
        };
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for sign in [-1i64, 1] {
                for slice in 0..self.cells[axis] {
                    let (nu, nv) = (self.cells[u], self.cells[v]);
                    let mut mask = vec![false; nu * nv];
                    for j in 0..nv {
                        for i in 0..nu {
                            let mut at = [0i64; 3];
                            at[axis] = slice as i64;
                            at[u] = i as i64;
                            at[v] = j as i64;
                            let mut next = at;
                            next[axis] += sign;
                            mask[j * nu + i] = self.filled(at[0], at[1], at[2])
                                && !self.filled(next[0], next[1], next[2]);
                        }
                    }
                    // Merge set cells into rectangles, rows first.
                    for j in 0..nv {
                        let mut i = 0;
                        while i < nu {
                            if !mask[j * nu + i] {
                                i += 1;
                                continue;
                            }
                            let mut width = 1;
                            while i + width < nu && mask[j * nu + i + width] {
                                width += 1;
                            }
                            let mut height = 1;
                            'grow: while j + height < nv {
                                for k in 0..width {
                                    if !mask[(j + height) * nu + i + k] {
                                        break 'grow;
                                    }
                                }
                                height += 1;
                            }
                            for row in j..j + height {
                                for k in 0..width {
                                    mask[row * nu + i + k] = false;
                                }
                            }
                            let plane = slice as f64 + if sign > 0 { 1. } else { 0. };
                            let point = |a: f64, b: f64| {
                                let mut p = [0.; 3];
                                p[axis] = plane;
                                p[u] = a;
                                p[v] = b;
                                corner(p)
                            };
                            let (a0, a1) = (i as f64, (i + width) as f64);
                            let (b0, b1) = (j as f64, (j + height) as f64);
                            let quad = [point(a0, b0), point(a1, b0), point(a1, b1), point(a0, b1)];
                            let base = positions.len() as u32;
                            positions.extend(quad);
                            // (u, v, axis) is right-handed: u × v points along +axis.
                            if sign > 0 {
                                indices.push([base, base + 1, base + 2]);
                                indices.push([base, base + 2, base + 3]);
                            } else {
                                indices.push([base, base + 2, base + 1]);
                                indices.push([base, base + 3, base + 2]);
                            }
                            i += width;
                        }
                    }
                }
            }
        }
        (positions, indices)
    }
}

/// Carve the subject's box with every view's silhouette.
pub fn carve(
    views: &[&View],
    solution: &cameras::Solution,
    resolution: u16,
) -> Result<Hull> {
    if !(16..=128).contains(&resolution) {
        return Err(Error::range("resolution must be 16 to 128").with_target("resolution"));
    }
    let sides = solution.sides.map(|s| s.unwrap_or(1.0));
    let voxel = 1.0 / f64::from(resolution);
    let cells = sides.map(|s| ((s / voxel).round() as usize).max(1));
    let stencils: Vec<Stencil> = views.iter().map(|v| Stencil::new(v)).collect::<Result<_>>()?;
    let total = cells[0] * cells[1] * cells[2];
    let mut hull = Hull {
        cells,
        voxel,
        sides: [cells[0] as f64 * voxel, cells[1] as f64 * voxel, cells[2] as f64 * voxel],
        occupied: vec![false; total],
        alone: vec![0; views.len()],
        conflicts: Vec::new(),
        cameras: solution.cameras.clone(),
    };
    let mut misses_one = vec![0usize; views.len()];
    for z in 0..cells[2] {
        for y in 0..cells[1] {
            for x in 0..cells[0] {
                let p = hull.centre(x, y, z);
                let mut outside = Vec::new();
                for (k, (stencil, camera)) in stencils.iter().zip(&solution.cameras).enumerate() {
                    if !stencil.contains(camera.project(p)) {
                        outside.push(k);
                        if outside.len() > 1 {
                            break;
                        }
                    }
                }
                match outside.as_slice() {
                    [] => {
                        let i = hull.index(x, y, z);
                        hull.occupied[i] = true;
                    }
                    [only] => misses_one[*only] += 1,
                    _ => {}
                }
            }
        }
    }
    hull.alone = misses_one;
    if !hull.occupied.contains(&true) {
        // Without which view would anything remain?
        hull.conflicts = views
            .iter()
            .zip(&hull.alone)
            .filter(|(_, &count)| count > 0)
            .map(|(v, &count)| (v.id.clone(), count))
            .collect();
        hull.conflicts.sort_by(|a, b| b.1.cmp(&a.1));
    }
    Ok(hull)
}

/// Fit the cameras, carve the hull and report it, with the proposed part
/// in `full` detail.
pub fn report(workspace: &Workspace, revision: u64, request: &Request) -> Result<Value> {
    if !(0.001..=1000.0).contains(&request.unit_m) {
        return Err(Error::range("unit_m must be 0.001 to 1000").with_target("unit_m"));
    }
    crate::vre_identifier(&request.part).map_err(|e| e.with_target("part"))?;
    let fit = cameras::Fit {
        views: if request.views.is_empty() {
            workspace
                .views
                .iter()
                .filter(|v| {
                    v.role == vre_core::views::Role::Fit
                        && v.camera.is_some()
                        && v.silhouette.is_some()
                })
                .map(|v| v.id.clone())
                .collect()
        } else {
            request.views.clone()
        },
        scale: request.scale,
        tolerance: 0.2,
    };
    let observations = cameras::observations(workspace, &fit, |view| {
        Err(Error::precondition("this view has no approved silhouette")
            .with_target(&view.id)
            .with_hint("measure it with view_mask and store it with views_edit"))
    })?;
    let solution = cameras::solve(&observations, fit.tolerance)?;
    let views: Vec<&View> = observations
        .iter()
        .map(|o| workspace.view(&o.id))
        .collect::<Result<_>>()?;
    let hull = carve(&views, &solution, request.resolution)?;
    let occupied = hull.occupied.iter().filter(|&&o| o).count();
    let box_cells = hull.occupied.len();
    let voxel_m = hull.voxel * request.unit_m;
    // Do the views look along three independent directions?
    let eyes: Vec<[f64; 3]> = hull.cameras.iter().map(Fitted::eye).collect();
    let mut spanning = false;
    for i in 0..eyes.len() {
        for j in i + 1..eyes.len() {
            for k in j + 1..eyes.len() {
                let (a, b, c) = (eyes[i], eyes[j], eyes[k]);
                let det = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);
                spanning |= det.abs() > 0.1;
            }
        }
    }
    let per_view: Vec<Value> = views
        .iter()
        .zip(&hull.alone)
        .map(|(v, &alone)| {
            json!({"id": v.id, "carved_alone": alone,
                "carved_alone_share": alone as f64 / box_cells as f64})
        })
        .collect();
    let mut data = json!({
        "revision": revision,
        "views": per_view,
        "grid": {"cells": hull.cells, "voxel_m": voxel_m, "resolution": request.resolution},
        "subject_m": hull.sides.map(|s| s * request.unit_m),
        "occupied": occupied,
        "volume_m3": occupied as f64 * voxel_m.powi(3),
        "fill": occupied as f64 / box_cells as f64,
        "conflicts": hull.conflicts.iter().map(|(id, n)| json!({"view": id, "would_keep": n})).collect::<Vec<_>>(),
        "spanning": spanning,
        "assumptions": {
            "projection": "parallel",
            "scale": request.scale,
            "unit_m": request.unit_m,
            "unit": "the largest side measures unit_m: an assumption until a dimension is supplied",
        },
        "note": "A visual hull bounds the subject from outside. Recesses that no silhouette shows remain filled; held-out views are not used.",
    });
    if !spanning {
        data["warning"] = json!("the views look along fewer than three independent directions: the hull is a prism along the missing one");
    }
    if occupied == 0 {
        data["warning"] = json!("the silhouettes have no common volume: see conflicts for the views without which some would remain");
    }
    if request.detail == crate::tools::query::Detail::Full && occupied > 0 {
        let (positions, indices) = hull.mesh(request.unit_m);
        if indices.len() > 150_000 {
            return Err(Error::limit("the hull needs more than 150,000 triangles; lower the resolution")
                .with_target("resolution"));
        }
        let ids: Vec<&str> = views.iter().map(|v| v.id.as_str()).collect();
        let evidence = format!(
            "Visual hull of views {} of workspace {} at revision {revision}, parallel cameras with a scale per {}, largest side assumed {} m.",
            ids.join(", "),
            workspace.id,
            if request.scale == Grouping::View { "view" } else { "source" },
            request.unit_m
        );
        let mut evidence: String = evidence.chars().take(512).collect();
        evidence.shrink_to_fit();
        let part = json!({
            "id": request.part, "name": "Visual hull", "role": "visual hull",
            "provenance": {"kind": "inferred", "evidence": evidence},
            "shape": {"kind": "surface", "positions": positions, "indices": indices},
        });
        data["triangles"] = json!(indices.len());
        data["changes"] = json!([
            {"op": "upgrade", "version": 4},
            {"op": "put", "part": part},
        ]);
    }
    Ok(data)
}

#[cfg(test)]
mod tests;
