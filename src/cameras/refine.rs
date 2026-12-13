//! Refit a single image from multiple explicit correspondences. The target
//! never helps triangulate its own landmarks.
use super::{Fit, Grouping, Solution, observations, solve, track::triangulate};
use crate::{
    reference::landmark_camera,
    render::{Camera, View},
};
use glam::{DVec2, DVec3};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{
    Control, Error, Result,
    views::{Role, Visibility, Workspace},
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub view: String,
    /// Fixed donor views for triangulation. Omit for known model points.
    #[serde(default)]
    pub donors: Vec<String>,
    /// Half ranges for yaw and pitch, 0..45 degrees. Zero locks an axis.
    pub search_deg: [f64; 2],
    /// Vertical fields of view to compare with parallel projection.
    #[serde(default)]
    #[schemars(length(max = 8), inner(range(min = 5., max = 110.)))]
    pub lens_trials_deg: Vec<f32>,
    #[schemars(length(min = 4, max = 32))]
    pub landmarks: Vec<Mark>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub name: String,
    /// Target in original source pixels.
    pub pixel: [f64; 2],
    #[serde(default)]
    pub check_only: bool,
    /// Known world position in metres, or supply donor pixels instead.
    #[serde(default)]
    pub point_m: Option<[f64; 3]>,
    #[serde(default)]
    pub donor_px: BTreeMap<String, [f64; 2]>,
}

fn inside(view: &vre_core::views::View, [x, y]: [f64; 2]) -> Result<()> {
    let [l, t, r, b] = view.window_px.map(f64::from);
    if !(l..r).contains(&x) || !(t..b).contains(&y) {
        return Err(Error::range("mark outside its source window").with_target(&view.id));
    }
    Ok(())
}

impl Request {
    pub(crate) fn validate(&self, ws: &Workspace) -> Result<()> {
        let target = ws.view(&self.view)?;
        if target.role != Role::Fit || target.camera.is_none() {
            return Err(
                Error::precondition("target must be a fit view with a camera hypothesis")
                    .with_target(&self.view),
            );
        }
        if target.width().max(target.height()) > 2048 {
            return Err(
                Error::limit("target window exceeds 2048 px per side").with_target(&self.view)
            );
        }
        if self.search_deg.iter().any(|a| !(0. ..=45.).contains(a)) {
            return Err(
                Error::range("search half ranges must be 0..45 degrees").with_target("search_deg")
            );
        }
        if self.lens_trials_deg.len() > 8
            || self
                .lens_trials_deg
                .iter()
                .enumerate()
                .any(|(i, f)| !(5. ..=110.).contains(f) || self.lens_trials_deg[..i].contains(f))
        {
            return Err(Error::range(
                "supply up to eight distinct fields of view in 5..110 degrees",
            )
            .with_target("lens_trials_deg"));
        }
        if self.donors.len() == 1 || self.donors.len() > 32 {
            return Err(Error::range("omit donors or select 2..32").with_target("donors"));
        }
        let mut ids = BTreeSet::new();
        for id in &self.donors {
            let view = ws.view(id)?;
            if id == &self.view
                || !ids.insert(id)
                || view.role != Role::Fit
                || view.visibility != Visibility::Complete
                || view.camera.is_none()
                || view.silhouette.is_none()
            {
                return Err(Error::precondition("use distinct complete fit donors with stored outlines and camera hypotheses, excluding the target").with_target(id));
            }
        }
        if self.landmarks.len() > 32 || self.landmarks.iter().filter(|m| !m.check_only).count() < 4
        {
            return Err(
                Error::range("need at least four fitting marks and at most 32 total")
                    .with_target("landmarks"),
            );
        }
        let mut names = BTreeSet::new();
        for mark in &self.landmarks {
            vre_core::identifier(&mark.name)?;
            if !names.insert(&mark.name) {
                return Err(Error::invalid("duplicate landmark name").with_target(&mark.name));
            }
            inside(target, mark.pixel)?;
            if ids.is_empty() {
                if !mark.donor_px.is_empty()
                    || !mark
                        .point_m
                        .is_some_and(|p| p.iter().all(|v| v.abs() <= 1e6))
                {
                    return Err(Error::range("provide only point_m, within ±1000000 m")
                        .with_target(&mark.name));
                }
            } else {
                if mark.point_m.is_some() || mark.donor_px.len() < 2 {
                    return Err(Error::invalid(
                        "provide only donor_px with at least two observations",
                    )
                    .with_target(&mark.name));
                }
                for (id, &xy) in &mark.donor_px {
                    if !ids.contains(id) {
                        return Err(Error::precondition("unselected donor").with_target(id));
                    }
                    inside(ws.view(id)?, xy)?;
                }
            }
        }
        Ok(())
    }

