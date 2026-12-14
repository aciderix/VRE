//! Shared VRE adapters and edit API.
use vre_core::{Change, Project, Result, Scene};
pub mod aging;
pub mod annotation;
pub mod assembly;
pub mod assessment;
pub mod cameras;
pub mod checkpoint;
pub mod clearance;
pub mod delivery;
pub mod editability;
pub mod face;
pub mod features;
pub mod fit;
pub mod hull;
pub mod library;
pub mod likeness;
pub mod lod;
mod normals;
pub mod reconstruction;
pub mod reference;
pub mod render;
pub mod repair;
pub mod review;
pub mod settle;
pub mod tasks;
pub mod tools;
mod vertical;
pub mod views;
pub mod vision;

pub fn relic() -> Result<vre_core::Project> {
    vre_core::Project::new(
        serde_json::from_str(include_str!("../examples/relic.json")).map_err(|e| e.to_string())?,
    )
}

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One atomic edit against a known project revision.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub revision: u64,
    pub label: String,
    pub changes: Vec<Change>,
}

impl Edit {
    /// The scene this edit would produce, with the same checks as `commit`
    /// and nothing recorded.
    pub fn preview(&self, project: &Project) -> Result<Scene> {
        project.check(self.revision, &self.label)?;
        Ok(project.evaluate(&self.changes)?.1)
    }
    /// Include document-only changes that a geometry diff cannot see.
    pub fn preview_diff(&self, project: &Project) -> Result<(Value, Scene)> {
        project.check(self.revision, &self.label)?;
        let (doc, scene) = project.evaluate(&self.changes)?;
        let mut result = diff(&project.scene()?, &scene);
        result["requirements_changed"] = json!(doc.requirements != project.document().requirements);
        result["version_changed"] = json!(doc.version != project.document().version);
        Ok((result, scene))
    }
    pub fn commit(&self, project: &mut Project) -> Result<()> {
        project.commit(self.revision, &self.label, &self.changes)
    }
}

/// Compact project state: the first thing an agent should read.
pub fn summary(project: &Project) -> Value {
    let doc = project.document();
    let values = doc.values().unwrap_or_default();
    let derived: serde_json::Map<String, Value> = doc
        .derived
        .iter()
        .map(|(key, d)| {
            (
                key.clone(),
                json!({"expr": d.expr, "unit": d.unit, "value": values.get(key)}),
            )
        })
        .collect();
    let mut summary = json!({
        "revision":project.revision(),"can_undo":project.can_undo(),"can_redo":project.can_redo(),
        "id":doc.id,"name":doc.name,"brief":doc.brief,"parameters":doc.parameters,
        "parts":doc.parts.len(),"materials":doc.materials.len(),"recipes":doc.recipes.len(),
        "history":{"states":project.history().count(),"dropped_states":project.dropped_states(),
            "journal":project.journal().len()}
    });
    if let Some(req) = &doc.requirements {
        summary["version"] = json!(doc.version);
        summary["requirements"] = json!({"intent":req.intent,"checks":req.checks.len()});
    }
    if !derived.is_empty() {
        summary["version"] = json!(doc.version);
        summary["derived"] = Value::Object(derived);
    }
    summary
}
pub fn diff(before: &Scene, after: &Scene) -> Value {
    let changed: Vec<_> = after
        .parts
        .iter()
        .filter(|part| !before.parts.contains(part))
        .map(|part| &part.id)
        .collect();
    let removed: Vec<_> = before
        .parts
        .iter()
        .filter(|part| !after.parts.iter().any(|other| part.id == other.id))
        .map(|part| &part.id)
        .collect();
    json!({"changed":changed,"removed":removed,"brief_changed":before.brief!=after.brief,"triangles":after.parts.iter().filter_map(|p|p.mesh.as_ref()).map(|m|m.indices.len()).sum::<usize>()})
}

pub fn schemas() -> Value {
    let schemas = [
        ("delivery", schemars::schema_for!(delivery::Request)),
        (
            "requirements",
            schemars::schema_for!(vre_core::Requirements),
        ),
        ("vcl", schemars::schema_for!(vre_core::Document)),
        ("shape", schemars::schema_for!(vre_core::geometry::Shape)),
        ("repeat", schemars::schema_for!(vre_core::Repeat)),
        ("relation", schemars::schema_for!(vre_core::Relation)),
        ("mirror", schemars::schema_for!(vre_core::Mirror)),
        ("edit", schemars::schema_for!(Edit)),
        ("camera", schemars::schema_for!(render::Camera)),
        ("clearance", schemars::schema_for!(clearance::Clearance)),
        ("assembly", schemars::schema_for!(assembly::Request)),
        ("settle", schemars::schema_for!(settle::Settle)),
        (
            "workspace",
            schemars::schema_for!(vre_core::views::Workspace),
        ),
        ("views_edit", schemars::schema_for!(views::Edit)),
        ("detect_views", schemars::schema_for!(views::Detect)),
        ("view_features", schemars::schema_for!(features::Request)),
        ("view_mask", schemars::schema_for!(views::MaskRequest)),
        (
            "compare_face",
            schemars::schema_for!(face::compare::FaceComparison),
        ),
        ("check_face", schemars::schema_for!(face::stability::Check)),
        ("measure_face", schemars::schema_for!(face::Request)),
        (
            "blueprint",
            schemars::schema_for!(views::blueprint::Request),
        ),
        ("visual_hull", schemars::schema_for!(hull::Request)),
        (
            "evaluate_views",
            schemars::schema_for!(likeness::Evaluation),
        ),
        (
            "inspect_details",
            schemars::schema_for!(likeness::microscope::Request),
        ),
        (
            "compare_depth",
            schemars::schema_for!(likeness::depth::Request),
        ),
        ("compare_views", schemars::schema_for!(likeness::Request)),
        (
            "refine_camera",
            schemars::schema_for!(cameras::refine::Request),
        ),
        (
            "register_views",
            schemars::schema_for!(cameras::bundle::Request),
        ),
        (
            "depth_evidence",
            schemars::schema_for!(likeness::depth::Evidence),
        ),
        ("fit_cameras", schemars::schema_for!(cameras::Fit)),
        ("assessment", schemars::schema_for!(assessment::Assessment)),
        ("review", schemars::schema_for!(assessment::Record)),
        ("repair", schemars::schema_for!(repair::Repair)),
        (
            "checkpoint_decision",
            schemars::schema_for!(checkpoint::Decision),
        ),
        (
            "registration",
            schemars::schema_for!(reference::Registration),
        ),
        ("comparison", schemars::schema_for!(reference::Review)),
        ("inlay", schemars::schema_for!(annotation::Inlay)),
        ("aging", schemars::schema_for!(aging::Aging)),
        ("search", schemars::schema_for!(review::Search)),
        ("goal", schemars::schema_for!(fit::Goal)),
        (
            "fit_ovals",
            schemars::schema_for!(fit::views::ovals::Request),
        ),
        ("fit_views", schemars::schema_for!(fit::views::Request)),
        ("card", schemars::schema_for!(library::Card)),
        ("capture", schemars::schema_for!(reconstruction::Capture)),
        ("editability", schemars::schema_for!(editability::Query)),
        ("affects", schemars::schema_for!(tools::query::AffectsQuery)),
        ("error", schemars::schema_for!(vre_core::Error)),
    ];
    Value::Object(
        schemas
            .into_iter()
            .map(|(key, schema)| (key.to_owned(), schema.to_value()))
            .collect(),
    )
}
