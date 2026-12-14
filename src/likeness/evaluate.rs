//! Score held-out views with fixed cameras. No fitting, proposals or previews.
use super::*;
use std::path::Path;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evaluation {
    /// Copy both digests from compare_views without a preview.
    pub document_sha256: String,
    pub workspace_sha256: String,
    /// One to four complete holdouts, keyed by view ID.
    pub views: BTreeMap<String, Pose>,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pose {
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    /// Projection of world origin in full source pixels.
    pub origin_px: [f64; 2],
    pub px_per_m: f64,
}

pub(super) fn digest(value: &impl Serialize) -> Result<String> {
    Ok(crate::reference::sha256(&serde_json::to_vec(value)?))
}

impl Evaluation {
    pub(super) fn cameras(&self, project: &Project, workspace: &Workspace) -> Result<Vec<Fitted>> {
        if self.document_sha256 != digest(project.document())? {
            return Err(Error::integrity("document differs from frozen candidate")
                .with_target("document_sha256"));
        }
        if self.workspace_sha256 != digest(workspace)? {
            return Err(
                Error::integrity("reference workspace differs from frozen workspace")
                    .with_target("workspace_sha256"),
            );
        }
        if !(1..=4).contains(&self.views.len()) {
            return Err(Error::range("evaluate one to four holdouts").with_target("views"));
        }
        let mut cameras = Vec::new();
        for (id, pose) in &self.views {
            let view = workspace.view(id)?;
            if view.role != Role::Holdout
                || view.visibility != Visibility::Complete
                || view.silhouette.is_none()
            {
                return Err(Error::precondition(
                    "expected a complete holdout with an approved silhouette",
                )
                .with_target(id));
            }
            let [l, t, r, b] = view.window_px.map(f64::from);
            if !(-360.0..=360.0).contains(&pose.yaw_deg)
                || !(-90.0..=90.0).contains(&pose.pitch_deg)
                || !(0.001..=1e6).contains(&pose.px_per_m)
                || !(l..r).contains(&pose.origin_px[0])
                || !(t..b).contains(&pose.origin_px[1])
            {
                return Err(Error::range(
                    "expected yaw ±360, pitch ±90, 0.001 to 1e6 px/m and origin inside the view",
                )
                .with_target(id));
            }
            cameras.push(Fitted {
                id: id.clone(),
                yaw_deg: pose.yaw_deg,
                pitch_deg: pose.pitch_deg,
                scale: pose.px_per_m,
                centre_px: pose.origin_px,
            });
        }
        Ok(cameras)
    }
}

/// Validate the freeze and all roles before opening any source images.
pub fn evaluate(
    project: &Project,
    path: &Path,
    request: &Evaluation,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    control.check()?;
    let workspace = crate::views::load(path)?;
    let cameras = request.cameras(project, &workspace)?;
    let ids = request.views.keys().cloned().collect::<Vec<_>>();
    let rasters = crate::views::sources_for(path, &workspace, &ids, control)?;
    score(project, &workspace, request, &cameras, &rasters, control)
}

pub(super) fn score(
    project: &Project,
    workspace: &Workspace,
    request: &Evaluation,
    cameras: &[Fitted],
    rasters: &BTreeMap<String, Raster>,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    let scene = project.scene()?;
    let names: Vec<_> = scene.parts.iter().map(|p| p.id.clone()).collect();
    let settings: Request = serde_json::from_value(json!({"panel_px":416,"detail":"parts"}))?;
    let inputs = Inputs {
        scene: &scene,
        names: &names,
        frame: &Placement {
            centre_m: [0.; 3],
            unit_m: 1.,
        },
        request: &settings,
        candidates: &vec![false; names.len()],
    };
    let mut views = Vec::new();
    let mut panels = Vec::new();
    for (i, camera) in cameras.iter().enumerate() {
        control.step("evaluate views", i as u64, Some(cameras.len() as u64))?;
        let view = workspace.view(&camera.id)?;
        let raster = rasters.get(&view.source).ok_or_else(|| {
            Error::precondition("missing source pixels").with_target(&view.source)
        })?;
        let m = measure(&inputs, view, camera, raster, control)?;
        let mut row = m.summary;
        row["pose"] = json!(request.views[&camera.id]);
        row["source_sha256"] = json!(workspace.source(&view.source)?.sha256);
        row["window_px"] = json!(m.window);
        row["render_camera"] = json!(m.camera);
        row["silhouette"]["worst_runs"] = json!(m.runs.iter().take(3).collect::<Vec<_>>());
        row["edges"]["missing_regions"] = json!(m.missing.iter().take(3).collect::<Vec<_>>());
        row["edges"]["extra_regions"] = json!(m.extra.iter().take(3).collect::<Vec<_>>());
        views.push(row);
        panels.push(m.panel);
    }
    control.step(
        "evaluate views",
        cameras.len() as u64,
        Some(cameras.len() as u64),
    )?;
    let (png, layout) = sheet::compose(&panels, settings.panel_px)?;
    Ok((
        json!({
            "document_sha256":request.document_sha256, "workspace_sha256":request.workspace_sha256,
            "workspace":workspace.id, "revision":workspace.revision, "project_revision":project.revision(),
            "views":views, "sheet":layout, "tolerance_px":settings.tolerance_px, "contrast":settings.contrast,
            "note":"Fixed parallel poses supplied by caller. Scores include camera error. No camera or part fitting."}),
        png,
    ))
}
