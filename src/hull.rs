//! A visual hull: the voxels of the subject's bounding box whose centres
//! fall inside the approved silhouette of every view, under the fitted
//! parallel cameras.
//!
//! Finite sampling approximates the outer envelope. It cannot show a recess no
//! silhouette reveals, so the result is labelled inferred, with the views it
//! came from, and every view reports what it alone carved away.
use crate::cameras::{self, Fitted, Grouping};
use crate::tools::query::{Detail, MAX_LIMIT};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use vre_core::views::{Role, View, Visibility, Workspace};
use vre_core::{Control, Error, Result};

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
    /// Summary, parts (page of views), or full (all views and VCL changes).
    #[serde(default)]
    pub detail: Detail,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "page_size")]
    pub limit: usize,
}

fn page_size() -> usize {
    25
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
    fn new(view: &View, control: &Control) -> Result<Self> {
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
            if y % 64 == 0 {
                control.check()?;
            }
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
            for pair in crossings.as_chunks::<2>().0 {
                let from = (pair[0] - f64::from(l) - 0.5).ceil().max(0.) as u32;
                let end = (pair[1] - f64::from(l) - 0.5)
                    .ceil()
                    .clamp(0., f64::from(w)) as u32;
                for x in from..end {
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
    /// Number of supporting silhouettes per cell, x fastest.
    pub support: Vec<u16>,
    /// For each view, the voxels inside every other view but outside it.
    pub alone: Vec<usize>,
    /// When nothing remains: views without which something would.
    pub conflicts: Vec<(String, usize)>,
    pub cameras: Vec<Fitted>,
    pub inconsistent: Vec<String>,
    /// Half-open cell bounds of the surviving volume, if any.
    pub bounds: Option<[[usize; 3]; 2]>,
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
    pub fn mesh(&self, unit_m: f64, control: &Control) -> Result<vre_core::Mesh> {
        if !(0.001..=1000.).contains(&unit_m) {
            return Err(Error::range("invalid hull scale").with_target("unit_m"));
        }
        let mut rectangles = Vec::new();
        let mut vertices = HashMap::new();
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<[u32; 3]> = Vec::new();
        let bottom = self
            .bounds
            .ok_or_else(|| Error::precondition("empty hull has no surface"))?[0][1];
        let corner = |p: [f64; 3]| -> [f32; 3] {
            [
                ((p[0] * self.voxel - self.sides[0] / 2.) * unit_m) as f32,
                ((p[1] - bottom as f64) * self.voxel * unit_m) as f32,
                ((p[2] * self.voxel - self.sides[2] / 2.) * unit_m) as f32,
            ]
        };
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for sign in [-1i64, 1] {
                for slice in 0..self.cells[axis] {
                    control.check()?;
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
                            if rectangles.len() >= 75_000 {
                                return Err(mesh_limit());
                            }
                            let point = |a: usize, b: usize| {
                                let mut p = [0; 3];
                                p[axis] = slice + usize::from(sign > 0);
                                p[u] = a;
                                p[v] = b;
                                p
                            };
                            let mut quad = [
                                point(i, j),
                                point(i + width, j),
                                point(i + width, j + height),
                                point(i, j + height),
                            ];
                            if sign < 0 {
                                quad.reverse();
                            }
                            for p in quad {
                                vertices.entry(p).or_insert_with(|| {
                                    positions.push(corner(p.map(|x| x as f64)));
                                    (positions.len() - 1) as u32
                                });
                            }
                            rectangles.push(quad);
                            i += width;
                        }
                    }
                }
            }
        }
        // Neighbours may end partway along a merged edge. Include every such
        // corner on both sides so that an L-shaped step leaves no open seam.
        let mut ring = Vec::new();
        for quad in rectangles {
            control.check()?;
            ring.clear();
            for i in 0..4 {
                let (a, b) = (quad[i], quad[(i + 1) % 4]);
                let delta: [i32; 3] = std::array::from_fn(|j| b[j] as i32 - a[j] as i32);
                let length = delta.iter().map(|x| x.abs()).max().unwrap();
                for t in 0..length {
                    let p: [usize; 3] =
                        std::array::from_fn(|j| (a[j] as i32 + t * delta[j].signum()) as usize);
                    if let Some(&v) = vertices.get(&p) {
                        ring.push(v);
                    }
                }
            }
            if let &[a, b, c, d] = ring.as_slice() {
                indices.extend([[a, b, c], [a, c, d]]);
            } else {
                let mid = std::array::from_fn(|j| (quad[0][j] + quad[2][j]) as f64 * 0.5);
                let centre = positions.len() as u32;
                positions.push(corner(mid));
                for i in 0..ring.len() {
                    indices.push([centre, ring[i], ring[(i + 1) % ring.len()]]);
                }
            }
            if indices.len() > 150_000 {
                return Err(mesh_limit());
            }
        }
        Ok(vre_core::Mesh { positions, indices })
    }
}

