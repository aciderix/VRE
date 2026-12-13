//! Constrained orthographic and pinhole fits. For each pose and lens the
//! inner problem has just one free variable after solving the lateral shift.
use super::{Fit, LensTrial, Point, Registration, rms, search, validate_shape};
use crate::render::{Camera, View};
use glam::{DVec2, DVec3};
use vre_core::{Error, Result, Scene};

pub(super) struct Selection {
    pub camera: Camera,
    pub ambiguous: bool,
    pub trials: Vec<LensTrial>,
}

struct Basis {
    right: DVec3,
    down: DVec3,
    eye: DVec3,
}

impl Basis {
    fn new(angles: DVec2) -> Self {
        let (sy, cy) = angles.x.to_radians().sin_cos();
        let (sp, cp) = angles.y.to_radians().sin_cos();
        Self {
            right: DVec3::new(cy, 0., -sy),
            down: DVec3::new(sy * sp, -cp, cy * sp),
            eye: DVec3::new(sy * cp, sp, cy * cp),
        }
    }

    fn project(&self, p: DVec3) -> DVec3 {
        DVec3::new(p.dot(self.right), p.dot(self.down), p.dot(self.eye))
    }
}

struct Problem {
    origin: DVec3,
    points: Vec<Point>,
    /// Reciprocal focal length in pixels. Zero gives parallel rays.
    inv_focal: f64,
    /// Available half-width and height, after reserving the frame border.
    limits: Option<DVec2>,
    /// Compact set of vertices supporting the camera and sensor planes.
    support: Vec<DVec3>,
}

// For s pixels/metre at the target, a vertex projects to
// (s * xy + shift) / (1 - s * z / focal). Its four image inequalities
// become linear restrictions on shift, each with a single extreme vertex.
fn restrictions(p: DVec3, inv: f64, limits: Option<DVec2>) -> [f64; 5] {
    let z = p.z * inv;
    let limit = limits.unwrap_or_default() * z;
    [
        z,
        limit.x - p.x,
        limit.x + p.x,
        limit.y - p.y,
        limit.y + p.y,
    ]
}

impl Problem {
    /// Find the five actual support vertices for the proposed camera.
    fn extend_support(&mut self, scene: &Scene, angles: DVec2) -> bool {
        let axes = Basis::new(angles);
        let mut peaks = [f64::NEG_INFINITY; 5];
        let mut extreme = [DVec3::ZERO; 5];
        for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
            for &xyz in &mesh.positions {
                let v = DVec3::from(xyz.map(f64::from)) - self.origin;
                let r = restrictions(axes.project(v), self.inv_focal, self.limits);
                for i in 0..5 {
                    if r[i] > peaks[i] {
                        peaks[i] = r[i];
                        extreme[i] = v;
                    }
                }
            }
        }
        let count = self.support.len();
        for p in extreme {
            if !self.support.contains(&p) {
                self.support.push(p);
            }
        }
        self.support.len() > count
    }

    fn pose(&self, angles: DVec2) -> Option<Fit> {
        let axes = Basis::new(angles);
        let mut peaks = [f64::NEG_INFINITY; 5];
        for &p in &self.support {
            let r = restrictions(axes.project(p), self.inv_focal, self.limits);
            for (bound, value) in peaks.iter_mut().zip(r) {
                *bound = bound.max(value);
            }
        }
        let mut samples = [DVec3::ZERO; 64];
        let samples = &mut samples[..self.points.len()];
        let mut radius = 0f64;
        for (sample, pt) in samples.iter_mut().zip(&self.points) {
            *sample = axes.project(pt.world);
            radius = radius.max(sample.truncate().length());
            peaks[0] = peaks[0].max(sample.z * self.inv_focal);
        }
        if radius <= 0. {
            return None;
        }
        let low = DVec2::new(peaks[1], peaks[3]);
        let high = DVec2::new(peaks[2], peaks[4]);
        let mut max_scale = if peaks[0] > 0. {
            0.999 / peaks[0]
        } else {
            f64::INFINITY
        };
        if let Some(half) = self.limits {
            let width = low + high;
            if width.x > 0. {
                max_scale = max_scale.min(2. * half.x / width.x);
            }
            if width.y > 0. {
                max_scale = max_scale.min(2. * half.y / width.y);
            }
        }
        // Search only physically meaningful positive scales. Limit the
        // unconstrained search using the maximum observed image extent.
        let diameter = self
            .points
            .iter()
            .map(|p| p.image.length())
            .fold(0., f64::max);
        max_scale = max_scale.min(8. * diameter / radius);
        if !max_scale.is_finite() || max_scale <= 0. {
            return None;
        }
        let loss = |s: f64| {
            let mut numerator = DVec2::ZERO;
            let mut denominator = 0.;
            for (p, pt) in samples.iter().zip(&self.points) {
                let w = 1. / (1. - s * p.z * self.inv_focal);
                numerator += (pt.image - p.truncate() * (w * s)) * w;
                denominator += w * w;
            }
            let mut shift = numerator / denominator;
            if let Some(half) = self.limits {
                shift = shift.max(low * s - half).min(half - high * s);
            }
            let mut squared = 0.;
            for (p, pt) in samples.iter().zip(&self.points) {
                let at = (p.truncate() * s + shift) / (1. - s * p.z * self.inv_focal);
                squared += at.distance_squared(pt.image);
            }
            (squared / samples.len() as f64, shift)
        };
        // Bounded 1-D search, including the endpoint where a border is tight.
        let (mut lo, mut hi) = (0., max_scale);
        for _ in 0..42 {
            let step = (hi - lo) / 3.;
            if loss(lo + step).0 < loss(hi - step).0 {
                hi -= step;
            } else {
                lo += step;
            }
        }
        let scale = (lo + hi) * 0.5;
        let (mse, shift) = loss(scale);
        if !mse.is_finite() || scale < max_scale * 1e-7 {
            return None;
        }
        let target = self.origin - (axes.right * shift.x + axes.down * shift.y) / scale;
        Some(Fit {
            angles,
            target,
            scale,
            mse,
        })
    }

    fn solve(&mut self, scene: &Scene, seed: &Camera, range: DVec2) -> Result<(Fit, bool)> {
        let mut angles = DVec2::new(seed.yaw.into(), seed.pitch.into());
        self.extend_support(scene, angles);
        // Only a handful of vertices constrain the optimum. Add missing
        // extrema after each search. Always finish with exact bounds at the
        // selected pose, even when the last iteration adds new constraints.
        let mut ambiguous = false;
        for _ in 0..5 {
            let (best, tie) = search(seed, range, |a| self.pose(a))?;
            angles = best.angles;
            ambiguous = tie;
            if !self.extend_support(scene, angles) {
                return Ok((best, tie));
            }
        }
        Ok((
            self.pose(angles).ok_or_else(|| {
                Error::precondition("no admissible framing").with_target("camera")
            })?,
            ambiguous,
        ))
    }
}

