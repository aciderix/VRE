//! How closely the project resembles its approved reference views. Each view
//! is rendered in its own source pixels under the fitted parallel cameras,
//! then compared in silhouette, outline, interior edges and the placement
//! and size of every part whose edges show.
//!
//! The comparison is read-only. It measures image agreement under camera
//! hypotheses, not hidden geometry, materials or physical scale.
mod align;
pub mod depth;
mod evaluate;
pub(crate) use evaluate::digest;
mod field;
mod matching;
pub mod microscope;
pub use evaluate::{Evaluation, Pose, evaluate};
mod propose;
mod sheet;
#[cfg(test)]
mod tests;

use crate::Edit;
use crate::cameras::{self, Fitted, Grouping};
use crate::features::edges::{Edge, Field};
use crate::render::{self, Camera, Mode};
use crate::tools::query::{Detail, MAX_LIMIT};
use crate::views::Raster;
use align::{Fit2, Seen, Target};
use field::{Oriented, Signed};
use glam::DVec2 as V;
use propose::PartMove;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use vre_core::views::{Role, View, Visibility, Workspace};
use vre_core::{Control, Error, Project, Result, Scene};

/// Views one comparison may render.
pub const MAX_VIEWS: usize = 16;

/// Arguments of `compare_views`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Complete fit views with cameras and approved outlines, 2 to 16.
    /// Default: all of them, if at most 16.
    #[serde(default)]
    pub views: Vec<String>,
    /// As in fit_cameras.
    #[serde(default = "per_view")]
    pub scale: Grouping,
    /// Default: centred on the model's bounds, sized to fit the box.
    #[serde(default)]
    pub frame: Option<Placement>,
    /// Landmark to the expanded part whose centre it marks, up to 32.
    #[serde(default)]
    pub anchors: BTreeMap<String, String>,
    /// Expanded part IDs to align, up to 64. Default: all with visible edges.
    #[serde(default)]
    pub parts: Vec<String>,
    /// Minimum edge contrast in both images.
    #[serde(default = "contrast")]
    #[schemars(range(min = 1, max = 255))]
    pub contrast: u8,
    /// Agreement distance in source pixels.
    #[serde(default = "tolerance")]
    #[schemars(range(min = 0.5, max = 8.0))]
    pub tolerance_px: f64,
    /// Largest part shift searched, in source pixels.
    #[serde(default = "search")]
    #[schemars(range(min = 2.0, max = 32.0))]
    pub search_px: f64,
    /// Longest rendered side per view.
    #[serde(default = "max_px")]
    #[schemars(range(min = 64, max = 1024))]
    pub max_px: u32,
    /// Longest side of a sheet panel.
    #[serde(default = "panel_px")]
    #[schemars(range(min = 96, max = 512))]
    pub panel_px: u32,
    /// Also pair the lines, ovals and parallel runs of each view with its render.
    #[serde(default)]
    pub match_features: bool,
    /// Measure this revision-bound edit instead.
    #[serde(default)]
    pub preview: Option<Edit>,
    /// Summary: totals, views and 12 parts. Parts: a page. Full: all.
    #[serde(default)]
    pub detail: Detail,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "page")]
    pub limit: usize,
}

// The fitted box in the project's world frame.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    /// World position of the box centre, metres.
    pub centre_m: [f64; 3],
    /// Metres per relative unit, the box's largest side. 0.001 to 1000.
    pub unit_m: f64,
}

fn per_view() -> Grouping {
    Grouping::View
}
fn contrast() -> u8 {
    22
}
fn tolerance() -> f64 {
    1.5
}
fn search() -> f64 {
    8.
}
fn max_px() -> u32 {
    1024
}
fn panel_px() -> u32 {
    256
}
fn page() -> usize {
    12
}

fn round(x: f64) -> f64 {
    (x * 1000.).round() / 1000.
}
fn xy(p: [f64; 2]) -> [f64; 2] {
    p.map(round)
}

impl Request {
    fn validate(&self) -> Result<()> {
        let checks: [(bool, &str, &str); 8] = [
            (self.contrast > 0, "contrast", "contrast must be 1 to 255"),
            (
                (0.5..=8.).contains(&self.tolerance_px),
                "tolerance_px",
                "tolerance_px must be 0.5 to 8",
            ),
            (
                (2.0..=32.).contains(&self.search_px),
                "search_px",
                "search_px must be 2 to 32",
            ),
            (
                (64..=1024).contains(&self.max_px),
                "max_px",
                "max_px must be 64 to 1024",
            ),
            (
                (96..=512).contains(&self.panel_px),
                "panel_px",
                "panel_px must be 96 to 512",
            ),
            (self.anchors.len() <= 32, "anchors", "at most 32 anchors"),
            (self.parts.len() <= 64, "parts", "at most 64 parts"),
            (
                (1..=MAX_LIMIT).contains(&self.limit),
                "limit",
                "limit must be 1 to 200",
            ),
        ];
        for (ok, target, message) in checks {
            if !ok {
                return Err(Error::range(message).with_target(target));
            }
        }
        if let Some(frame) = &self.frame {
            frame.validate()?;
        }
        Ok(())
    }
}

impl Placement {
    pub(crate) fn validate(&self) -> Result<()> {
        if !self
            .centre_m
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 1e6)
            || !(0.001..=1000.).contains(&self.unit_m)
        {
            return Err(Error::range(
                "frame needs a finite centre within 1000 km and unit_m 0.001 to 1000",
            )
            .with_target("frame"));
        }
        Ok(())
    }
}