    fn donors(&self, ws: &Workspace) -> Result<Option<Solution>> {
        if self.donors.is_empty() {
            return Ok(None);
        }
        let fit = Fit {
            views: self.donors.clone(),
            scale: Grouping::View,
            tolerance: 0.03,
            track_px: Default::default(),
        };
        let obs = observations(ws, &fit, |v| {
            Err(Error::precondition("missing donor silhouette").with_target(&v.id))
        })?;
        solve(&obs, fit.tolerance).map(Some)
    }
}

struct Sample {
    p: DVec3,
    q: DVec2,
    check: bool,
    donor_rms: Option<f64>,
}

struct Trial {
    camera: Camera,
    rms: f64,
    check: Option<f64>,
    ambiguous: bool,
    projections: Vec<Option<DVec2>>,
}

impl Trial {
    fn evaluate(camera: Camera, ambiguous: bool, samples: &[Sample]) -> Result<Self> {
        let view = View::fixed(&camera)?;
        let mut sums = [0.; 2];
        let mut counts = [0usize; 2];
        let mut projections = Vec::new();
        for s in samples {
            let v = view.project(s.p.as_vec3());
            let ok = v.is_finite() && view.distance.is_none_or(|d| v.z < d * 0.9999);
            let projected = ok.then(|| v.truncate().as_dvec2());
            projections.push(projected);
            let i = usize::from(s.check);
            counts[i] += 1;
            sums[i] += projected.map_or(f64::INFINITY, |q| q.distance_squared(s.q));
        }
        if !sums[0].is_finite() {
            return Err(
                Error::precondition("fitting mark reaches camera plane").with_target("landmarks")
            );
        }
        Ok(Self {
            camera,
            rms: (sums[0] / counts[0] as f64).sqrt(),
            check: (counts[1] > 0 && sums[1].is_finite())
                .then(|| (sums[1] / counts[1] as f64).sqrt()),
            ambiguous,
            projections,
        })
    }
    fn summary(&self) -> Value {
        json!({"yaw_deg":self.camera.yaw,"pitch_deg":self.camera.pitch,"fov_y_deg":self.camera.fov_y_deg,
        "fit_rms_px":self.rms,"check_rms_px":self.check,"ambiguous":self.ambiguous})
    }
}

