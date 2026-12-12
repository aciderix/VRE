//! An auditable critique supplied by the reviewing agent or artist.
//! Pixel counts can disprove visibility, never assign an artistic grade.
use crate::{
    Edit,
    render::{self, Camera, Mode},
};
use glam::Vec3;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use vre_core::{Project, Result, err};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Standard {
    Delivery,
    Benchmark,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Judgment {
    #[schemars(range(min = 0, max = 3))]
    pub grade: u8,
    /// Visible evidence in the nominated views, or a specific remaining defect.
    pub observation: String,
    /// Optional grade in the last accepted review of this same feature.
    #[serde(default)]
    pub previous: Option<u8>,
}

#[derive(Clone, Default, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Ratings {
    pub composition: Option<Judgment>,
    pub identity: Option<Judgment>,
    pub color: Option<Judgment>,
    pub volume: Option<Judgment>,
    pub detail: Option<Judgment>,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    pub name: String,
    /// Empty only for the first, whole-object review. Otherwise use actual mesh IDs.
    pub parts: Vec<String>,
    /// A defining motif is as important as the silhouette in benchmark mode.
    #[serde(default)]
    pub defining_detail: bool,
    #[serde(default)]
    pub ratings: Ratings,
}

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Assessment {
    pub revision: u64,
    pub reference_id: String,
    pub standard: Standard,
    /// Primary view and a second view at least 15 degrees away.
    pub cameras: [Camera; 2],
    #[schemars(length(min = 1, max = 16))]
    pub features: Vec<Feature>,
    #[serde(default)]
    pub preview: Option<Edit>,
}

pub(crate) fn direction(camera: &Camera) -> Vec3 {
    let (s, c) = camera.yaw.to_radians().sin_cos();
    let (sp, cp) = camera.pitch.to_radians().sin_cos();
    Vec3::new(s * cp, sp, c * cp)
}

fn text_ok(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max
}

