//! Camera resection from declared semantic correspondences. No pixel or
//! grade can establish which two features correspond without an annotation.
mod lenses;
pub(crate) use lenses::landmark_camera;
mod spans;
use super::{Review, Target};
use crate::render::{self, Camera, Mode, View};
use glam::{DVec2, DVec3, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
pub(super) use spans::Tracked;
pub use spans::{SpanMeasurement, Tracking};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{Error, Project, Result, Scene};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    pub version: u32,
    /// Source label for provenance only. VRE never resolves a URI or path here.
    pub source: String,
    pub rights: String,
    pub intent: String,
    /// Initial camera, reference ID, asset ID, SHA-256, segmentation and crops.
    pub review: Review,
    /// Half widths around camera yaw and pitch. Zero locks an axis.
    pub search_deg: [f64; 2],
    /// Compare a constrained orthographic fit with up to eight vertical fields
    /// of view. Leave empty to fit only the seed projection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8), inner(range(min = 5.0, max = 110.0)))]
    pub lens_trials_deg: Vec<f32>,
    /// Optional pairs of landmark names to measure after fitting. Never affect the solve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 64))]
    pub spans: Vec<[String; 2]>,
    /// Reserve this image border around all projected vertices.
    #[serde(default)]
    pub padding_px: Option<u32>,
    #[schemars(length(min = 4, max = 64))]
    pub landmarks: Vec<Landmark>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Landmark {
    pub name: String,
    /// Stable mesh ID.
    pub part: String,
    /// Position in the evaluated world-axis bounding box. Default is its center.
    #[serde(default = "center")]
    pub fraction: [f64; 3],
    /// Continuous coordinates from the top left of the original image.
    pub pixel: [f64; 2],
    /// Measure this point without using it to estimate the camera.
    #[serde(default)]
    pub check_only: bool,
}
fn center() -> [f64; 3] {
    [0.5; 3]
}

#[derive(Serialize, Debug)]
pub struct Alignment {
    pub revision: u64,
    pub source: String,
    pub rights: String,
    pub intent: String,
    pub projection: &'static str,
    pub seed_rms_px: f64,
    pub fit_rms_px: f64,
    pub seed_check_rms_px: Option<f64>,
    pub check_rms_px: Option<f64>,
    pub landmarks: Vec<Residual>,
    pub warnings: Vec<String>,
    /// All lens hypotheses. Only the fitting points influence selection.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lens_trials: Vec<LensTrial>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<SpanMeasurement>,
    /// Positive means the selected lens increased the held-out error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_delta_vs_orthographic_px: Option<f64>,
    /// Pass directly to compare. The framing is fixed across edits.
    pub comparison: Review,
}

#[derive(Serialize, Debug)]
pub struct LensTrial {
    pub camera: Camera,
    pub fit_rms_px: f64,
    pub check_rms_px: Option<f64>,
    pub ambiguous: bool,
    pub selected: bool,
    /// Projected lengths in the same order as the requested landmark pairs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spans_px: Vec<f64>,
}

#[derive(Serialize, Debug)]
pub struct Residual {
    pub name: String,
    pub part: String,
    pub check_only: bool,
    pub observed_px: [f64; 2],
    pub projected_px: [f64; 2],
    pub error_px: f64,
    pub visible_part_pixels: usize,
}

#[derive(Clone, Copy)]
struct Point {
    world: DVec3,
    image: DVec2,
}

fn points(scene: &Scene, c: &Camera, landmarks: &[Landmark]) -> Result<Vec<Point>> {
    let mut names = BTreeSet::new();
    let mut bounds = BTreeMap::new();
    let mut result = Vec::new();
    for lm in landmarks {
        let [x, y] = lm.pixel;
        if lm.name.trim().is_empty()
            || lm.name.len() > 80
            || !names.insert(&lm.name)
            || !(0.0..c.width as f64).contains(&x)
            || !(0.0..c.height as f64).contains(&y)
            || lm.fraction.iter().any(|f| !(0.0..=1.0).contains(f))
        {
            return Err(
                "landmarks need unique names (1..80 bytes), in-frame pixels and fractions in [0,1]"
                    .into(),
            );
        }
        let mesh = scene
            .parts
            .iter()
            .find(|p| p.id == lm.part)
            .and_then(|p| p.mesh.as_ref())
            .ok_or_else(|| Error::not_found("landmark mesh", &lm.part))?;
        let (lo, hi) = *bounds.entry(&lm.part).or_insert_with(|| {
            mesh.positions
                .iter()
                .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), &v| {
                    let p = Vec3::from(v).as_dvec3();
                    (a.min(p), b.max(p))
                })
        });
        result.push(Point {
            world: lo + (hi - lo) * DVec3::from(lm.fraction),
            image: DVec2::from(lm.pixel),
        });
    }
    Ok(result)
}

