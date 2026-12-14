//! Draw in verified source images before a project exists. Camera registration
//! and point identity are supplied hypotheses. The image can refine each mark
//! along a local normal. Depth fields never set a metric coordinate.
use super::{Detail, Page, Raster, Role, encode, line, load, source_raster};
use crate::{
    cameras::{
        Fitted,
        bundle::{Camera, intersect},
    },
    likeness::{depth, digest},
};
use glam::{DVec2 as V, DVec3 as P};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use vre_core::{Control, Document, Error, Result, views::Workspace};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pose {
    pub view: String,
    pub workspace_sha256: String,
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub inverse_m: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Drawing {
    /// Optional camera solution from register_views.
    pub pose: Option<Pose>,
    /// Construction view with an orthographic yaw and pitch.
    pub view: String,
    /// Projection of the common world origin in full source pixels.
    pub origin_px: [f64; 2],
    /// Explicit scale hypothesis, in pixels per metre.
    #[schemars(range(min = 1, max = 10000000))]
    pub px_per_m: f64,
    /// Ordered corresponding rows of source [x,y] marks. Same grid in every view.
    #[schemars(length(min = 1, max = 64))]
    pub rows_px: Vec<Vec<[f64; 2]>>,
    /// Optional verified near-white map for this view, used only for sampling.
    pub depth: Option<depth::Evidence>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ribbon {
    /// Dot product with the source RGB bytes. Example [1,0,-1] for warm metal.
    pub weights: [f64; 3],
    /// Inside where the dot product reaches this threshold and alpha is nonzero.
    pub threshold: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Expand one row of interior seeds to the two vertical colour crossings.
    pub ribbon: Option<Ribbon>,
    /// VCL identifier of the proposed part.
    pub part: String,
    /// One registered drawing per fit view. First four shown in input order.
    #[schemars(length(min = 1, max = 32))]
    pub drawings: Vec<Drawing>,
    /// Snap each mark to a colour edge up to this far along its normal, 0 to disable.
    #[serde(default)]
    #[schemars(range(max = 12))]
    pub snap_px: u8,
    /// Worst allowed distance of a projected point from a refined mark, in pixels.
    #[serde(default = "tolerance")]
    #[schemars(range(min = 0.01, max = 32))]
    pub tolerance_px: f64,
    /// Single view only. Explicit signed plane offset toward the camera in metres.
    pub plane_m: Option<f64>,
    /// Tube radius for a single row. Omit for points only.
    pub radius_m: Option<f64>,
    /// Summary, parts (page of samples), full (all samples and proposed document).
    #[serde(default)]
    pub detail: Detail,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "limit")]
    pub limit: usize,
}
fn tolerance() -> f64 {
    2.
}
fn limit() -> usize {
    10
}