fn mesh_limit() -> Error {
    Error::limit("hull exceeds 150000 triangles, lower the resolution").with_target("resolution")
}

/// Build a grid from validated complete views, streaming one stencil at a time.
fn carve(
    views: &[&View],
    solution: &cameras::Solution,
    request: &Request,
    control: &Control,
) -> Result<Hull> {
    let sides = solution.sides.map(|s| s.unwrap_or(1.0));
    let voxel = 1.0 / f64::from(request.resolution);
    let cells = sides.map(|s| ((s / voxel).round() as usize).max(1));
    let total = cells.iter().product::<usize>();
    if total * views.len() > 128 * 1024 * 1024 {
        return Err(
            Error::limit("too many projections, lower the resolution").with_target("resolution")
        );
    }
    let mut hull = Hull {
        cells,
        voxel,
        sides: cells.map(|c| c as f64 * voxel),
        occupied: vec![false; total],
        support: vec![0; total],
        alone: vec![0; views.len()],
        conflicts: Vec::new(),
        cameras: solution.cameras.clone(),
        inconsistent: solution.inconsistent.clone(),
        bounds: None,
    };
    let steps = views.len() as u64 + u64::from(request.detail == Detail::Full);
    let mut missed = vec![0u16; total];
    for (k, (view, camera)) in views.iter().zip(&solution.cameras).enumerate() {
        control.step("project silhouettes", k as u64, Some(steps))?;
        let stencil = Stencil::new(view, control)?;
        let project = camera.projector();
        for z in 0..cells[2] {
            control.check()?;
            for y in 0..cells[1] {
                for x in 0..cells[0] {
                    let i = hull.index(x, y, z);
                    let p = hull.centre(x, y, z);
                    if stencil.contains(project(p)) {
                        hull.support[i] += 1;
                    } else {
                        missed[i] = k as u16;
                    }
                }
            }
        }
    }
    control.step("project silhouettes", views.len() as u64, Some(steps))?;
    for (i, &n) in hull.support.iter().enumerate() {
        if n as usize == views.len() {
            hull.occupied[i] = true;
            let xyz = [
                i % cells[0],
                (i / cells[0]) % cells[1],
                i / (cells[0] * cells[1]),
            ];
            let [lo, hi] = hull.bounds.get_or_insert([cells, [0; 3]]);
            for axis in 0..3 {
                lo[axis] = lo[axis].min(xyz[axis]);
                hi[axis] = hi[axis].max(xyz[axis] + 1);
            }
        }
        if n as usize + 1 == views.len() {
            hull.alone[missed[i] as usize] += 1;
        }
    }
    if !hull.occupied.contains(&true) {
        // Without which view would anything remain?
        hull.conflicts = views
            .iter()
            .zip(&hull.alone)
            .filter(|(_, count)| **count > 0)
            .map(|(v, &count)| (v.id.clone(), count))
            .collect();
        hull.conflicts.sort_by_key(|a| std::cmp::Reverse(a.1));
    }
    Ok(hull)
}

pub(crate) fn selected(workspace: &Workspace, request: &Request) -> Result<Vec<String>> {
    let ids = if request.views.is_empty() {
        workspace
            .views
            .iter()
            .filter(|v| {
                v.role == Role::Fit
                    && v.visibility == Visibility::Complete
                    && v.camera.is_some()
                    && v.silhouette.is_some()
            })
            .map(|v| v.id.clone())
            .collect::<Vec<_>>()
    } else {
        request.views.clone()
    };
    if !(2..=vre_core::views::MAX_VIEWS).contains(&ids.len()) {
        return Err(Error::precondition(
            "need 2 to 512 complete fit views with approved silhouettes and camera hypotheses",
        )
        .with_target("views"));
    }
    Ok(ids)
}