#[derive(Clone, Copy)]
struct Fit {
    angles: DVec2,
    target: DVec3,
    scale: f64,
    mse: f64,
}

// At each pose solve translation and a single positive magnification analytically.
// Centering keeps the solve independent of the scene origin and world scale.
fn orthographic(points: &[Point], camera: &Camera, range: DVec2) -> Result<(Fit, bool)> {
    let n = points.len() as f64;
    let mean_world = points.iter().map(|p| p.world).sum::<DVec3>() / n;
    let mean_image = points.iter().map(|p| p.image).sum::<DVec2>() / n;
    let centered: Vec<_> = points
        .iter()
        .map(|p| Point {
            world: p.world - mean_world,
            image: p.image - mean_image,
        })
        .collect();
    validate_shape(&centered)?;
    let extent = center_extent(&centered);
    let half = DVec2::new(camera.width as f64, camera.height as f64) * 0.5;
    let evaluate = |angles: DVec2| -> Option<Fit> {
        let (sy, cy) = angles.x.to_radians().sin_cos();
        let (sp, cp) = angles.y.to_radians().sin_cos();
        let right = DVec3::new(cy, 0., -sy);
        let down = DVec3::new(sy * sp, -cp, cy * sp);
        let project = |v: DVec3| DVec2::new(v.dot(right), v.dot(down));
        let (mut covariance, mut variance) = (0., 0.);
        for p in &centered {
            let at = project(p.world);
            covariance += at.dot(p.image);
            variance += at.length_squared();
        }
        if covariance <= 0. || variance <= extent.0 * 1e-10 {
            return None;
        }
        let scale = covariance / variance;
        let offset = (half - mean_image) / scale;
        let target = mean_world + right * offset.x + down * offset.y;
        let mse = centered
            .iter()
            .map(|p| (project(p.world) * scale - p.image).length_squared())
            .sum::<f64>()
            / n;
        Some(Fit {
            angles,
            target,
            scale,
            mse,
        })
    };
    search(camera, range, evaluate)
}

fn validate_shape(centered: &[Point]) -> Result<()> {
    let extent = center_extent(centered);
    if extent.0 <= 0.
        || extent.1 < 1.
        || !centered.iter().any(|p| {
            centered
                .iter()
                .any(|q| p.world.cross(q.world).length() > extent.0 * 1e-5)
        })
        || !centered.iter().any(|p| {
            centered
                .iter()
                .any(|q| p.image.perp_dot(q.image).abs() > extent.1 * 1e-5)
        })
    {
        return Err("landmarks must span a non-collinear shape in both model and reference".into());
    }
    Ok(())
}

fn search(
    camera: &Camera,
    range: DVec2,
    evaluate: impl Fn(DVec2) -> Option<Fit>,
) -> Result<(Fit, bool)> {
    let seed = DVec2::new(camera.yaw.into(), camera.pitch.into());
    let mut grid = Vec::new();
    for i in -8..=8 {
        for j in -8..=8 {
            if (i != 0 && range.x == 0.) || (j != 0 && range.y == 0.) {
                continue;
            }
            let angles = seed + range * DVec2::new(i as f64, j as f64) / 8.;
            if let Some(fit) = evaluate(angles) {
                grid.push(fit);
            }
        }
    }
    let mut best = *grid
        .iter()
        .min_by(|a, b| a.mse.total_cmp(&b.mse))
        .ok_or_else(|| {
            vre_core::Error::precondition(
                "no positive camera scale, check landmark order or pose range",
            )
        })?;
    let mut step = range / 8.;
    for _ in 0..12 {
        let around = best.angles;
        step *= 0.5;
        for i in -1..=1 {
            for j in -1..=1 {
                let a = around + step * DVec2::new(i as f64, j as f64);
                if (a - seed).abs().cmple(range).all()
                    && let Some(candidate) = evaluate(a)
                    && candidate.mse < best.mse
                {
                    best = candidate;
                }
            }
        }
    }
    let ambiguous = grid
        .iter()
        .any(|v| (v.angles - best.angles).length() >= 10. && v.mse.sqrt() <= best.mse.sqrt() + 1.);
    Ok((best, ambiguous))
}