impl Request {
    fn validate(&self, ws: &Workspace) -> Result<(usize, usize)> {
        vre_core::identifier(&self.part)?;
        if !(1..=32).contains(&self.drawings.len())
            || self.snap_px > 12
            || !(0.01..=32.).contains(&self.tolerance_px)
        {
            return Err(Error::range(
                "expected 1..32 drawings, snap_px <= 12, tolerance_px 0.01..32",
            )
            .with_target(&self.part));
        }
        let rows = &self.drawings[0].rows_px;
        let (h, w) = (rows.len(), rows.first().map_or(0, Vec::len));
        if !(1..=64).contains(&h)
            || !(2..=256).contains(&w)
            || h * w > 2048
            || h * w * self.drawings.len() > 8192
        {
            return Err(Error::range(
                "expected 1..64 rows, 2..256 columns, <=2048 points and <=8192 observations",
            )
            .with_target("rows_px"));
        }
        if let Some(band) = &self.ribbon
            && (h != 1
                || self.radius_m.is_some()
                || self.snap_px != 0
                || w * self.drawings.len() > 4096
                || band.weights.iter().all(|x| *x == 0.)
                || band.weights.iter().any(|x| x.abs() > 1.)
                || band.threshold.abs() > 765.)
        {
            return Err(Error::range("ribbon requires one seed row, <=4096 seeds, nonzero RGB weights in -1..1, threshold in -765..765, no radius or snapping").with_target("ribbon"));
        }
        if self
            .plane_m
            .is_some_and(|x| self.drawings.len() != 1 || !(-1000.0..=1000.).contains(&x))
        {
            return Err(
                Error::range("plane_m requires one view and an offset in -1000..1000 m")
                    .with_target("plane_m"),
            );
        }
        if self
            .radius_m
            .is_some_and(|x| h != 1 || !(0.000001..=10.).contains(&x))
        {
            return Err(
                Error::range("radius_m requires one row and a radius in 0.000001..10 m")
                    .with_target("radius_m"),
            );
        }
        let mut ids = BTreeSet::new();
        let digest = digest(ws)?;
        for d in &self.drawings {
            let v = ws.view(&d.view)?;
            if v.role != Role::Fit || v.camera.is_none() || !ids.insert(&d.view) {
                return Err(
                    Error::precondition("use distinct fit views with camera hints")
                        .with_target(&d.view),
                );
            }
            if !(1.0..=1e7).contains(&d.px_per_m)
                || d.origin_px.iter().any(|x| !(-1e7..=1e7).contains(x))
            {
                return Err(Error::range("invalid scale or origin").with_target(&d.view));
            }
            if let Some(p) = &d.pose {
                if p.workspace_sha256 != digest || p.view != d.view {
                    return Err(Error::integrity(
                        "registered pose has different view or workspace",
                    )
                    .with_target(&d.view));
                }
                if !(-200.0..=200.).contains(&p.yaw_deg)
                    || !(-90.0..=90.).contains(&p.pitch_deg)
                    || !(0.0..=1000.).contains(&p.inverse_m)
                {
                    return Err(Error::range("invalid registered camera").with_target(&d.view));
                }
            }
            if d.depth.as_ref().is_some_and(|map| map.view != d.view) {
                return Err(Error::integrity("depth belongs to another view").with_target(&d.view));
            }
            let [l, t, r, b] = v.window_px.map(f64::from);
            if d.rows_px.len() != h
                || d.rows_px.iter().any(|row| {
                    row.len() != w
                        || row
                            .iter()
                            .any(|&[x, y]| !(l..r).contains(&x) || !(t..b).contains(&y))
                })
            {
                return Err(
                    Error::range("expected matching grids inside the source windows")
                        .with_target(&d.view),
                );
            }
        }
        Ok((if self.ribbon.is_some() { 2 } else { h }, w))
    }
}

struct Sample {
    p: V,
    rgba: [u8; 4],
    contrast: f64,
    near: Option<u8>,
}
struct DrawingResult {
    camera: Camera,
    samples: Vec<Sample>,
    depth_info: Value,
}

fn pixel(image: &Raster, p: V) -> [u8; 4] {
    image.rgba[p.y as usize * image.width as usize + p.x as usize]
}

// Search on both sides of the drawn stroke, with a penalty for distance.
// A flat neighbourhood leaves the original mark in place. Pixel centres
// are (i + 0.5, j + 0.5) in the source coordinate convention.
fn refine(image: &Raster, window: [u32; 4], seed: V, normal: V, radius: u8) -> (V, f64) {
    let [l, t, r, b] = window.map(f64::from);
    let inside = |p: V| (l..r).contains(&p.x) && (t..b).contains(&p.y);
    let mut best = (seed, 0., 0.);
    let n = i32::from(radius) * 2;
    for i in -n..=n {
        let d = f64::from(i) * 0.5;
        let p = seed + normal * d;
        let (a, b) = (p - normal * 0.5, p + normal * 0.5);
        if !inside(a) || !inside(b) {
            continue;
        }
        let (ca, cb) = (pixel(image, a), pixel(image, b));
        let contrast = ca
            .into_iter()
            .zip(cb)
            .map(|(x, y)| x.abs_diff(y))
            .max()
            .unwrap_or(0) as f64;
        let score = contrast - 4. * d.abs();
        if score > best.2 {
            best = (p, contrast, score);
        }
    }
    (best.0, best.1)
}

// Follow just the connected colour run containing the seed. Interpolate
// between pixel centres at the threshold. A clipped or missing edge
// invalidates the run instead of silently adopting the crop as a boundary.
impl Ribbon {
    fn edge(&self, image: &Raster, win: [u32; 4], seed: V, sign: f64) -> Result<(V, f64)> {
        let mut p = seed.floor() + 0.5;
        let signal = |p| {
            let [r, g, b, a] = pixel(image, p);
            if a == 0 {
                return -1.;
            }
            P::from(self.weights).dot(P::new(r.into(), g.into(), b.into())) - self.threshold
        };
        let mut prev = signal(p);
        if prev < 0. {
            return Err(Error::precondition(format!(
                "seed {:?} outside colour run",
                seed.to_array()
            )));
        }
        for _ in 0..=64 {
            let q = p + V::Y * sign;
            if q.y < f64::from(win[1]) || q.y >= f64::from(win[3]) {
                break;
            }
            let next = signal(q);
            if next < 0. {
                let contrast = pixel(image, p)
                    .into_iter()
                    .zip(pixel(image, q))
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap_or(0);
                return Ok((p.lerp(q, prev / (prev - next)), contrast.into()));
            }
            p = q;
            prev = next;
        }
        Err(Error::precondition(format!(
            "colour edge clipped or beyond 64 px at {:?}",
            seed.to_array()
        )))
    }
}