/// Solve after the host has verified the source bytes.
pub(crate) fn report(ws: &Workspace, req: &Request, control: &Control) -> Result<Value> {
    let target = ws.view(&req.view)?;
    let hint = target
        .camera
        .ok_or_else(|| Error::precondition("missing camera").with_target(&req.view))?;
    let seed = Camera {
        width: target.width(),
        height: target.height(),
        yaw: hint.yaw_deg as f32,
        pitch: hint.pitch_deg as f32,
        ..Default::default()
    };
    let donors = req.donors(ws)?;
    let mut samples = Vec::new();
    for m in &req.landmarks {
        let (p, donor_rms) = if let Some(solution) = &donors {
            let (point, _) =
                triangulate(solution, &m.donor_px).map_err(|e| e.with_target(&m.name))?;
            let squares = solution
                .cameras
                .iter()
                .filter_map(|c| {
                    m.donor_px
                        .get(&c.id)
                        .map(|&px| DVec2::from(c.project(point)).distance_squared(px.into()))
                })
                .sum::<f64>();
            (point, Some((squares / m.donor_px.len() as f64).sqrt()))
        } else {
            (
                m.point_m
                    .ok_or_else(|| Error::invalid("missing model point"))?,
                None,
            )
        };
        let p = DVec3::from(p);
        let q = DVec2::from(target.to_crop(m.pixel, 1.));
        if samples
            .iter()
            .any(|other: &Sample| other.p == p || other.q == q)
        {
            return Err(Error::invalid("duplicate world or target mark").with_target(&m.name));
        }
        samples.push(Sample {
            p,
            q,
            check: m.check_only,
            donor_rms,
        });
    }
    let fit: Vec<_> = samples
        .iter()
        .filter(|s| !s.check)
        .map(|s| (s.p, s.q))
        .collect();
    let total = req.lens_trials_deg.len() as u64 + 2;
    let run = |i: u64, range, fov| {
        control.step("refine camera", i, Some(total))?;
        let (camera, tie) = landmark_camera(&seed, range, &fit, fov, control)?;
        Trial::evaluate(camera, tie, &samples)
    };
    let baseline = run(0, [0., 0.], None)?;
    let mut trials = vec![run(1, req.search_deg, None)?];
    for (i, &fov) in req.lens_trials_deg.iter().enumerate() {
        trials.push(run(i as u64 + 2, req.search_deg, Some(fov))?);
    }
    control.step("refine camera", total, Some(total))?;
    let selected = trials
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.rms.total_cmp(&b.rms))
        .unwrap()
        .0;
    let best = &trials[selected];
    let mut warnings = Vec::new();
    if best.ambiguous {
        warnings.push("multiple poses fit nearly equally well");
    }
    if trials
        .iter()
        .enumerate()
        .any(|(i, t)| i != selected && t.rms - best.rms <= 0.25)
    {
        warnings.push("different lenses agree within 0.25 px on fitting marks");
    }
    if req
        .search_deg
        .into_iter()
        .zip([
            (best.camera.yaw - seed.yaw).abs(),
            (best.camera.pitch - seed.pitch).abs(),
        ])
        .any(|(range, d)| range > 0. && d as f64 >= range - 0.001)
    {
        warnings.push("pose reached a search bound");
    }
    match best.check {
        None if samples.iter().any(|s| s.check) => {
            warnings.push("a check mark reaches the camera plane")
        }
        None => warnings.push("no independent check marks"),
        Some(e)
            if baseline.check.is_some_and(|b| e > b + 1e-4)
                || trials[0].check.is_some_and(|b| e > b + 1e-4) =>
        {
            warnings.push("check error increased against seed or parallel fit")
        }
        _ => (),
    }
    if donors.as_ref().is_some_and(|s| !s.inconsistent.is_empty()) {
        warnings.push("donor silhouettes disagree with the fitted box");
    }
    let marks: Vec<_> = samples
        .iter()
        .zip(&req.landmarks)
        .zip(&best.projections)
        .map(|((s, m), q)| {
            json!({
                "name": m.name,
                "check_only": s.check,
                "point": s.p.to_array(),
                "observed_px": m.pixel,
                "predicted_px": q.map(|p|target.to_source(p.to_array(),1.)),
                "error_px": q.map(|p|p.distance(s.q)),
                "donor_rms_px": s.donor_rms,
            })
        })
        .collect();
    Ok(json!({
        "workspace": ws.id,
        "revision": ws.revision,
        "source": target.source,
        "view": req.view,
        "window_px": target.window_px,
        "frame": if donors.is_some() {"relative_box_center"} else {"model_m"},
        "donors": req.donors,
        "inconsistent_donors": donors.as_ref().map(|s|&s.inconsistent),
        "seed": baseline.summary(),
        "seed_camera": baseline.camera,
        "trials": trials.iter().map(Trial::summary).collect::<Vec<_>>(),
        "selected": selected,
        "camera": best.camera,
        "landmarks": marks,
        "warnings": warnings,
        "note": "Proposal only. Camera fits the target crop. Inspect check marks and framing before use."
    }))
}

#[cfg(test)]
mod tests;
