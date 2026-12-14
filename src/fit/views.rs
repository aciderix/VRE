//! Constrained fitting of one VCL control to projected dimensions.
pub mod ovals;

use crate::{
    Edit, assembly,
    render::{Camera, View},
};
use glam::{DVec2, Vec2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use vre_core::{Change, Control, Error, Part, Project, Result, Scene};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub key: String,
    /// Increasing control bounds including the current value.
    pub bounds: [f32; 2],
    #[schemars(length(min = 2, max = 12))]
    pub observations: Vec<Observation>,
    /// Expanded mesh IDs that must remain identical.
    #[serde(default)]
    #[schemars(length(max = 16))]
    pub protect: Vec<String>,
    /// Require one connected assembly without crossings or unresolved pairs.
    #[schemars(range(min = 0., max = 0.05))]
    pub guard_m: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub id: String,
    pub part: String,
    /// Fixed framing requires target and span.
    pub camera: Camera,
    /// Width and height in pixels. Use null to skip one axis.
    pub span_px: [Option<f64>; 2],
}

fn mesh<'a>(scene: &'a Scene, id: &str) -> Result<&'a Part> {
    scene
        .parts
        .iter()
        .find(|p| p.id == id && p.mesh.is_some())
        .ok_or_else(|| Error::not_found("mesh part", id))
}

struct Sample {
    spans: Vec<[f64; 2]>,
    offsets: Vec<f64>,
    errors: Vec<f64>,
    rms: f64,
}

fn sample(
    scene: &Scene,
    obs: &[Observation],
    centers: Option<&[DVec2]>,
    control: &Control,
) -> Result<Sample> {
    let mut spans = Vec::new();
    let mut offsets = Vec::new();
    let mut errors = Vec::new();
    for (index, o) in obs.iter().enumerate() {
        control.check()?;
        let part = mesh(scene, &o.part)?;
        // Only perspective cameras need the scene-wide near-plane check.
        let view = if o.camera.fov_y_deg.is_some() {
            View::new(scene, &o.camera)
        } else {
            View::fixed(&o.camera)
        }
        .map_err(|e| e.with_target(&o.id))?;
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = -min;
        for xyz in &part.mesh.as_ref().unwrap().positions {
            let p = view.project((*xyz).into()).truncate();
            if !p.is_finite()
                || p.min_element() < 0.
                || p.x > view.width as f32
                || p.y > view.height as f32
            {
                return Err(
                    Error::precondition("projected mesh leaves the image").with_target(&o.id)
                );
            }
            min = min.min(p);
            max = max.max(p);
        }
        let span = (max - min).as_dvec2().to_array();
        if !span.iter().all(|v| v.is_finite()) {
            return Err(Error::precondition("empty projection").with_target(&o.id));
        }
        if let Some(centers) = centers {
            let offset = ((min + max) * 0.5).as_dvec2().distance(centers[index]);
            offsets.push(offset);
            if offset > 8. {
                return Err(Error::precondition(
                    "projected mesh center is over 8 px from the measured oval",
                )
                .with_target(&o.id)
                .with_details(json!({"offset_px":offset})));
            }
        }
        spans.push(span);
        for (size, goal) in span.into_iter().zip(o.span_px) {
            if let Some(target) = goal {
                errors.push((size - target).abs());
            }
        }
    }
    let rms = (errors.iter().map(|d| d * d).sum::<f64>() / errors.len() as f64).sqrt();
    Ok(Sample {
        spans,
        offsets,
        errors,
        rms,
    })
}

#[derive(Default, Serialize)]
struct Rejected {
    invalid: usize,
    protected: usize,
    regression: usize,
    assembly: usize,
}

/// Read-only. Each observation measures the complete projected part in isolation.
/// The caller supplies reference measurements and decides which views are eligible.
pub fn solve(project: &Project, req: &Request, control: &Control) -> Result<Value> {
    solve_inner(project, req, None, control)
}