/// Fit complete approved observations. Partial silhouettes cannot safely
/// remove volume behind an occluder, so omit them from automatic selection.
pub fn reconstruct(workspace: &Workspace, request: &Request, control: &Control) -> Result<Hull> {
    control.check()?;
    workspace.validate()?;
    if !(16..=128).contains(&request.resolution) {
        return Err(Error::range("resolution must be 16 to 128").with_target("resolution"));
    }
    let ids = selected(workspace, request)?;
    let mut pixels = 0u64;
    let mut work = 0u64;
    for id in &ids {
        let v = workspace.view(id)?;
        if v.visibility != Visibility::Complete || v.role != Role::Fit {
            return Err(
                Error::precondition("only complete fit views can carve the hull").with_target(id),
            );
        }
        let area = u64::from(v.width()) * u64::from(v.height());
        pixels += area;
        let points = v
            .silhouette
            .iter()
            .flat_map(|s| s.outer.iter().chain(&s.holes))
            .map(Vec::len)
            .sum::<usize>();
        work += u64::from(v.height()) * points as u64;
        if area > 64 * 1024 * 1024 || pixels > 256 * 1024 * 1024 || work > 256 * 1024 * 1024 {
            return Err(Error::limit("silhouette raster budget exceeded").with_target(id));
        }
    }
    let fit = cameras::Fit {
        views: ids,
        scale: request.scale,
        tolerance: 0.03,
        track_px: Default::default(),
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
    carve(&views, &solution, request, control)
}

/// Measure the reconstruction. Only full detail includes a proposed edit.
pub fn report(workspace: &Workspace, request: &Request, control: &Control) -> Result<Value> {
    let revision = workspace.revision;
    if !(0.001..=1000.0).contains(&request.unit_m) {
        return Err(Error::range("unit_m must be 0.001 to 1000").with_target("unit_m"));
    }
    if !(1..=MAX_LIMIT).contains(&request.limit) {
        return Err(Error::range("limit must be 1..=200").with_target("limit"));
    }
    vre_core::identifier(&request.part).map_err(|e| e.with_target("part"))?;
    let hull = reconstruct(workspace, request, control)?;
    let views = &hull.cameras;
    let occupied = hull.occupied.iter().filter(|&&o| o).count();
    let box_cells = hull.occupied.len();
    let voxel_m = hull.voxel * request.unit_m;
    // Do the views look along three independent directions?
    let eyes: Vec<[f64; 3]> = hull.cameras.iter().map(Fitted::eye).collect();
    let mut spanning = false;
    'span: for i in 0..eyes.len() {
        control.check()?;
        for j in i + 1..eyes.len() {
            for k in j + 1..eyes.len() {
                let (a, b, c) = (eyes[i], eyes[j], eyes[k]);
                let det = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);
                if det.abs() > 0.1 {
                    spanning = true;
                    break 'span;
                }
            }
        }
    }
    let per_view: Vec<Value> = views
        .iter()
        .zip(&hull.alone)
        .map(|(v, &alone)| {
            json!({"id": v.id, "consistent":!hull.inconsistent.contains(&v.id),"carved_alone": alone,
                "carved_alone_share": alone as f64 / box_cells as f64})
        })
        .collect();
    let (offset, limit) = match request.detail {
        Detail::Summary => (0, 25),
        Detail::Parts => (request.offset, request.limit),
        Detail::Full => (0, views.len()),
    };
    let dimensions = hull
        .bounds
        .map(|[lo, hi]| std::array::from_fn::<_, 3, _>(|i| (hi[i] - lo[i]) as f64 * voxel_m));
    let mut data = json!({
        "revision": revision,
        "workspace":workspace.id,
        "view_count":views.len(),
        "views":per_view.into_iter().skip(offset).take(limit).collect::<Vec<_>>(),
        "next_offset":(offset.saturating_add(limit)<views.len()).then_some(offset.saturating_add(limit)),
        "conflict_count":hull.conflicts.len(),
        "grid": {"cells": hull.cells, "size_m":hull.sides.map(|s|s*request.unit_m),"occupied_bounds":hull.bounds, "voxel_m": voxel_m, "resolution": request.resolution},
        "subject_m": dimensions,
        "inconsistent_count":hull.inconsistent.len(),
        "occupied": occupied,
        "volume_m3": occupied as f64 * voxel_m.powi(3),
        "fill": occupied as f64 / box_cells as f64,
        "conflicts": hull.conflicts.iter().take(if request.detail==Detail::Full{views.len()}else{25}).map(|(id, n)| json!({"view": id, "would_keep": n})).collect::<Vec<_>>(),
        "spanning": spanning,
        "assumptions": {
            "projection": "parallel",
            "scale": request.scale,
            "unit_m": request.unit_m,
            "unit": "the largest side measures unit_m: an assumption until a dimension is supplied",
        },
        "note": "Voxel centres approximate the envelope. Fine details may disappear. Hidden recesses stay filled. Only complete fit views contribute.",
    });
    if !spanning {
        data["warning"] = json!(
            "fewer than three independent view directions, unobserved box sides default to unit_m"
        );
    }
    if occupied == 0 {
        data["warning"] = json!(
            "no common voxel centres at this resolution. Conflicts list single views whose removal restores cells at fixed cameras"
        );
    }
    if request.detail == Detail::Full && occupied > 0 {
        let steps = views.len() as u64 + 1;
        let vre_core::Mesh { positions, indices } = hull.mesh(request.unit_m, control)?;
        let ids: Vec<&str> = views.iter().map(|v| v.id.as_str()).collect();
        let label = ids.join(", ");
        let label = if label.len() > 240 {
            format!(
                "{} views, ID list SHA-256 {}",
                ids.len(),
                crate::reference::sha256(label.as_bytes())
            )
        } else {
            label
        };
        let evidence = format!(
            "Visual hull of {} at revision {revision}, resolution {}, parallel cameras with scale per {}, largest side assumed {} m. Views: {label}.",
            workspace.id,
            request.resolution,
            if request.scale == Grouping::View {
                "view"
            } else {
                "source"
            },
            request.unit_m
        );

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
        control.step("mesh hull", steps, Some(steps))?;
    }
    control.check()?;
    Ok(data)
}

#[cfg(test)]
mod tests;