/// The views a request compares, checked before any source is read.
pub(crate) fn selected(workspace: &Workspace, views: &[String]) -> Result<Vec<String>> {
    let usable = |v: &View| {
        v.role == Role::Fit
            && v.visibility == Visibility::Complete
            && v.camera.is_some()
            && v.silhouette.is_some()
    };
    let ids: Vec<String> = if views.is_empty() {
        workspace
            .views
            .iter()
            .filter(|v| usable(v))
            .map(|v| v.id.clone())
            .collect()
    } else {
        for id in views {
            let view = workspace.view(id)?;
            if view.role != Role::Fit {
                return Err(Error::precondition(
                    "only fit views are compared; holdouts stay for the final evaluation",
                )
                .with_target(id));
            }
            if !usable(view) {
                return Err(Error::precondition(
                    "compare complete views with a camera hypothesis and an approved silhouette",
                )
                .with_target(id)
                .with_hint(
                    "measure it with view_mask, then store the outline and camera with views_edit",
                ));
            }
        }
        views.to_vec()
    };
    if ids.len() < 2 {
        return Err(Error::precondition(
            "compare at least two complete fit views with camera hypotheses and approved silhouettes: cameras and the box are fitted across views",
        )
        .with_target("views"));
    }
    if ids.len() > MAX_VIEWS {
        return Err(Error::limit("compare at most 16 views at once")
            .with_target("views")
            .with_hint("list up to 16 view IDs in views"));
    }
    Ok(ids)
}

fn bounds(scene: &Scene) -> Result<[[f64; 3]; 2]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
        for p in &mesh.positions {
            for i in 0..3 {
                lo[i] = lo[i].min(f64::from(p[i]));
                hi[i] = hi[i].max(f64::from(p[i]));
            }
        }
    }
    if !(0..3).all(|i| hi[i] > lo[i]) {
        return Err(Error::precondition(
            "the project has no geometry to compare",
        ));
    }
    Ok([lo, hi])
}

/// Map relative box units to the world: least squares over the observed
/// sides, so no single side absorbs every proportion error.
fn frame(
    scene: &Scene,
    sides: [Option<f64>; 3],
    pinned: Option<Placement>,
) -> Result<(Placement, Value)> {
    let [lo, hi] = bounds(scene)?;
    let model: [f64; 3] = std::array::from_fn(|i| hi[i] - lo[i]);
    let placement = match pinned {
        Some(frame) => frame,
        None => {
            let (mut num, mut den) = (0., 0.);
            for (m, f) in model.iter().zip(sides) {
                if let Some(f) = f {
                    num += m * m;
                    den += m * f;
                }
            }
            if den <= 0. {
                return Err(Error::precondition("the fitted box has no observed side"));
            }
            Placement {
                centre_m: std::array::from_fn(|i| (lo[i] + hi[i]) / 2.),
                unit_m: num / den,
            }
        }
    };
    let relative: [f64; 3] = model.map(|m| m / placement.unit_m);
    let proportions = json!({
        "model": relative.map(round),
        "reference": sides.map(|s| s.map(round)),
        "ratio": std::array::from_fn::<_, 3, _>(|i| sides[i].map(|f| round(relative[i] / f))),
        "correct_by": std::array::from_fn::<_, 3, _>(|i| sides[i].map(|f| round(f / relative[i]))),
    });
    Ok((placement, proportions))
}

/// The renderer's camera whose pixels coincide with a view's crop scaled by
/// `s`, for a model placed by `frame`.
pub(crate) fn camera_for(
    view: &View,
    fitted: &Fitted,
    frame: &Placement,
    s: f64,
    w: u32,
    h: u32,
) -> Camera {
    let [l, t] = [f64::from(view.window_px[0]), f64::from(view.window_px[1])];
    let centre = [l + f64::from(w) / (2. * s), t + f64::from(h) / (2. * s)];
    let (right, up) = fitted.axes();
    let a = (centre[0] - fitted.centre_px[0]) / fitted.scale;
    let b = (fitted.centre_px[1] - centre[1]) / fitted.scale;
    let target: [f32; 3] = std::array::from_fn(|i| {
        (frame.centre_m[i] + frame.unit_m * (a * right[i] + b * up[i])) as f32
    });
    let px_per_m = fitted.scale / frame.unit_m * s;
    Camera {
        width: w,
        height: h,
        yaw: fitted.yaw_deg as f32,
        pitch: fitted.pitch_deg as f32,
        target: Some(target),
        span: Some((f64::from(h) / px_per_m) as f32),
        mode: Mode::Beauty,
        transparent: true,
        ..Camera::default()
    }
}

/// The median colour of a crop's outermost pixels.
fn backdrop(rgba: &[u8], w: usize, h: usize) -> [u8; 3] {
    let mut channels: [Vec<u8>; 3] = Default::default();
    for y in 0..h {
        for x in 0..w {
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                let at = 4 * (y * w + x);
                for (c, values) in channels.iter_mut().enumerate() {
                    values.push(rgba[at + c]);
                }
            }
        }
    }
    channels.map(|mut v| {
        v.sort_unstable();
        v[v.len() / 2]
    })
}

/// A run of outline samples beyond the tolerance on one side.
struct Run {
    from: [f64; 2],
    to: [f64; 2],
    length: f64,
    mean: f64,
    max: f64,
    part: Option<usize>,
}