fn solve_inner(
    project: &Project,
    req: &Request,
    centers: Option<&[DVec2]>,
    control: &Control,
) -> Result<Value> {
    control.check()?;
    let doc = project.document();
    let start = doc.control(&req.key)?.value;
    let [low, high] = req.bounds;
    if !(high - low).is_finite() || low >= high || !(low..=high).contains(&start) {
        return Err(
            Error::range("expected increasing bounds containing the initial value")
                .with_target("bounds"),
        );
    }
    doc.check_value(&req.key, low)?;
    doc.check_value(&req.key, high)?;
    if !(2..=12).contains(&req.observations.len()) {
        return Err(Error::range("expected 2 to 12 observations").with_target("observations"));
    }
    if req.protect.len() > 16 {
        return Err(Error::range("protect up to 16 meshes").with_target("protect"));
    }
    if req.guard_m.is_some_and(|t| !(0.0..=0.05).contains(&t)) {
        return Err(Error::range("expected 0 to 0.05 metres").with_target("guard_m"));
    }
    // Workspace IDs may contain 80 bytes before the generated oval suffix.
    let max_id = if centers.is_some() { 96 } else { 64 };
    let mut names = BTreeSet::new();
    for o in &req.observations {
        if o.id.trim().is_empty() || o.id.len() > max_id || !names.insert(&o.id) {
            return Err(Error::document(format!(
                "expected unique nonblank observation IDs up to {max_id} bytes"
            ))
            .with_target("observations.id"));
        }
        View::fixed(&o.camera).map_err(|e| e.with_target(&o.id))?;
        if o.span_px == [None, None]
            || o.span_px
                .iter()
                .zip([o.camera.width, o.camera.height])
                .any(|(s, n)| s.is_some_and(|v| !(v > 0. && v <= n as f64)))
        {
            return Err(
                Error::range("specify one or two positive spans within the image")
                    .with_target(&o.id),
            );
        }
    }
    let original = project.scene()?;
    let protected = req
        .protect
        .iter()
        .map(|id| mesh(&original, id))
        .collect::<Result<Vec<_>>>()?;
    let baseline = sample(&original, &req.observations, centers, control)?;
    let mut winner = None;
    let mut value = start;
    let mut seen = vec![start];
    let mut rejected = Rejected::default();
    let mut blocked: Option<(f32, Sample)> = None;
    let (mut left, mut right) = (low, high);
    let change = |v| Change::Set {
        key: req.key.clone(),
        value: v,
    };
    for _ in 0..4 {
        let step = (right - left) / 8.;
        for i in 0..=8 {
            let trial = if i == 8 {
                right
            } else {
                left + step * i as f32
            };
            if seen.contains(&trial) {
                continue;
            }
            control.step("fit_views", seen.len() as u64, None)?;
            seen.push(trial);
            let Ok((_, scene)) = project.evaluate(&[change(trial)]) else {
                rejected.invalid += 1;
                continue;
            };
            if protected.iter().any(|p| !scene.parts.contains(p)) {
                rejected.protected += 1;
                continue;
            }
            let Ok(s) = sample(&scene, &req.observations, centers, control) else {
                control.check()?;
                rejected.invalid += 1;
                continue;
            };
            if s.errors.iter().zip(&baseline.errors).any(|(a, b)| a > b) {
                rejected.regression += 1;
                // Surface the tempting compromise so an agent can see which
                // measurement would get worse if it optimized only the mean.
                if s.rms < blocked.as_ref().map_or(baseline.rms, |(_, b)| b.rms) {
                    blocked = Some((trial, s));
                }
                continue;
            }
            let best = winner.as_ref().unwrap_or(&baseline);
            if s.rms > best.rms
                || (s.rms == best.rms && (trial - start).abs() >= (value - start).abs())
            {
                continue;
            }
            if let Some(tolerance_m) = req.guard_m {
                let report = assembly::analyze_with(
                    &scene,
                    &assembly::Query {
                        tolerance_m,
                        ..Default::default()
                    },
                    control,
                )?;
                if report["components"]["count"] != 1
                    || report["contacts"]["crossing"] != 0
                    || report["contacts"]["undetermined"] != 0
                {
                    rejected.assembly += 1;
                    continue;
                }
            }
            winner = Some(s);
            value = trial;
        }
        left = low.max(value - step);
        right = high.min(value + step);
    }
    control.check()?;
    let edit = winner.as_ref().map(|_| Edit {
        revision: project.revision(),
        label: format!("Fit {} across views", req.key),
        changes: vec![change(value)],
    });
    let best = winner.as_ref().unwrap_or(&baseline);
    let rows = req
        .observations
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let mut row = json!({
                "id":o.id, "part":o.part, "target_px":o.span_px,
                "before_px":baseline.spans[i], "after_px":best.spans[i]
            });
            if centers.is_some() {
                row["center_offset_before_px"] = json!(baseline.offsets[i]);
                row["center_offset_after_px"] = json!(best.offsets[i]);
            }
            row
        })
        .collect::<Vec<_>>();
    let conflict = blocked.map(|(trial,s)| {
        let mut worse = Vec::new();
        for (i,o) in req.observations.iter().enumerate() {
            for (j,axis) in ["width","height"].iter().enumerate() {
                if let Some(target) = o.span_px[j] {
                    let before = (baseline.spans[i][j]-target).abs();
                    let after = (s.spans[i][j]-target).abs();
                    if after > before {
                        worse.push(json!({"id":o.id, "axis":axis, "error_before_px":before, "error_trial_px":after}));
                    }
                }
            }
        }
        json!({"value":trial,"rms_px":s.rms,"worse":worse})
    });
    Ok(json!({
        "revision":project.revision(), "key":req.key, "from":start, "to":value,
        "rms_before_px":baseline.rms, "rms_after_px":best.rms, "observations":rows,
        "evaluations":seen.len(), "rejected":rejected, "guard_m":req.guard_m,
        "conflict":conflict, "edit":edit
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::ErrorCode;

    fn fixture() -> (Project, Request) {
        let project = Project::new(super::super::tests::fixture().0).unwrap();
        let req=serde_json::from_value(json!({
            "key":"right","bounds":[-0.5,0.5],
            "observations":[
                {"id":"front","part":"plate","camera":{"width":128,"height":128,"target":[0,0,0],"span":2},"span_px":[48,64]},
                {"id":"tilt","part":"plate","camera":{"width":128,"height":128,"target":[0,0,0],"span":2,"pitch":27},"span_px":[48,null]}
            ]
        })).unwrap();
        (project, req)
    }

    #[test]
    fn exact_reversible_fit_skips_invalid_candidates() {
        let (mut p, q) = fixture();
        let original = p.scene().unwrap();
        let r = solve(&p, &q, &Control::new()).unwrap();
        assert_eq!(r["to"], 0.25);
        assert_eq!(r["rms_after_px"], 0.);
        assert!(r["rejected"]["invalid"].as_u64().unwrap() >= 1);
        assert_eq!(p.scene().unwrap(), original);
        let edit: Edit = serde_json::from_value(r["edit"].clone()).unwrap();
        let preview = edit.preview(&p).unwrap();
        edit.commit(&mut p).unwrap();
        assert_eq!(p.scene().unwrap(), preview);
        assert_eq!(edit.preview(&p).unwrap_err().code, ErrorCode::StaleRevision);
        p.undo().unwrap();
        assert_eq!(p.scene().unwrap(), original);
    }

    #[test]
    fn an_improved_mean_cannot_hide_a_regression_or_a_protected_change() {
        let (p, mut q) = fixture();
        q.observations[1].span_px[0] = Some(32.);
        let r = solve(&p, &q, &Control::new()).unwrap();
        assert!(r["edit"].is_null());
        assert_eq!(r["conflict"]["worse"][0]["id"], "tilt");
        assert_eq!(r["conflict"]["worse"][0]["axis"], "width");
        q.observations[1].span_px[0] = Some(48.);
        q.protect.push("plate".into());
        let r = solve(&p, &q, &Control::new()).unwrap();
        assert!(r["edit"].is_null());
        assert!(r["rejected"]["protected"].as_u64().unwrap() > 0);
    }

    #[test]
    fn check_bounds_framing_identity_perspective_and_cancellation() {
        let (p, mut q) = fixture();
        let cancel = Control::new();
        cancel.cancel();
        assert_eq!(
            solve(&p, &q, &cancel).unwrap_err().code,
            ErrorCode::Cancelled
        );
        let run = |q: &Request| solve(&p, q, &Control::new());
        q.observations[0].camera.fov_y_deg = Some(45.);
        assert!(run(&q).unwrap()["edit"].is_object());
        q.observations[0].camera.span = Some(0.5);
        assert_eq!(run(&q).unwrap_err().target.as_deref(), Some("front"));
        q.observations[0].camera.span = None;
        assert_eq!(run(&q).unwrap_err().target.as_deref(), Some("front"));
        q.observations[0].camera.span = Some(2.);
        q.observations[1].part = "absent".into();
        assert_eq!(run(&q).unwrap_err().target.as_deref(), Some("absent"));
        q.observations[1].span_px = [None, None];
        assert_eq!(run(&q).unwrap_err().target.as_deref(), Some("tilt"));
        q.bounds = [0.1, 0.2];
        assert_eq!(run(&q).unwrap_err().target.as_deref(), Some("bounds"));
    }

    #[test]
    fn guarded_fit_cannot_detach_a_touching_plate() {
        let (p, mut q) = fixture();
        let mut doc = p.document().clone();
        doc.parts.push(
            serde_json::from_value(json!({"id":"stop","name":"Stop","shape":{
            "kind":"extrude","depth":0.1,"profile":[[0,-0.5],[0.2,-0.5],[0.2,0.5],[0,0.5]]}}))
            .unwrap(),
        );
        let p = Project::new(doc).unwrap();
        q.bounds = [-0.4, 0.];
        for o in &mut q.observations {
            o.span_px[0] = Some(16.);
        }
        assert!(solve(&p, &q, &Control::new()).unwrap()["edit"].is_object());
        q.guard_m = Some(0.);
        let r = solve(&p, &q, &Control::new()).unwrap();
        assert!(r["edit"].is_null());
        assert!(r["rejected"]["assembly"].as_u64().unwrap() > 0);
    }
}