fn measure(ws: &Workspace, d: &Drawing, image: &Raster, req: &Request) -> Result<DrawingResult> {
    let v = ws.view(&d.view)?;
    let hint = v
        .camera
        .as_ref()
        .ok_or_else(|| Error::precondition("missing camera").with_target(&d.view))?;
    let camera = Camera {
        inverse_m: d.pose.as_ref().map_or(0., |p| p.inverse_m),
        base: Fitted {
            id: d.view.clone(),
            yaw_deg: d.pose.as_ref().map_or(hint.yaw_deg, |p| p.yaw_deg),
            pitch_deg: d.pose.as_ref().map_or(hint.pitch_deg, |p| p.pitch_deg),
            scale: d.px_per_m,
            centre_px: d.origin_px,
        },
    };
    let map = d
        .depth
        .as_ref()
        .map(|m| depth::checked_map(ws, m))
        .transpose()?;
    let mut samples = Vec::new();
    let mut rows: Vec<_> = d.rows_px.iter().collect();
    if req.ribbon.is_some() {
        rows.push(&d.rows_px[0]);
    }
    for (j, row) in rows.into_iter().enumerate() {
        for (i, &seed) in row.iter().enumerate() {
            let tangent =
                V::from(row[(i + 1).min(row.len() - 1)]) - V::from(row[i.saturating_sub(1)]);
            let normal = tangent.perp().normalize_or_zero();
            let (p, contrast) = if let Some(band) = &req.ribbon {
                band.edge(
                    image,
                    v.window_px,
                    V::from(seed),
                    if j == 0 { -1. } else { 1. },
                )
                .map_err(|e| e.with_target(&d.view))?
            } else {
                refine(image, v.window_px, V::from(seed), normal, req.snap_px)
            };
            let near = map.as_ref().map(|m| {
                let [l, t, _, _] = v.window_px;
                m[((p.y as u32 - t) * v.width() + p.x as u32 - l) as usize]
            });
            samples.push(Sample {
                p,
                rgba: pixel(image, p),
                contrast,
                near,
            });
        }
    }
    let depth_info = match (&d.depth, map) {
        (Some(m), Some(bytes)) => {
            json!({"map_sha256":crate::reference::sha256(&bytes),"weights_sha256":m.weights_sha256,"estimator":m.estimator})
        }
        _ => Value::Null,
    };
    Ok(DrawingResult {
        camera,
        samples,
        depth_info,
    })
}

fn document(req: &Request, pts: &[[f64; 3]], w: usize, hash: &str) -> Result<Value> {
    let shape = if let Some(r) = req.radius_m {
        json!({"kind":"sweep","path":pts,"subdivisions":1,"segments":12,"radius":r})
    } else {
        let mut indices = Vec::new();
        for i in 0..pts.len() - w {
            if (i + 1) % w != 0 {
                indices.extend([[i, i + w, i + 1], [i + 1, i + w, i + w + 1]]);
            }
        }
        json!({"kind":"surface","positions":pts,"indices":indices})
    };
    let placement = if req.plane_m.is_some() {
        "assumed plane"
    } else if req.drawings.iter().any(|d| d.pose.is_some()) {
        "registered triangulation"
    } else {
        "parallel triangulation"
    };
    let id = if req.part == "drawing" {
        "drawing_1"
    } else {
        "drawing"
    };
    let material = if req.part == "study" {
        "study_1"
    } else {
        "study"
    };
    let doc = json!({"version":1,"id":id,"name":req.part,
        "brief":"Reference drawing. Review the projected controls and construction assumptions.",
        "provenance":{"kind":"designed","authoring":"VRE blueprint","note":format!("{placement} from workspace {hash}. Correspondence, camera and scale supplied by author.")},
        "parameters":{},"materials":{(material):{"color":[0.31,0.68,0.71],"smooth":true,"double_sided":true}},
        "parts":[{"id":req.part,"name":req.part,"material":material,"shape":shape}]});
    let source: Document = serde_json::from_value(doc.clone())?;
    source.compile()?;
    Ok(doc)
}