fn majority(owners: impl Iterator<Item = Option<usize>>) -> Option<usize> {
    let mut count = BTreeMap::new();
    for o in owners.flatten() {
        *count.entry(o).or_insert(0usize) += 1;
    }
    count
        .into_iter()
        .max_by_key(|&(i, n)| (n, std::cmp::Reverse(i)))
        .map(|(i, _)| i)
}

/// Everything measured in one view.
struct Measured {
    id: String,
    summary: Value,
    runs: Vec<Value>,
    missing: Vec<Value>,
    extra: Vec<Value>,
    fits: Vec<(usize, Fit2)>,
    render_scale: f64,
    iou: f64,
    outline_rms: f64,
    recall: Option<f64>,
    precision: Option<f64>,
    owners: Vec<Option<usize>>,
    window: [u32; 4],
    size: [usize; 2],
    panel: sheet::Panel,
    /// Panel pixels per render pixel.
    panel_scale: f64,
    /// The renderer's camera for this view, to reproduce or pick the render.
    camera: Camera,
    /// Paired image features, when requested.
    features: Option<Value>,
}

impl Measured {
    fn row(&self, detail: Detail) -> Value {
        let mut v = self.summary.clone();
        let take = if detail == Detail::Full {
            usize::MAX
        } else {
            3
        };
        v["silhouette"]["worst_runs"] = json!(self.runs.iter().take(take).collect::<Vec<_>>());
        v["edges"]["missing_regions"] = json!(self.missing.iter().take(take).collect::<Vec<_>>());
        v["edges"]["extra_regions"] = json!(self.extra.iter().take(take).collect::<Vec<_>>());
        if let Some(features) = &self.features {
            v["features"] = features.clone();
        }
        if detail != Detail::Summary {
            // Render exactly this frame with `render`, or pick a pixel.
            v["render_camera"] = json!(self.camera);
            v["window_px"] = json!(self.window);
        }
        v
    }
}

struct Inputs<'a> {
    scene: &'a Scene,
    names: &'a [String],
    frame: &'a Placement,
    request: &'a Request,
    candidates: &'a [bool],
}