pub(super) fn select(
    scene: &Scene,
    spec: &Registration,
    fit: &[Point],
    check: &[Point],
    spans: &[super::spans::Span],
) -> Result<Selection> {
    let seed = &spec.review.camera;
    let half = DVec2::new(seed.width as f64, seed.height as f64) * 0.5;
    let origin = fit.iter().map(|p| p.world).sum::<DVec3>() / fit.len() as f64;
    let mean = fit.iter().map(|p| p.image).sum::<DVec2>() / fit.len() as f64;
    let centered = |off| {
        fit.iter()
            .map(|p| Point {
                world: p.world - origin,
                image: p.image - off,
            })
            .collect::<Vec<_>>()
    };
    validate_shape(&centered(mean))?;
    let mut trials = Vec::new();
    for fov in std::iter::once(seed.fov_y_deg).chain(spec.lens_trials_deg.iter().copied().map(Some))
    {
        let inv_focal = fov.map_or(0., |deg| (0.5 * (deg as f64).to_radians()).tan() / half.y);
        let mut problem = Problem {
            origin,
            inv_focal,
            points: centered(half),
            limits: spec.padding_px.map(|px| half - (px as f64 + 0.001)),
            support: Vec::new(),
        };
        let (solution, ambiguous) = problem.solve(scene, seed, DVec2::from(spec.search_deg))?;
        let camera = Camera {
            fov_y_deg: fov,
            yaw: solution.angles.x as f32,
            pitch: solution.angles.y as f32,
            zoom: 1.,
            span: Some((seed.height as f64 / solution.scale) as f32),
            target: Some(solution.target.as_vec3().to_array()),
            ..seed.clone()
        };
        let view = View::new(scene, &camera)?;
        let fit_rms_px = rms(&view, fit);
        let check_rms_px = (!check.is_empty()).then(|| rms(&view, check));
        if !fit_rms_px.is_finite() || check_rms_px.is_some_and(|e| !e.is_finite()) {
            return Err(Error::precondition(
                "invalid projected landmarks in lens trial, check camera plane",
            )
            .with_target("lens_trials_deg"));
        }
        trials.push(LensTrial {
            camera,
            fit_rms_px,
            check_rms_px,
            ambiguous,
            selected: false,
            spans_px: spans.iter().map(|s| s.length(&view)).collect(),
        });
    }
    let best = trials
        .iter_mut()
        .min_by(|a, b| a.fit_rms_px.total_cmp(&b.fit_rms_px))
        .expect("seed projection is present");
    best.selected = true;
    Ok(Selection {
        camera: best.camera.clone(),
        ambiguous: best.ambiguous,
        trials,
    })
}

/// Resection before a mesh exists. Reuse the registration objective without
/// scene containment. Only the fitting points enter the pose or lens search.
pub(crate) fn landmark_camera(
    seed: &Camera,
    range: [f64; 2],
    fit: &[(DVec3, DVec2)],
    fov: Option<f32>,
    control: &vre_core::Control,
) -> Result<(Camera, bool)> {
    let n = fit.len() as f64;
    let origin = fit.iter().map(|(p, _)| p).sum::<DVec3>() / n;
    let mean = fit.iter().map(|(_, q)| q).sum::<DVec2>() / n;
    let half = DVec2::new(seed.width as f64, seed.height as f64) * 0.5;
    let centered = |offset| {
        fit.iter()
            .map(|&(p, q)| Point {
                world: p - origin,
                image: q - offset,
            })
            .collect::<Vec<_>>()
    };
    validate_shape(&centered(mean))?;
    let problem = Problem {
        origin,
        inv_focal: fov.map_or(0., |deg| (0.5 * (deg as f64).to_radians()).tan() / half.y),
        points: centered(half),
        limits: None,
        support: Vec::new(),
    };
    let result = search(seed, range.into(), |angles| {
        if angles.y.abs() > 90. || control.check().is_err() {
            return None;
        }
        problem.pose(angles)
    });
    control.check()?;
    let (solution, ambiguous) = result?;
    let camera = Camera {
        fov_y_deg: fov,
        yaw: solution.angles.x as f32,
        pitch: solution.angles.y as f32,
        span: Some((seed.height as f64 / solution.scale) as f32),
        target: Some(solution.target.as_vec3().to_array()),
        ..seed.clone()
    };
    camera.validate()?;
    Ok((camera, ambiguous))
}