const TILE: usize = 320;
struct Panel {
    low: V,
    scale: f64,
    rgba: Vec<u8>,
}
impl Panel {
    fn new(img: &Raster, win: [u32; 4], d: &DrawingResult) -> Self {
        let points = d.samples.iter().map(|a| a.p);
        let lo = points.clone().fold(V::splat(f64::INFINITY), V::min);
        let hi = points.fold(V::splat(f64::NEG_INFINITY), V::max);
        let side = ((hi - lo).max_element() + 36.).max(60.);
        let low = (lo + hi - V::splat(side)) * 0.5;
        let scale = TILE as f64 / side;
        let [l, t, r, b] = win.map(f64::from);
        let mut rgba = Vec::with_capacity(TILE * TILE * 4);
        for y in 0..TILE {
            for x in 0..TILE {
                let p = low + (V::new(x as f64, y as f64) + 0.5) / scale;
                rgba.extend(if (l..r).contains(&p.x) && (t..b).contains(&p.y) {
                    pixel(img, p)
                } else {
                    [19, 24, 31, 255]
                });
            }
        }
        Self { low, scale, rgba }
    }
    fn mark(&mut self, a: V, b: V, c: [u8; 4]) {
        let pos = |p: V| {
            ((p - self.low) * self.scale)
                .clamp(V::splat(-1.), V::splat(TILE as f64))
                .to_array()
        };
        line(&mut self.rgba, TILE as u32, TILE as u32, pos(a), pos(b), c);
    }
    fn show(&mut self, s: &DrawingResult, pts: &[[f64; 3]], w: usize, tol: f64) -> Result<()> {
        for (i, sample) in s.samples.iter().enumerate() {
            let a = sample.p;
            if i % w != 0 {
                self.mark(s.samples[i - 1].p, a, [35, 248, 255, 255]);
            }
            if i >= w {
                self.mark(s.samples[i - w].p, a, [98, 176, 220, 255]);
            }
            if let Some(p) = pts.get(i) {
                let b = s.camera.project(P::from(*p))?;
                let color = if a.distance(b) > tol {
                    [255, 50, 73, 255]
                } else {
                    [255, 194, 44, 255]
                };
                self.mark(a, b, color);
                for dir in [V::X, V::Y] {
                    self.mark(b - dir * 4. / self.scale, b + dir * 4. / self.scale, color);
                }
            }
        }
        Ok(())
    }
}