fn measure(
    inputs: &Inputs,
    view: &View,
    fitted: &Fitted,
    raster: &Raster,
    control: &Control,
) -> Result<Measured> {
    let request = inputs.request;
    let (reference, w32, h32, s) = crate::views::reduce(raster, view.window_px, request.max_px);
    let (w, h) = (w32 as usize, h32 as usize);
    if w < 16 || h < 16 {
        return Err(Error::precondition("the view is too small to compare").with_target(&view.id));
    }
    let camera = camera_for(view, fitted, inputs.frame, s, w32, h32);
    let frame = render::render(inputs.scene, &camera).map_err(|e| e.with_target(&view.id))?;
    control.check()?;
    let model_mask: Vec<bool> = frame.silhouette().collect();
    let owners: Vec<Option<usize>> = frame.owners().collect();
    let depths: Vec<f32> = frame.depths().collect();
    let silhouette = view
        .silhouette
        .as_ref()
        .expect("selected views have outlines");
    let loops: Vec<&Vec<[f64; 2]>> = silhouette.outer.iter().chain(&silhouette.holes).collect();
    let origin = [f64::from(view.window_px[0]), f64::from(view.window_px[1])];
    let reference_mask = field::fill(&loops, origin, s, w, h);
    let model_sdf = Signed::new(&model_mask, w, h);
    let reference_sdf = Signed::new(&reference_mask, w, h);
    let to_source = |p: V| [origin[0] + p.x / s, origin[1] + p.y / s];
    let area = 1. / (s * s);

    // Silhouette coverage.
    let (mut both, mut missing_px, mut excess_px) = (0usize, 0usize, 0usize);
    for (r, m) in reference_mask.iter().zip(&model_mask) {
        both += usize::from(*r && *m);
        missing_px += usize::from(*r && !*m);
        excess_px += usize::from(!*r && *m);
    }
    let union = both + missing_px + excess_px;
    let iou = if union == 0 {
        0.
    } else {
        both as f64 / union as f64
    };

    // Outline: the model's signed distance along the reference outline.
    let tolerance = request.tolerance_px;
    let mut squares = (0., 0usize, 0f64, 0usize);
    let mut runs = Vec::new();
    for points in &loops {
        control.check()?;
        let mut samples: Vec<(V, f64)> = Vec::new();
        for k in 0..points.len() {
            let a = V::new(points[k][0] - origin[0], points[k][1] - origin[1]) * s;
            let next = points[(k + 1) % points.len()];
            let b = V::new(next[0] - origin[0], next[1] - origin[1]) * s;
            let n = (b - a).length().ceil().max(1.) as usize;
            for j in 0..n {
                let p = a + (b - a) * (j as f64 / n as f64);
                samples.push((p, model_sdf.at(p) / s));
            }
        }
        for &(_, d) in &samples {
            squares.0 += d * d;
            squares.1 += 1;
            squares.2 = squares.2.max(d.abs());
            squares.3 += usize::from(d.abs() > tolerance);
        }
        // Runs beyond tolerance on one side, joined across the loop's start.
        let sign = |d: f64| {
            if d > tolerance {
                1
            } else if d < -tolerance {
                -1
            } else {
                0
            }
        };
        let n = samples.len();
        let signs: Vec<i8> = samples.iter().map(|p| sign(p.1)).collect();
        let start = (0..n)
            .find(|&i| signs[i] != signs[(i + n - 1) % n])
            .unwrap_or(0);
        let mut k = 0;
        while k < n {
            let side = signs[(start + k) % n];
            let first = k;
            while k < n && signs[(start + k) % n] == side {
                k += 1;
            }
            if side != 0 {
                let picked: Vec<(V, f64)> = (first..k).map(|j| samples[(start + j) % n]).collect();
                runs.push(run(&picked, &model_sdf, &owners, &to_source, s));
            }
        }
    }
    runs.sort_by(|a, b| (b.length * b.mean.abs()).total_cmp(&(a.length * a.mean.abs())));
    let outline_rms = (squares.0 / squares.1.max(1) as f64).sqrt();

    // Edges of both images through the same detector.
    let reference_raster = Raster {
        width: w32,
        height: h32,
        rgba: reference.as_chunks::<4>().0.to_vec(),
    };
    // Show the model on the reference's own backdrop, so outline edges
    // meet the same contrast in both images.
    let backdrop = backdrop(&reference, w, h);
    let model_raster = Raster {
        width: w32,
        height: h32,
        rgba: frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| {
                let a = f64::from(p[3]) / 255.;
                let mut c = [255u8; 4];
                for i in 0..3 {
                    c[i] = (f64::from(p[i]) * a + f64::from(backdrop[i]) * (1. - a)).round() as u8;
                }
                c
            })
            .collect(),
    };
    let window = [0, 0, w32, h32];
    let reference_edges: Vec<Edge> =
        Field::new(&reference_raster, window, request.contrast, control)?
            .points
            .into_iter()
            .filter(|e| reference_sdf.at(e.p) > -2.)
            .collect();
    let model_edges = Field::new(&model_raster, window, request.contrast, control)?.points;
    control.check()?;
    let reference_map = Oriented::new(&reference_edges, w, h);
    let model_map = Oriented::new(&model_edges, w, h);
    let near = s * tolerance;
    let matched = |map: &Oriented, points: &[Edge], e: &Edge| {
        map.nearest(e.p, e.normal)
            .is_some_and(|i| points[i].p.distance(e.p) <= near)
    };
    // The part that shows an edge: the nearer of the two surfaces beside it.
    let pixel = |p: V| {
        (p.y.floor().clamp(0., (h - 1) as f64) as usize) * w
            + p.x.floor().clamp(0., (w - 1) as f64) as usize
    };
    let owner_near = |p: V, normal: V| {
        let a = pixel(p + normal * 1.2);
        let b = pixel(p - normal * 1.2);
        if depths[a] >= depths[b] {
            owners[a]
        } else {
            owners[b]
        }
    };
    let owner_of = |e: &Edge| owner_near(e.p, e.normal);
    // Lines, ovals and runs of both images, paired in the same pixels.
    let mut feature_marks = Vec::new();
    let features = if request.match_features {
        control.check()?;
        let min = (16. * s).max(8.);
        let found =
            crate::features::detect(&reference_raster, window, request.contrast, min, control)?;
        let shown = crate::features::detect(&model_raster, window, request.contrast, min, control)?;
        let frame_info = matching::Frame {
            s,
            origin,
            fitted,
            unit_m: inputs.frame.unit_m,
            names: inputs.names,
            search: request.search_px * s,
        };
        let limit = match request.detail {
            Detail::Summary => (3, 2),
            Detail::Parts => (16, 8),
            Detail::Full => (64, 32),
        };
        let (data, marks) = matching::pair(&found, &shown, &frame_info, &owner_near, limit);
        feature_marks = marks;
        Some(data)
    } else {
        None
    };
    let mut dots = Vec::new();
    let mut lost = Vec::new();
    let (mut reference_inner, mut reference_found) = (0usize, 0usize);
    for e in &reference_edges {
        if reference_sdf.at(e.p) <= 1.5 {
            continue;
        }
        reference_inner += 1;
        if matched(&model_map, &model_edges, e) {
            reference_found += 1;
        } else {
            lost.push(e.p);
            dots.push((e.p, sheet::UNMATCHED_REFERENCE));
        }
    }
    let mut extra = Vec::new();
    let (mut model_inner, mut model_found) = (0usize, 0usize);
    let mut per_part: BTreeMap<usize, Vec<Edge>> = BTreeMap::new();
    for e in &model_edges {
        if let Some(part) = owner_of(e)
            && inputs.candidates[part]
        {
            per_part.entry(part).or_default().push(*e);
        }
        if model_sdf.at(e.p) <= 1.5 {
            continue;
        }
        model_inner += 1;
        if matched(&reference_map, &reference_edges, e) {
            model_found += 1;
        } else {
            extra.push(*e);
            dots.push((e.p, sheet::UNMATCHED_MODEL));
        }
    }
    let recall = (reference_inner > 0).then(|| reference_found as f64 / reference_inner as f64);
    let precision = (model_inner > 0).then(|| model_found as f64 / model_inner as f64);
    let name = |i: Option<usize>| i.map(|i| inputs.names[i].clone());
    // Where detail disagrees: tiles of about an eighth of the view, ranked
    // by edge points without a counterpart.
    let tile = (w.max(h) as f64 / 8.).max(16.);
    let (tx, ty) = (
        (w as f64 / tile).ceil() as usize,
        (h as f64 / tile).ceil() as usize,
    );
    let regions = |unmatched: &[(V, Option<usize>)], total: &[V]| {
        let index = |p: V| {
            ((p.y / tile).floor().clamp(0., (ty - 1) as f64) as usize) * tx
                + (p.x / tile).floor().clamp(0., (tx - 1) as f64) as usize
        };
        let mut counts = vec![0usize; tx * ty];
        for &p in total {
            counts[index(p)] += 1;
        }
        let mut cells: Vec<Vec<Option<usize>>> = vec![Vec::new(); tx * ty];
        for &(p, part) in unmatched {
            cells[index(p)].push(part);
        }
        let mut out: Vec<(usize, Value)> = cells
            .into_iter()
            .enumerate()
            .filter(|(_, c)| c.len() >= 6)
            .map(|(i, c)| {
                let (x, y) = ((i % tx) as f64 * tile, (i / tx) as f64 * tile);
                let lo = to_source(V::new(x, y));
                let hi = to_source(V::new((x + tile).min(w as f64), (y + tile).min(h as f64)));
                let row = json!({"bounds_px": [xy(lo), xy(hi)], "points": c.len(),
                    "share": round(c.len() as f64 / counts[i].max(c.len()) as f64),
                    "part": name(majority(c.into_iter()))});
                (row["points"].as_u64().unwrap_or(0) as usize, row)
            })
            .collect();
        out.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        out.into_iter().map(|(_, row)| row).collect::<Vec<_>>()
    };
    let inner_reference: Vec<V> = reference_edges
        .iter()
        .filter(|e| reference_sdf.at(e.p) > 1.5)
        .map(|e| e.p)
        .collect();
    let inner_model: Vec<V> = model_edges
        .iter()
        .filter(|e| model_sdf.at(e.p) > 1.5)
        .map(|e| e.p)
        .collect();
    let lost: Vec<(V, Option<usize>)> = lost.iter().map(|&p| (p, owners[pixel(p)])).collect();
    let extra: Vec<(V, Option<usize>)> = extra.iter().map(|e| (e.p, owner_of(e))).collect();
    let missing = regions(&lost, &inner_reference);
    let surplus = regions(&extra, &inner_model);

    // Parts: shift and size that best bring their edges onto the reference.
    let target = Target {
        map: &reference_map,
        points: &reference_edges,
        tolerance: near,
        truncate: (3. * near).max(2.),
    };
    let mut ranked: Vec<(usize, Vec<Edge>)> = per_part.into_iter().collect();
    ranked.sort_by_key(|(i, points)| (std::cmp::Reverse(points.len()), *i));
    ranked.truncate(400);
    let mut fits = Vec::new();
    let mut arrows = Vec::new();
    for (part, points) in ranked {
        if let Some(fit) = align::align(&points, &target, request.search_px * s, control)? {
            if fit.reliable() && fit.offset.length() >= near {
                arrows.push((
                    fit.offset.length() * fit.points as f64,
                    fit.centroid,
                    fit.offset,
                ));
            }
            fits.push((part, fit));
        }
    }
    arrows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let arrows = arrows
        .into_iter()
        .take(12)
        .map(|(_, c, o)| (c, o))
        .collect();
    let mut summary = json!({
        "id": view.id,
        "render_px": [w, h],
        "render_scale": s,
        "camera": {"yaw_deg": fitted.yaw_deg, "pitch_deg": fitted.pitch_deg, "px_per_m": round(fitted.scale / inputs.frame.unit_m)},
        "silhouette": {
            "iou": round(iou),
            "missing_px": round(missing_px as f64 * area),
            "excess_px": round(excess_px as f64 * area),
            "outline_rms_px": round(outline_rms),
            "outline_max_px": round(squares.2),
            "outline_beyond_tolerance": round(squares.3 as f64 / squares.1.max(1) as f64),
            "runs": runs.len(),
        },
        "edges": {
            "reference": reference_inner,
            "model": model_inner,
            "recall": recall.map(round),
            "precision": precision.map(round),
            "missing": missing.len(),
            "extra": surplus.len(),
        },
    });
    if request.detail != Detail::Summary {
        let d = field::symmetric(&reference_mask, &model_mask, w, h);
        summary["silhouette"]["symmetric_mean_px"] =
            json!(d.map(|(distance, _)| round(distance / s)));
        summary["silhouette"]["symmetric_percent_diagonal"] =
            json!(d.map(|(_, fraction)| round(fraction * 100.)));
        summary["silhouette"]["touches_border"] = json!(
            model_mask
                .iter()
                .enumerate()
                .any(|(i, &on)| on && (i < w || i >= w * (h - 1) || i % w == 0 || i % w == w - 1))
        );
    }
    let runs = runs
        .into_iter()
        .map(|r| {
            json!({"from_px": xy(r.from), "to_px": xy(r.to), "length_px": round(r.length),
                "mean_px": round(r.mean), "max_px": round(r.max), "part": name(r.part)})
        })
        .collect();
    Ok(Measured {
        id: view.id.clone(),
        summary,
        runs,
        missing,
        extra: surplus,
        fits,
        render_scale: s,
        iou,
        outline_rms,
        recall,
        precision,
        owners,
        window: view.window_px,
        size: [w, h],
        panel: sheet::Panel {
            id: view.id.clone(),
            w,
            h,
            reference,
            model: frame.rgba,
            reference_mask,
            model_mask,
            dots,
            arrows,
            marks: feature_marks,
        }
        .shrink(request.panel_px as usize),
        panel_scale: (f64::from(request.panel_px) / w.max(h) as f64).min(1.),
        camera,
        features,
    })
}