/// Check every feature and criterion independently. The selected priority is
/// the largest grade shortfall, then the input feature and criterion order.
pub fn assess(project: &Project, spec: &Assessment) -> Result<Value> {
    if project.revision() != spec.revision {
        return Err(vre_core::Error::stale(spec.revision, project.revision()));
    }
    if !text_ok(&spec.reference_id, 256) || !(1..=16).contains(&spec.features.len()) {
        return Err("provide a reference ID (1..256 bytes) and 1..16 features".into());
    }
    let [a, b] = &spec.cameras;
    if direction(a).dot(direction(b)) > 15f32.to_radians().cos() + 1e-6 {
        return Err("choose a second view at least 15 degrees from the first".into());
    }
    let scene = match &spec.preview {
        Some(edit) => edit.preview(project)?,
        None => project.scene()?,
    };
    let mut names = BTreeSet::new();
    let mut targets = Vec::new();
    for (i, f) in spec.features.iter().enumerate() {
        if !text_ok(&f.name, 80)
            || !names.insert(&f.name)
            || f.parts.len() > 32
            || f.parts.is_empty() != (i == 0)
        {
            return Err("unique feature names up to 80 bytes required, first covers entire scene, others need 1..32 mesh IDs".into());
        }
        let mut ids = BTreeSet::new();
        for id in &f.parts {
            let Some(j) = scene
                .parts
                .iter()
                .position(|p| &p.id == id && p.mesh.is_some())
            else {
                return Err(vre_core::Error::not_found("mesh part", id));
            };
            if !ids.insert(j) {
                return Err(err!("duplicate feature target {id}"));
            }
        }
        targets.push(ids);
    }
    let mut views = Vec::new();
    let mut counts = Vec::new();
    for camera in &spec.cameras {
        let frame = render::render(
            &scene,
            &Camera {
                mode: Mode::Ids,
                ..camera.clone()
            },
        )?;
        let mut fixed = frame.fixed_camera();
        fixed.mode = camera.mode;
        views.push(fixed);
        let mut pixels = vec![0usize; scene.parts.len()];
        for i in frame.owners().flatten() {
            pixels[i] += 1
        }
        counts.push(pixels);
    }

    let mut rows = Vec::new();
    let mut blockers = Vec::new();
    let mut repairs = Vec::new();
    let mut pending = 0;
    for (i, (feature, ids)) in spec.features.iter().zip(targets).enumerate() {
        let per_view = |k: usize| -> usize {
            if i == 0 {
                counts[k].iter().sum()
            } else {
                ids.iter().map(|j| counts[k][*j]).sum()
            }
        };
        let coverage = [per_view(0), per_view(1)];
        let unseen: Vec<_> = ids
            .iter()
            .filter(|&&j| counts[0][j] + counts[1][j] == 0)
            .map(|&j| &scene.parts[j].id)
            .collect();
        if !unseen.is_empty() || coverage == [0, 0] || (i == 0 && coverage.contains(&0)) {
            blockers.push(json!({"feature":feature.name,"reason":"insufficient_visibility","unseen":unseen,"action":"Choose a view that exposes the feature."}));
        }
        let r = &feature.ratings;
        let mut cells = Vec::new();
        for (criterion, judgment, repair) in [
            (
                "composition",
                &r.composition,
                "Compare the outline, landmark proportions and negative spaces in a locked camera.",
            ),
            (
                "identity",
                &r.identity,
                "Isolate the defining parts and measure their actual connections with clearance.",
            ),
            (
                "color",
                &r.color,
                "Compare focal color regions under the same key light before changing the palette.",
            ),
            (
                "volume",
                &r.volume,
                "Check thickness, occlusion and support from the second angle in clay.",
            ),
            (
                "detail",
                &r.detail,
                "Correct one representative motif and inspect its spacing at delivery size.",
            ),
        ] {
            let required = match spec.standard {
                Standard::Delivery => 2,
                Standard::Benchmark if criterion == "detail" && !feature.defining_detail => 2,
                Standard::Benchmark => 3,
            };
            let Some(j) = judgment else {
                pending += 1;
                cells.push(json!({"criterion":criterion,"required":required,"status":"unreviewed","prompt":repair}));
                continue;
            };
            if j.grade > 3 || j.previous.is_some_and(|g| g > 3) || !text_ok(&j.observation, 1024) {
                return Err(err!(
                    "{} / {criterion}: grades must be 0..3 with an observation of 1..1024 bytes",
                    feature.name
                ));
            }
            let regressed = j.previous.is_some_and(|g| j.grade < g);
            let shortfall = required
                .max(j.previous.unwrap_or(0))
                .saturating_sub(j.grade);
            if shortfall > 0 {
                let item = json!({"feature":feature.name,"parts":feature.parts,"criterion":criterion,
                    "grade":j.grade,"required":required,"regressed":regressed,"observation":j.observation,"action":repair});
                blockers.push(item.clone());
                repairs.push((shortfall, item));
            }
            cells.push(json!({"criterion":criterion,"required":required,"rating":j,
                "regressed":regressed,"status":if shortfall>0{"blocked"}else{"pass"}}));
        }
        rows.push(json!({"feature":feature.name,"parts":feature.parts,"visible_pixels":coverage,"criteria":cells}));
    }
    repairs.sort_by_key(|(gap, _)| std::cmp::Reverse(*gap));
    let status = if !blockers.is_empty() {
        "needs_work"
    } else if pending > 0 {
        "incomplete"
    } else {
        "meets_rubric"
    };
    Ok(
        json!({"status":status,"revision":spec.revision,"asset":scene.id,"reference_id":spec.reference_id,
        "standard":spec.standard,"preview":spec.preview.is_some(),"views":views,"features":rows,
        "blockers":blockers,"unreviewed":pending,"first_repair":repairs.first().map(|(_,item)|item),
        "scope":"Grades and observations supplied by the reviewer. VRE checks thresholds, declared regressions and visibility. This is not a physical or export certification."}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Project, Assessment) {
        let project = Project::new(
            serde_json::from_value(json!({
                "version":1,"id":"asset","name":"Panel","brief":"Woven panel",
                "parts":[{"id":"cloth","name":"Cloth","shape":{"kind":"extrude","depth":0.1,
                    "profile":[[-1,-1],[1,-1],[1,1],[-1,1]]}}]
            }))
            .unwrap(),
        )
        .unwrap();
        let j = Some(Judgment {
            grade: 3,
            observation: "Edges remain aligned".into(),
            previous: None,
        });
        let ratings = Ratings {
            composition: j.clone(),
            identity: j.clone(),
            color: j.clone(),
            volume: j.clone(),
            detail: j,
        };
        let feature = Feature {
            name: "overall".into(),
            parts: vec![],
            defining_detail: false,
            ratings,
        };
        let c = Camera {
            width: 64,
            height: 64,
            ..Default::default()
        };
        let spec = Assessment {
            revision: 0,
            reference_id: "panel".into(),
            standard: Standard::Benchmark,
            features: vec![
                feature.clone(),
                Feature {
                    name: "drape".into(),
                    parts: vec!["cloth".into()],
                    ..feature
                },
            ],
            cameras: [c.clone(), Camera { yaw: 72., ..c }],
            preview: None,
        };
        (project, spec)
    }
    #[test]
    fn a_single_low_local_grade_blocks_a_strong_overall_score() {
        let (p, mut spec) = fixture();
        assert_eq!(assess(&p, &spec).unwrap()["status"], "meets_rubric");
        spec.features[1].ratings.detail.as_mut().unwrap().grade = 2;
        assert_eq!(assess(&p, &spec).unwrap()["status"], "meets_rubric");
        spec.features[1].defining_detail = true;
        assert_eq!(
            assess(&p, &spec).unwrap()["first_repair"]["criterion"],
            "detail"
        );
        spec.standard = Standard::Delivery;
        assert_eq!(assess(&p, &spec).unwrap()["status"], "meets_rubric");
        spec.features[1].ratings.detail.as_mut().unwrap().previous = Some(3);
        assert_eq!(assess(&p, &spec).unwrap()["blockers"][0]["regressed"], true);
        spec.features[0].ratings.identity.as_mut().unwrap().grade = 0;
        assert_eq!(
            assess(&p, &spec).unwrap()["first_repair"]["criterion"],
            "identity"
        );
    }
    #[test]
    fn missing_observations_stale_or_repeated_views_cannot_pass() {
        let (p, mut spec) = fixture();
        spec.features[0].ratings.volume = None;
        assert_eq!(assess(&p, &spec).unwrap()["status"], "incomplete");
        spec.revision = 1;
        assert!(assess(&p, &spec).is_err());
        spec.revision = 0;
        spec.cameras[1].yaw = 360.;
        assert!(assess(&p, &spec).is_err());
        spec.cameras[1].yaw = 45.;
        spec.features[1]
            .ratings
            .detail
            .as_mut()
            .unwrap()
            .observation
            .clear();
        assert!(assess(&p, &spec).is_err());
    }
}