fn center_extent(points: &[Point]) -> (f64, f64) {
    points.iter().fold((0., 0.), |(a, b), p| {
        (
            a.max(p.world.length_squared()),
            b.max(p.image.length_squared()),
        )
    })
}

fn projected(view: &View, p: Point) -> DVec2 {
    let at = view.project(p.world.as_vec3());
    // An AABB landmark can be closer than every vertex of a rotated mesh.
    if view.distance.is_some_and(|d| at.z >= d * 0.9999) {
        return DVec2::NAN;
    }
    at.truncate().as_dvec2()
}
fn rms(view: &View, points: &[Point]) -> f64 {
    (points
        .iter()
        .map(|&p| projected(view, p).distance_squared(p.image))
        .sum::<f64>()
        / points.len() as f64)
        .sqrt()
}

/// Keep the solved pose. Reduce magnification only if the projected extent
/// exceeds the usable frame and move the center just enough to contain it.
fn contain(scene: &Scene, camera: &mut Camera, padding: u32) -> Result<bool> {
    let v = View::new(scene, camera)?;
    let limit = DVec2::new(camera.width as f64, camera.height as f64) * 0.5 - padding as f64;
    let mut lo = DVec2::INFINITY;
    let mut hi = DVec2::NEG_INFINITY;
    for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
        for &xyz in &mesh.positions {
            let at = v.to_view(Vec3::from(xyz) - v.center).truncate().as_dvec2();
            lo = lo.min(at);
            hi = hi.max(at);
        }
    }
    let scale = (2. * limit / (hi - lo)).min_element().min(v.scale as f64);
    let extent = limit / scale;
    let shift = DVec2::ZERO.max(hi - extent).min(lo + extent);
    if scale == v.scale as f64 && shift == DVec2::ZERO {
        return Ok(false);
    }
    camera.target = Some((v.center + v.right * shift.x as f32 + v.up * shift.y as f32).to_array());
    camera.span = Some((camera.height as f64 / scale) as f32);
    Ok(true)
}

/// Validate the caller's original PNG and solve a bounded camera without modifying the project.
pub fn register(project: &Project, png: &[u8], spec: &Registration) -> Result<Alignment> {
    Ok(solve_registration(project, png, spec)?.0)
}

/// The annotated PNG is separate from the untouched project render.
pub struct Diagnostic {
    pub alignment: Alignment,
    pub primary: Vec<u8>,
    pub sheet: Vec<u8>,
}

/// Fit and render a paired evidence sheet without writing files.
pub fn diagnose(project: &Project, png: &[u8], spec: &Registration) -> Result<Diagnostic> {
    let (alignment, target) = solve_registration(project, png, spec)?;
    let frame = render::render(&project.scene()?, &alignment.comparison.camera)?;
    let sheet = super::image::landmarks(&target, &frame, &alignment)?;
    Ok(Diagnostic {
        alignment,
        primary: frame.png()?,
        sheet,
    })
}

fn residuals(
    scene: &Scene,
    view: &View,
    all: &[Point],
    annotations: &[Landmark],
    visibility: &[usize],
) -> Vec<Residual> {
    all.iter()
        .zip(annotations)
        .map(|(&p, lm)| {
            let at = projected(view, p);
            let idx = scene
                .parts
                .iter()
                .position(|v| v.id == lm.part)
                .expect("validated landmark");
            Residual {
                name: lm.name.clone(),
                part: lm.part.clone(),
                check_only: lm.check_only,
                observed_px: lm.pixel,
                projected_px: at.to_array(),
                error_px: at.distance(p.image),
                visible_part_pixels: visibility[idx],
            }
        })
        .collect()
}