/// Summarize a run of outline samples in source pixels.
fn run(
    picked: &[(V, f64)],
    model: &Signed,
    owners: &[Option<usize>],
    to_source: &impl Fn(V) -> [f64; 2],
    s: f64,
) -> Run {
    let mean = picked.iter().map(|p| p.1).sum::<f64>() / picked.len() as f64;
    let max = picked
        .iter()
        .map(|p| p.1)
        .fold(0., |a: f64, d| if d.abs() > a.abs() { d } else { a });
    // Too large: the part covering the outline. Too small: the nearest part.
    let part = majority(picked.iter().map(|&(p, d)| {
        if d > 0. {
            owners[model.pixel(p)]
        } else {
            model.nearest_inside(p).and_then(|i| owners[i])
        }
    }));
    Run {
        from: to_source(picked[0].0),
        to: to_source(picked[picked.len() - 1].0),
        length: picked.len() as f64 / s,
        mean,
        max,
        part,
    }
}

/// Compare `scene` with the selected views of `workspace`. `rasters` gives
/// the verified pixels of each source the views use.
pub fn compare(
    scene: &Scene,
    workspace: &Workspace,
    rasters: &BTreeMap<String, Raster>,
    request: &Request,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    let c = comparison(scene, workspace, rasters, request, control, None)?;
    Ok((c.data, c.png))
}

