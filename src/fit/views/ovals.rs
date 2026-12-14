//! Recover observed spans from authenticated source pixels, keeping the
//! original comparison frame throughout a single-control search.
use crate::{cameras::Grouping, features, likeness, views};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use vre_core::{Control, Error, Project, Result};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub workspace_sha256: String,
    pub frame: likeness::Placement,
    pub key: String,
    pub bounds: [f32; 2],
    #[schemars(length(min = 2, max = 8))]
    pub targets: Vec<Target>,
    #[serde(default)]
    #[schemars(length(max = 16))]
    pub protect: Vec<String>,
    #[schemars(range(min = 0., max = 0.05))]
    pub guard_m: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub view: String,
    /// Full window, default detector, e.g. oval0.
    pub oval: String,
    pub part: String,
}

/// Read-only. Recompute the same parallel cameras as compare_views with all
/// eligible views and one scale per view. Do not accept client-supplied spans.
pub fn solve(
    project: &Project,
    path: &Path,
    request: &Request,
    control: &Control,
) -> Result<Value> {
    control.check()?;
    request.frame.validate()?;
    if !(2..=8).contains(&request.targets.len()) {
        return Err(Error::range("expected two to eight oval targets").with_target("targets"));
    }
    let workspace = views::load(path)?;
    if likeness::digest(&workspace)? != request.workspace_sha256 {
        return Err(
            Error::integrity("workspace differs from comparison").with_target("workspace_sha256")
        );
    }
    let ids = likeness::selected(&workspace, &[])?;
    let mut features_seen = BTreeSet::new();
    let mut parts_seen = BTreeSet::new();
    let mut windows = BTreeSet::new();
    for target in &request.targets {
        let view = workspace.view(&target.view)?;
        if !ids.contains(&view.id) {
            return Err(Error::precondition(
                "expected a complete fit view with a camera and silhouette",
            )
            .with_target(&view.id));
        }
        if view.width().max(view.height()) > 2048 {
            return Err(
                Error::limit("full view exceeds 2048 pixels per side").with_target(&view.id)
            );
        }
        if !features_seen.insert((&target.view, &target.oval))
            || !parts_seen.insert((&target.view, &target.part))
        {
            return Err(
                Error::document("each oval and mesh may appear only once per view")
                    .with_target(&view.id),
            );
        }
        windows.insert(view.id.clone());
    }
    if windows.len() < 2 {
        return Err(
            Error::precondition("use at least two distinct construction views")
                .with_target("targets"),
        );
    }
    let solution = likeness::fit_cameras(&workspace, ids, Grouping::View)?;
    let windows = windows.into_iter().collect::<Vec<_>>();
    let rasters = views::sources_for(path, &workspace, &windows, control)?;
    let mut detected = BTreeMap::new();
    for (i, id) in windows.iter().enumerate() {
        control.step("measure ovals", i as u64, Some(windows.len() as u64))?;
        let view = workspace.view(id)?;
        let ovals = features::ovals(&rasters[&view.source], view.window_px, control)?;
        detected.insert(id, ovals);
    }
    let mut observations = Vec::new();
    let mut centers = Vec::new();
    let mut evidence = Vec::new();
    for target in &request.targets {
        let view = workspace.view(&target.view)?;
        let fitted = solution
            .cameras
            .iter()
            .find(|c| c.id == view.id)
            .ok_or_else(|| {
                Error::precondition("missing comparison camera").with_target(&view.id)
            })?;
        let camera = likeness::camera_for(
            view,
            fitted,
            &request.frame,
            1.,
            view.width(),
            view.height(),
        );
        let id = format!("{}.{}", view.id, target.oval);
        let oval = target
            .oval
            .strip_prefix("oval")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|i| target.oval == format!("oval{i}"))
            .and_then(|i| detected[&view.id].get(i))
            .ok_or_else(|| Error::not_found("default oval", &id))?;
        let [l, t, _, _] = view.window_px.map(f64::from);
        centers.push(oval.center);
        evidence.push(json!({
            "id":id,"source":view.source,"source_sha256":workspace.source(&view.source)?.sha256,
            "window_px":view.window_px,"center_px":[l+oval.center.x,t+oval.center.y],
            "coverage":oval.coverage,"rms_px":oval.rms,"camera":camera
        }));
        observations.push(super::Observation {
            id,
            part: target.part.clone(),
            camera,
            span_px: (oval.extent() * 2.).to_array().map(Some),
        });
    }
    let req = super::Request {
        key: request.key.clone(),
        bounds: request.bounds,
        observations,
        protect: request.protect.clone(),
        guard_m: request.guard_m,
    };
    let mut result = super::solve_inner(project, &req, Some(&centers), control)?;
    result["workspace_sha256"] = json!(request.workspace_sha256);
    result["frame"] = json!(request.frame);
    result["evidence"] = json!(evidence);
    result["inconsistent_views"] = json!(solution.inconsistent);
    Ok(result)
}