fn solve_registration(
    project: &Project,
    png: &[u8],
    spec: &Registration,
) -> Result<(Alignment, Target)> {
    let review = &spec.review;
    let seed = &review.camera;
    let [yaw, pitch] = spec.search_deg;
    render::validate_camera(seed)?;
    if spec.version != 1
        || review.asset.is_none()
        || review.sha256.is_none()
        || [&spec.source, &spec.rights, &spec.intent]
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 1024)
    {
        return Err("registration v1 requires asset, SHA-256, source, rights and intent (1..1024 bytes each)".into());
    }
    if !(0.0..=90.0).contains(&yaw)
        || !(0.0..=60.0).contains(&pitch)
        || !(-360.0..=360.0).contains(&seed.yaw)
        || seed.pitch.abs() as f64 + pitch > 90.
        || !(4..=64).contains(&spec.landmarks.len())
        || review.tracking.is_some()
        || review.preview.is_some()
        || !review.candidates.is_empty()
    {
        return Err("expected 4..64 landmarks, no edit trials or tracking, seed yaw within ±360°, ranges 0..90° and 0..60° within pitch limits".into());
    }
    if spec.lens_trials_deg.len() > 8 {
        return Err(Error::limit("at most eight lens trials").with_target("lens_trials_deg"));
    }
    if !spec.lens_trials_deg.is_empty() && seed.fov_y_deg.is_some() {
        return Err(
            Error::invalid("lens trials need an orthographic seed").with_target("lens_trials_deg")
        );
    }
    for (i, fov) in spec.lens_trials_deg.iter().enumerate() {
        if !(5.0..=110.).contains(fov) {
            return Err(Error::range(
                "lens trials require vertical fields of view in 5..=110 degrees",
            )
            .with_target("lens_trials_deg"));
        }
        if spec.lens_trials_deg[..i].contains(fov) {
            return Err(
                Error::invalid("lens trials require distinct fields of view")
                    .with_target("lens_trials_deg"),
            );
        }
    }
    review.verify(project, png)?;
    if spec
        .padding_px
        .is_some_and(|p| p >= seed.width.min(seed.height) / 2)
    {
        return Err("padding must be less than half the shorter image side".into());
    }
    let target = Target::read(png, review)?;
    let scene = project.scene()?;
    let all = points(&scene, seed, &spec.landmarks)?;
    let spans = spans::resolve(&spec.landmarks, &spec.spans, &all)?;
    let mut fit = Vec::new();
    let mut check = Vec::new();
    for (i, (&point, lm)) in all.iter().zip(&spec.landmarks).enumerate() {
        if all[..i]
            .iter()
            .any(|other| other.world == point.world || other.image == point.image)
        {
            return Err("landmarks must have distinct model and image positions".into());
        }
        if lm.check_only {
            check.push(point);
        } else {
            fit.push(point);
        }
    }
    if fit.len() < 4 {
        return Err("at least four fitting landmarks required".into());
    }
    let start = View::new(&scene, seed)?;
    let range = DVec2::from(spec.search_deg);
    let mut comparison = review.clone();
    if !spans.is_empty() {
        comparison.tracking = Some(Tracking {
            landmarks: spec.landmarks.clone(),
            spans: spec.spans.clone(),
            max_span_increase_px: None,
        });
    }
    let mut lens_trials = Vec::new();
    let (ambiguous, constrained) = if !spec.lens_trials_deg.is_empty() || seed.fov_y_deg.is_some() {
        let selection = lenses::select(&scene, spec, &fit, &check, &spans)?;
        comparison.camera = selection.camera;
        lens_trials = selection.trials;
        (selection.ambiguous, false)
    } else {
        let (solution, ambiguous) = orthographic(&fit, seed, range)?;
        comparison.camera = Camera {
            yaw: solution.angles.x as f32,
            pitch: solution.angles.y as f32,
            zoom: 1.,
            span: Some((seed.height as f64 / solution.scale) as f32),
            target: Some(solution.target.as_vec3().to_array()),
            ..seed.clone()
        };
        let constrained = if let Some(px) = spec.padding_px {
            contain(&scene, &mut comparison.camera, px)?
        } else {
            false
        };
        (ambiguous, constrained)
    };
    let view = View::new(&scene, &comparison.camera)?;
    let frame = render::render(
        &scene,
        &Camera {
            mode: Mode::Ids,
            ..comparison.camera.clone()
        },
    )?;
    let mut visibility = vec![0usize; scene.parts.len()];
    let mut touches_edge = false;
    let w = seed.width as usize;
    for (i, p) in frame.owners().enumerate() {
        if let Some(idx) = p {
            visibility[idx] += 1;
            touches_edge |=
                i % w == 0 || i % w == w - 1 || i < w || i >= w * (seed.height as usize - 1);
        }
    }
    if visibility.iter().all(|n| *n == 0) {
        return Err(vre_core::Error::precondition(
            "no visible geometry after fitting",
        ));
    }
    let landmarks = residuals(&scene, &view, &all, &spec.landmarks, &visibility);
    let mut warnings = Vec::new();
    if constrained {
        warnings.push("framing adjusted to preserve the requested border".into());
    }
    if ambiguous {
        warnings.push("multiple coarse poses within 1 px RMS, inspect another angle".into());
    }
    if touches_edge {
        warnings.push("geometry reaches the frame edge, inspect cropping".into());
    }
    if landmarks.iter().any(|r| r.visible_part_pixels == 0) {
        warnings.push("a landmark mesh has no visible pixels".into());
    }
    let delta = DVec2::new(
        (comparison.camera.yaw - seed.yaw).into(),
        (comparison.camera.pitch - seed.pitch).into(),
    )
    .abs();
    if (yaw > 0. && yaw - delta.x < 0.01) || (pitch > 0. && pitch - delta.y < 0.01) {
        warnings.push("fit reached an angular limit".into());
    }
    let seed_rms_px = rms(&start, &fit);
    let fit_rms_px = rms(&view, &fit);
    if !seed_rms_px.is_finite()
        || !fit_rms_px.is_finite()
        || landmarks.iter().any(|p| !p.error_px.is_finite())
    {
        return Err(
            Error::precondition("invalid projected landmarks, check camera plane")
                .with_target("camera"),
        );
    }
    let seed_check_rms_px = (!check.is_empty()).then(|| rms(&start, &check));
    let check_rms_px = (!check.is_empty()).then(|| rms(&view, &check));
    if fit_rms_px > seed_rms_px {
        warnings.push("fit error increased after framing constraints".into());
    }
    if seed_check_rms_px.is_some_and(|v| !v.is_finite()) {
        return Err(
            Error::precondition("invalid check landmarks, check camera plane")
                .with_target("camera"),
        );
    }
    let mut check_delta_vs_orthographic_px = None;
    if let Some(baseline) = lens_trials.first().filter(|l| l.camera.fov_y_deg.is_none()) {
        check_delta_vs_orthographic_px = check_rms_px
            .zip(baseline.check_rms_px)
            .map(|(e, base)| e - base);
        if check_delta_vs_orthographic_px.is_some_and(|delta| delta > 0.) {
            warnings.push(
                "selected lens worsened check error against the constrained orthographic fit"
                    .into(),
            );
        }
        if lens_trials
            .iter()
            .any(|trial| !trial.selected && trial.fit_rms_px <= fit_rms_px + 1.)
        {
            warnings.push("competing lens fits within 1 px RMS, focal length is uncertain".into());
        }
    }
    if check_rms_px > seed_check_rms_px {
        warnings
            .push("check error increased, inspect model proportions and camera assumptions".into());
    }
    if check.is_empty() {
        warnings.push("no independent check points".into());
    }
    Ok((
        Alignment {
            revision: project.revision(),
            source: spec.source.clone(),
            rights: spec.rights.clone(),
            intent: spec.intent.clone(),
            projection: if comparison.camera.fov_y_deg.is_some() {
                "estimated perspective, no roll or distortion, no physical scale inferred"
            } else {
                "estimated orthographic, no roll, no physical scale inferred"
            },
            spans: spans
                .iter()
                .enumerate()
                .map(|(i, s)| s.measure(i, &view, &lens_trials))
                .collect(),
            check_delta_vs_orthographic_px,
            lens_trials,
            seed_rms_px,
            fit_rms_px,
            seed_check_rms_px,
            check_rms_px,
            landmarks,
            warnings,
            comparison,
        },
        target,
    ))
}