/// A comparison with the measured moves that a proposal starts from.
struct Comparison {
    data: Value,
    png: Vec<u8>,
    moves: Vec<PartMove>,
    /// World metres per source pixel, the median over the views.
    metres_per_px: f64,
}

pub(crate) fn fit_cameras(
    workspace: &Workspace,
    ids: Vec<String>,
    scale: Grouping,
) -> Result<cameras::Solution> {
    let fit = cameras::Fit {
        views: ids,
        scale,
        tolerance: 0.03,
        track_px: Default::default(),
    };
    let observations = cameras::observations(workspace, &fit, |view| {
        Err(Error::precondition("this view has no approved silhouette").with_target(&view.id))
    })?;
    cameras::solve(&observations, fit.tolerance)
}

fn comparison(
    scene: &Scene,
    workspace: &Workspace,
    rasters: &BTreeMap<String, Raster>,
    request: &Request,
    control: &Control,
    baseline: Option<&Scene>,
) -> Result<Comparison> {
    request.validate()?;
    control.check()?;
    let solution = fit_cameras(
        workspace,
        selected(workspace, &request.views)?,
        request.scale,
    )?;
    let pinned = match baseline {
        Some(base) => Some(frame(base, solution.sides, None)?.0),
        None => request.frame,
    };
    let (placement, proportions) = frame(scene, solution.sides, pinned)?;
    let names: Vec<String> = scene.parts.iter().map(|p| p.id.clone()).collect();
    let index = |id: &str| {
        scene
            .parts
            .iter()
            .position(|p| p.id == id && p.mesh.is_some())
            .ok_or_else(|| Error::not_found("mesh part", id))
    };
    let mut candidates = vec![request.parts.is_empty(); scene.parts.len()];
    for id in &request.parts {
        candidates[index(id)?] = true;
    }
    let mut anchors = Vec::new();
    for (mark, part) in &request.anchors {
        vre_core::identifier(mark).map_err(|e| e.with_target(mark))?;
        let i = index(part)?;
        let mesh = scene.parts[i]
            .mesh
            .as_ref()
            .expect("indexed parts have meshes");
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(f64::from(p[k]));
                hi[k] = hi[k].max(f64::from(p[k]));
            }
        }
        anchors.push((
            mark.clone(),
            i,
            std::array::from_fn::<_, 3, _>(|k| (lo[k] + hi[k]) / 2.),
        ));
    }
    let inputs = Inputs {
        scene,
        names: &names,
        frame: &placement,
        request,
        candidates: &candidates,
    };
    let mut measured = Vec::new();
    for (k, camera) in solution.cameras.iter().enumerate() {
        control.step(
            "compare views",
            k as u64,
            Some(solution.cameras.len() as u64),
        )?;
        let view = workspace.view(&camera.id)?;
        let raster = rasters.get(&view.source).ok_or_else(|| {
            Error::precondition("source pixels were not supplied").with_target(&view.source)
        })?;
        measured.push(measure(&inputs, view, camera, raster, control)?);
    }
    control.step(
        "compare views",
        solution.cameras.len() as u64,
        Some(solution.cameras.len() as u64),
    )?;

    // Parts across views.
    let mut by_part: BTreeMap<usize, Vec<(usize, &Fit2)>> = BTreeMap::new();
    for (v, m) in measured.iter().enumerate() {
        for (part, fit) in &m.fits {
            by_part.entry(*part).or_default().push((v, fit));
        }
    }
    let mut parts = Vec::new();
    let mut moves = Vec::new();
    let mut unreliable = 0;
    for (part, fits) in &by_part {
        let reliable: Vec<&(usize, &Fit2)> = fits.iter().filter(|(_, f)| f.reliable()).collect();
        if reliable.is_empty() {
            unreliable += 1;
            continue;
        }
        // Combine a set of views; they confirm a move when they measure more
        // than it needs and still agree, within a quarter of the move. One
        // view locked onto a neighbour's edges contradicts the others.
        let assess = |set: &[&&(usize, &Fit2)]| {
            let seen: Vec<Seen> = set
                .iter()
                .map(|(v, f)| Seen {
                    camera: &solution.cameras[*v],
                    render_scale: measured[*v].render_scale,
                    fit: f,
                })
                .collect();
            let correction = align::combine(&seen, placement.unit_m);
            let offset_px = set
                .iter()
                .map(|(v, f)| f.offset.length() / measured[*v].render_scale)
                .fold(0., f64::max);
            let residual = correction.residual_px.iter().copied().fold(0., f64::max);
            let confirmed = set.len() >= 2
                && correction.surplus > 0
                && residual <= (0.25 * offset_px).max(0.75);
            (correction, offset_px, residual, confirmed)
        };
        let all: Vec<&&(usize, &Fit2)> = reliable.iter().collect();
        let (correction, offset_px, residual, confirmed) = assess(&all);
        let used = &reliable;
        // Misplaced outline length times shift: the area that disagrees.
        let impact: f64 = used
            .iter()
            .map(|(v, f)| {
                let s = measured[*v].render_scale;
                f.offset.length() / s * f.points as f64 / s
            })
            .sum();
        let size = correction
            .scale_by
            .iter()
            .flatten()
            .map(|s| s.ln().abs())
            .fold(0., f64::max);
        let views: Vec<Value> = fits
            .iter()
            .map(|(v, f)| {
                let s = measured[*v].render_scale;
                json!({"view": measured[*v].id, "offset_px": xy((f.offset / s).to_array()),
                    "scale": xy(f.scale.to_array()), "determined": f.determined,
                    "inliers_before": round(f.inliers_before), "inliers_after": round(f.inliers_after),
                    "cost_before": round(f.cost_before), "cost_after": round(f.cost_after), "significant": f.significant(),
                    "points": f.points, "reliable": f.reliable(), "ambiguous": f.ambiguous, "at_limit": f.at_limit})
            })
            .collect();
        let significant = used.iter().any(|(_, f)| f.significant());
        moves.push(PartMove {
            part: *part,
            move_m: correction.move_m,
            confirmed,
            significant,
            impact,
        });
        parts.push((
            (confirmed && significant, impact),
            size,
            json!({
                "id": names[*part],
                "parent": scene.parts[*part].parent,
                "views": used.len(),
                "confirmed": confirmed,
                "significant": significant,
                "impact_px2": round(impact),
                "offset_px": round(offset_px),
                "move_m": correction.move_m.map(|m| m.map(|v| round(v * 1000.) / 1000.)),
                "scale_by": correction.scale_by.map(|s| s.map(round)),
                "residual_px": round(residual),
                "inliers": round(reliable.iter().map(|(_, f)| f.inliers_after).sum::<f64>() / reliable.len() as f64),
                "per_view": views,
            }),
        ));
    }
    parts.sort_by(|a, b| {
        (b.0.0.cmp(&a.0.0))
            .then(b.0.1.total_cmp(&a.0.1))
            .then(b.1.total_cmp(&a.1))
    });
    let actionable = parts.iter().filter(|p| p.0.0).count();
    let confirmed = parts.iter().filter(|p| p.2["confirmed"] == true).count();

    // Landmarks bound to parts.
    let mut anchor_rows = Vec::new();
    let relative = |p: [f64; 3]| -> [f64; 3] {
        std::array::from_fn(|i| (p[i] - placement.centre_m[i]) / placement.unit_m)
    };
    for (mark, part, centre) in &anchors {
        let mut per_view = Vec::new();
        let mut marked = BTreeMap::new();
        let mut worst = 0f64;
        for (v, camera) in solution.cameras.iter().enumerate() {
            let view = workspace.view(&camera.id)?;
            let predicted = camera.project(relative(*centre));
            let m = &measured[v];
            let at = V::new(
                (predicted[0] - f64::from(m.window[0])) * m.render_scale,
                (predicted[1] - f64::from(m.window[1])) * m.render_scale,
            );
            let inside =
                at.x >= 0. && at.y >= 0. && at.x < m.size[0] as f64 && at.y < m.size[1] as f64;
            let shown =
                inside && m.owners[(at.y as usize) * m.size[0] + at.x as usize] == Some(*part);
            let Some(observed) = view.landmarks.get(mark) else {
                continue;
            };
            marked.insert(camera.id.clone(), *observed);
            let error = (predicted[0] - observed[0]).hypot(predicted[1] - observed[1]);
            worst = worst.max(error);
            per_view.push(json!({"view": camera.id, "observed_px": xy(*observed), "predicted_px": xy(predicted),
                "error_px": round(error), "part_visible": shown}));
        }
        let target = (marked.len() >= 2)
            .then(|| cameras::track::triangulate(&solution, &marked).ok())
            .flatten()
            .map(|(p, _)| {
                std::array::from_fn::<_, 3, _>(|i| placement.centre_m[i] + placement.unit_m * p[i])
            });
        anchor_rows.push((
            worst,
            json!({
                "landmark": mark, "part": names[*part], "views": per_view, "max_error_px": (!per_view.is_empty()).then(|| round(worst)),
                "part_centre_m": centre.map(|v| round(v * 1000.) / 1000.),
                "target_m": target.map(|t| t.map(|v| round(v * 1000.) / 1000.)),
                "move_m": target.map(|t| std::array::from_fn::<_, 3, _>(|i| round((t[i] - centre[i]) * 1000.) / 1000.)),
            }),
        ));
        for (v, camera) in solution.cameras.iter().enumerate() {
            if let Some(observed) = workspace.view(&camera.id)?.landmarks.get(mark) {
                let m = &mut measured[v];
                let to_render = |p: [f64; 2]| {
                    V::new(
                        (p[0] - f64::from(m.window[0])) * m.render_scale,
                        (p[1] - f64::from(m.window[1])) * m.render_scale,
                    ) * m.panel_scale
                };
                let predicted = camera.project(relative(*centre));
                m.panel
                    .marks
                    .push((to_render(*observed), Some(to_render(predicted))));
            }
        }
    }
    anchor_rows.sort_by(|a, b| b.0.total_cmp(&a.0));

    // Totals and pages.
    let n = measured.len() as f64;
    let iou = measured.iter().map(|m| m.iou).sum::<f64>() / n;
    let outline_rms = measured.iter().map(|m| m.outline_rms).sum::<f64>() / n;
    let mean = |values: Vec<f64>| {
        (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
    };
    let recall = mean(measured.iter().filter_map(|m| m.recall).collect());
    let precision = mean(measured.iter().filter_map(|m| m.precision).collect());
    let f = match (recall, precision) {
        (Some(r), Some(p)) if r + p > 0. => Some(2. * r * p / (r + p)),
        _ => None,
    };
    let full = request.detail == Detail::Full;
    let views: Vec<Value> = measured.iter().map(|m| m.row(request.detail)).collect();
    let (offset, limit) = match request.detail {
        Detail::Summary => (0, 12),
        Detail::Parts => (request.offset, request.limit),
        Detail::Full => (0, parts.len()),
    };
    let part_rows: Vec<Value> = parts
        .iter()
        .skip(offset)
        .take(limit)
        .map(|(_, _, row)| {
            let mut row = row.clone();
            if request.detail == Detail::Summary
                && let Some(map) = row.as_object_mut()
            {
                map.remove("per_view");
            }
            row
        })
        .collect();
    let anchors_out: Vec<Value> = anchor_rows
        .into_iter()
        .take(if full { usize::MAX } else { 8 })
        .map(|(_, row)| row)
        .collect();
    let panels: Vec<sheet::Panel> = measured.into_iter().map(|m| m.panel).collect();
    let (png, layout) = sheet::compose(&panels, request.panel_px)?;
    let data = json!({
        "workspace": workspace.id,
        "revision": workspace.revision,
        "frame": placement,
        "frame_from": if request.frame.is_some() {"request"} else if baseline.is_some() {"baseline bounds"} else {"model bounds"},
        "proportions": proportions,
        "inconsistent_views": solution.inconsistent,
        "score": {
            "iou": round(iou),
            "outline_rms_px": round(outline_rms),
            "edge_recall": recall.map(round),
            "edge_precision": precision.map(round),
            "edge_f": f.map(round),
        },
        "views": views,
        "measured_parts": parts.len(),
        "confirmed_parts": confirmed,
        "misplaced_parts": actionable,
        "unreliable_parts": unreliable,
        "parts": part_rows,
        "next_offset": (offset.saturating_add(limit) < parts.len()).then_some(offset.saturating_add(limit)),
        "anchors": anchors_out,
        "sheet": layout,
        "legend": {
            "cyan": "reference not covered: the model is too small there",
            "orange": "model outside the reference outline",
            "magenta": "reference edge with no model edge nearby",
            "yellow": "model edge with no reference edge nearby",
            "white arrow": "measured part shift, drawn three times longer",
            "ring and cross": "landmark and the predicted centre of its part",
        },
        "note": "Image agreement under parallel camera hypotheses. Correct proportions and outline runs first: while the outline is off, part shifts mostly follow it. Move and scale are world-axis corrections for a part; null axes are unseen. Confirmed parts agree across two or more views. Check repeated details and hidden surfaces before editing.",
    });
    let mut scales: Vec<f64> = solution.cameras.iter().map(|c| c.scale).collect();
    scales.sort_by(f64::total_cmp);
    Ok(Comparison {
        data,
        png,
        moves,
        metres_per_px: placement.unit_m / scales[scales.len() / 2],
    })
}