/// Read-only. Stream one verified source at a time even for separate images.
pub(super) fn draw(path: &Path, req: &Request, control: &Control) -> Result<(Value, Vec<u8>)> {
    let ws = load(path)?;
    let (h, w) = req.validate(&ws)?;
    let hash = digest(&ws)?;
    let mut measurements = BTreeMap::new();
    let mut panels = BTreeMap::new();
    for src in &ws.sources {
        let mut drawings = req
            .drawings
            .iter()
            .enumerate()
            .filter(|(_, d)| ws.view(&d.view).is_ok_and(|v| v.source == src.id))
            .peekable();
        if drawings.peek().is_none() {
            continue;
        }
        control.check()?;
        let image = source_raster(path, src)?;
        for (i, d) in drawings {
            control.check()?;
            measurements.insert(i, measure(&ws, d, &image, req)?);
            if i < 4 {
                panels.insert(
                    i,
                    Panel::new(&image, ws.view(&d.view)?.window_px, &measurements[&i]),
                );
            }
        }
    }
    let cameras: Vec<_> = measurements.values().map(|m| m.camera.clone()).collect();
    let bases: Vec<_> = cameras.iter().map(|c| c.base.clone()).collect();
    let mut samples = Vec::new();
    let mut pts = Vec::new();
    let mut separation: Option<f64> = None;
    let registered = req.drawings.iter().any(|d| d.pose.is_some());
    let mut rejected = 0;
    let mut worst = 0_f64;
    let mut sum = 0.;
    let mut weak = 0;
    for i in 0..h * w {
        if i % 32 == 0 {
            control.check()?;
        }
        let marks: Vec<_> = measurements
            .values()
            .map(|s| s.samples[i].p.to_array())
            .collect();
        let mut noise = None;
        let point = if cameras.len() > 1 && !registered {
            let observations = bases
                .iter()
                .zip(&marks)
                .map(|(c, m)| (c.id.clone(), *m))
                .collect();
            let (p, a) = crate::cameras::track::from_cameras(&bases, &observations)?;
            separation = Some(a);
            Some(p)
        } else if cameras.len() > 1 {
            let (p, angle, sensitivity) = intersect(&cameras, &marks, None)?;
            noise = Some(sensitivity);
            separation = Some(separation.unwrap_or(0.).max(angle));
            Some(p.to_array())
        } else {
            req.plane_m.map(|z| {
                let (a, b) = cameras[0].ray(measurements[&0].samples[i].p);
                (a + b * z).to_array()
            })
        };
        if let Some(p) = point {
            pts.push(p);
        }
        let mut max_err = 0_f64;
        let mut observations = Vec::new();
        for (&j, s) in &measurements {
            let a = &s.samples[i];
            let projected = point
                .map(|p| s.camera.project(P::from(p)))
                .transpose()?
                .map(|p| p.to_array());
            let (origin, dir) = s.camera.ray(a.p);
            let error = projected.map(|p| a.p.distance(V::from(p)));
            if let Some(e) = error {
                max_err = max_err.max(e);
                sum += e * e;
            }
            weak += usize::from(a.contrast < 12.);
            observations.push(
                json!({"view":s.camera.base.id,"seed_px":req.drawings[j].rows_px[if req.ribbon.is_some(){0}else{i/w}][i%w],
                "ray_origin_m":origin.to_array(),"ray_direction":dir.normalize().to_array(),
                "mark_px":a.p.to_array(),"rgba":a.rgba,"contrast":a.contrast,"near_u8":a.near,
                "projected_px":projected,"error_px":error}),
            );
        }
        worst = worst.max(max_err);
        let conflict = max_err > req.tolerance_px;
        rejected += usize::from(conflict);
        let mut sample =
            json!({"at":[i/w,i%w],"point_m":point,"observations":observations,"conflict":conflict});
        if let Some(s) = noise {
            sample["noise_m_per_px"] = json!(s);
        }
        samples.push(sample);
    }
    let mut pixels = Vec::new();
    for (&j, panel) in &mut panels {
        panel.show(&measurements[&j], &pts, w, req.tolerance_px)?;
    }
    for y in 0..TILE {
        for panel in panels.values() {
            pixels.extend_from_slice(&panel.rgba[y * TILE * 4..(y + 1) * TILE * 4]);
        }
    }
    let png = encode(&pixels, (panels.len() * TILE) as u32, TILE as u32)?;
    let status = if pts.is_empty() {
        "unknown_depth"
    } else if rejected > 0 {
        "conflict"
    } else if h == 1 && req.radius_m.is_none() {
        "curve_only"
    } else {
        "candidate"
    };
    let kind = if cameras.len() > 1 {
        "triangulated"
    } else if pts.is_empty() {
        "unknown"
    } else {
        "assumed_plane"
    };
    let mut report = json!({"workspace":ws.id,"workspace_sha256":hash,"revision":ws.revision,"part":req.part,
        "status":status,"depth":kind,"rows":h,"columns":w,"max_separation_deg":separation,"tolerance_px":req.tolerance_px,
        "conflicts":rejected,"weak_contrast_marks":weak,
        "max_error_px":separation.map(|_|worst),"rms_px":separation.map(|_|(sum/(h*w*cameras.len()) as f64).sqrt()),
        "overlay_views":cameras.iter().take(4).map(|c|&c.base.id).collect::<Vec<_>>(),
        "note":"Cyan rows are image marks. Crosses are projections, red outside tolerance. Common origin, scale, correspondences and camera hints are assumptions. Near-white bytes indicate relative depth within one crop. Colour includes illumination. Full detail returns a proposed document for candidates."});
    if status == "candidate" {
        match document(req, &pts, w, &hash) {
            Ok(doc) if req.detail == Detail::Full => report["document"] = doc,
            Ok(_) => {}
            Err(error) => {
                report["status"] = json!("invalid_geometry");
                report["diagnostic"] = json!(error);
            }
        }
    }
    if req.detail == Detail::Full {
        report["registration"] = json!(
            measurements
                .values()
                .map(|m| {
                    let camera = &m.camera.base;
                    let mut item = json!({"view":camera.id,"yaw_deg":camera.yaw_deg,
                "pitch_deg":camera.pitch_deg,"origin_px":camera.centre_px,
                "px_per_m":camera.scale,"relative_depth":m.depth_info});
                    if registered {
                        item["inverse_m"] = json!(m.camera.inverse_m);
                    }
                    item
                })
                .collect::<Vec<_>>()
        );
        report["samples"] = json!(samples);
    } else if req.detail == Detail::Parts {
        report["samples"] = Page {
            offset: req.offset,
            limit: req.limit,
        }
        .apply(samples)?;
    }
    Ok((report, png))
}