/// Compare the current or previewed revision of a project.
pub fn report(
    project: &Project,
    workspace: &Workspace,
    rasters: &BTreeMap<String, Raster>,
    request: &Request,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    let scene = match &request.preview {
        Some(edit) => edit.preview(project)?,
        None => project.scene()?,
    };
    let Comparison {
        mut data,
        png,
        moves,
        metres_per_px,
    } = comparison(
        &scene,
        workspace,
        rasters,
        request,
        control,
        if request.preview.is_some() && request.frame.is_none() {
            Some(project.scene()?)
        } else {
            None
        }
        .as_ref(),
    )?;
    data["project_revision"] = json!(project.revision());
    data["preview"] = json!(request.preview.is_some());
    if request.preview.is_none() {
        data["document_sha256"] = json!(evaluate::digest(project.document())?);
        data["workspace_sha256"] = json!(evaluate::digest(workspace)?);
    }
    // Corrections apply to the current revision, once the outline is close:
    // until then part shifts mostly repeat the global error.
    let outline = data["score"]["outline_rms_px"]
        .as_f64()
        .unwrap_or(f64::INFINITY);
    let gate = (2. * request.tolerance_px).max(2.);
    data["proposal"] = if request.preview.is_some() {
        Value::Null
    } else if outline > gate {
        json!({"edit": null, "note": format!(
            "the outline is {outline:.1} px off on average, more than {gate:.1}: correct the proportions and outline runs first, then compare again"
        )})
    } else {
        let tolerance_m = request.tolerance_px * metres_per_px;
        let budget = if request.detail == Detail::Full {
            32 * 1024
        } else {
            4 * 1024
        };
        // Fitted cameras place outline parts within about a pixel, so
        // shorter moves are noise rather than corrections.
        propose::propose(
            project,
            &scene,
            &moves,
            tolerance_m.max(metres_per_px),
            tolerance_m,
            budget,
        )
    };
    Ok((data, png))
}
