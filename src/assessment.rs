//! An auditable critique supplied by the reviewing agent or artist.
//! Pixel counts can disprove visibility, never assign an artistic grade.
//!
//! `assess` checks a critique without writing. `record` stores it with the
//! project, where the last accepted review becomes the baseline that later
//! reviews and repair passes are compared with.
use crate::{
    Edit,
    render::{self, Camera, Mode},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
pub use vre_core::review::{Criterion, Feature, Judgment, Ratings, Region, Standard};
use vre_core::review::{Review, Status, Submission};
use vre_core::{Document, Error, Project, Result, Scene};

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

/// Arguments of the `review` tool: a critique to store with the project.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// The critique of the current revision, exactly as accepted by assess,
    /// without preview.
    pub assessment: Assessment,
    /// Make this review the baseline that later reviews and repair passes are
    /// compared with and that revert restores. Refused when a grade regressed.
    #[serde(default)]
    pub accept: bool,
    /// Repair passes allowed before the next review, 1..=8. Default 3.
    #[serde(default = "three")]
    pub passes: u8,
}

fn three() -> u8 {
    3
}

const PROMPTS: [&str; 5] = [
    "Compare the outline, landmark proportions and negative spaces in a locked camera.",
    "Isolate the defining parts and measure their actual connections with clearance.",
    "Compare focal color regions under the same key light before changing the palette.",
    "Check thickness, occlusion and support from the second angle in clay.",
    "Correct one representative motif and inspect its spacing at delivery size.",
];

fn prompt(criterion: Criterion) -> &'static str {
    PROMPTS[Criterion::ALL
        .iter()
        .position(|&c| c == criterion)
        .unwrap_or_default()]
}

/// Visible part IDs and pixel counts in a region, largest first.
type RegionParts = Vec<(String, usize)>;

/// What the renderer measured in the two views of a critique.
struct Measured {
    /// The cameras with framing fixed and the requested mode.
    views: [Camera; 2],
    /// Part index at each pixel in row-major order, `u32::MAX` for background.
    owners: [Vec<u32>; 2],
    /// Mesh parts of each feature as scene indices. Empty for the whole object.
    targets: Vec<Vec<usize>>,
    /// Visible pixels of each feature in each view.
    coverage: Vec<[usize; 2]>,
    /// Features the views do not show well enough to judge.
    unseen: Vec<String>,
    /// Visibility blockers, ready to report.
    blockers: Vec<Value>,
}

impl Measured {
    /// Visible pixels inside a region, by part, largest first.
    fn region(&self, scene: &Scene, region: &Region) -> RegionParts {
        let view = region.view as usize;
        let width = self.views[view].width as usize;
        let [left, top, right, bottom] = region.bounds_px.map(|v| v as usize);
        let mut counts = BTreeMap::<usize, usize>::new();
        for y in top..bottom {
            for &owner in &self.owners[view][y * width + left..y * width + right] {
                if owner != u32::MAX {
                    *counts.entry(owner as usize).or_default() += 1;
                }
            }
        }
        let mut parts: Vec<_> = counts
            .into_iter()
            .map(|(i, n)| (scene.parts[i].id.clone(), n))
            .collect();
        parts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        parts
    }
}

/// Render both views as part IDs and check that every feature is visible.
fn measure(scene: &Scene, cameras: &[Camera; 2], features: &[Feature]) -> Result<Measured> {
    let mut targets = Vec::new();
    for f in features {
        let mut ids = Vec::new();
        for id in &f.parts {
            let index = scene
                .parts
                .iter()
                .position(|p| &p.id == id && p.mesh.is_some())
                .ok_or_else(|| Error::not_found("mesh part", id))?;
            ids.push(index);
        }
        targets.push(ids);
    }
    let mut views = Vec::new();
    let mut owners = Vec::new();
    let mut counts = Vec::new();
    for camera in cameras {
        let frame = render::render(
            scene,
            &Camera {
                mode: Mode::Ids,
                ..camera.clone()
            },
        )?;
        let mut fixed = frame.fixed_camera();
        fixed.mode = camera.mode;
        views.push(fixed);
        let mut pixels = vec![0usize; scene.parts.len()];
        let map: Vec<u32> = frame
            .owners()
            .map(|owner| match owner {
                Some(i) => {
                    pixels[i] += 1;
                    i as u32
                }
                None => u32::MAX,
            })
            .collect();
        owners.push(map);
        counts.push(pixels);
    }
    let mut coverage = Vec::new();
    let mut unseen = Vec::new();
    let mut blockers = Vec::new();
    for (i, (feature, ids)) in features.iter().zip(&targets).enumerate() {
        let per_view = |k: usize| -> usize {
            if i == 0 {
                counts[k].iter().sum()
            } else {
                ids.iter().map(|j| counts[k][*j]).sum()
            }
        };
        let pixels = [per_view(0), per_view(1)];
        let hidden: Vec<_> = ids
            .iter()
            .filter(|&&j| counts[0][j] + counts[1][j] == 0)
            .map(|&j| &scene.parts[j].id)
            .collect();
        if !hidden.is_empty() || pixels == [0, 0] || (i == 0 && pixels.contains(&0)) {
            unseen.push(feature.name.clone());
            blockers.push(
                json!({"feature":feature.name,"reason":"insufficient_visibility",
                "unseen":hidden,"action":"Choose a view that exposes the feature."}),
            );
        }
        coverage.push(pixels);
    }
    let [a, b] = <[Camera; 2]>::try_from(views).map_err(|_| Error::internal("two views"))?;
    let [oa, ob] = <[Vec<u32>; 2]>::try_from(owners).map_err(|_| Error::internal("two views"))?;
    Ok(Measured {
        views: [a, b],
        owners: [oa, ob],
        targets,
        coverage,
        unseen,
        blockers,
    })
}

/// A region must show the feature it criticizes. Returns, per feature and
/// criterion, the parts visible in each located region.
fn check_regions(
    scene: &Scene,
    measured: &Measured,
    features: &[Feature],
) -> Result<BTreeMap<(usize, Criterion), RegionParts>> {
    let mut found = BTreeMap::new();
    for (i, feature) in features.iter().enumerate() {
        for criterion in Criterion::ALL {
            let Some(region) = feature
                .ratings
                .get(criterion)
                .and_then(|j| j.region.as_ref())
            else {
                continue;
            };
            let parts = measured.region(scene, region);
            let shows = |(id, _): &(String, usize)| {
                i == 0
                    || measured.targets[i]
                        .iter()
                        .any(|&j| scene.parts[j].id == *id)
            };
            if !parts.iter().any(shows) {
                return Err(Error::invalid(format!(
                    "the region in view {} shows none of {}'s parts",
                    region.view, feature.name
                ))
                .with_target(format!("{}/{}", feature.name, criterion.name()))
                .with_details(json!({"visible": parts.iter().take(4).collect::<Vec<_>>()}))
                .with_hint(
                    "render the review camera with mode ids and draw the bounds around the feature",
                ));
            }
            found.insert((i, criterion), parts);
        }
    }
    Ok(found)
}

fn submission(spec: &Assessment, cameras: [Camera; 2], unseen: Vec<String>) -> Submission {
    Submission {
        revision: spec.revision,
        reference_id: spec.reference_id.clone(),
        standard: spec.standard,
        cameras,
        features: spec.features.clone(),
        unseen,
        accept: false,
        passes: three(),
    }
}

/// Check every feature and criterion independently against the standard and
/// the project's accepted review. The selected priority is the largest grade
/// shortfall, then the input feature and criterion order.
pub fn assess(project: &Project, spec: &Assessment) -> Result<Value> {
    if project.revision() != spec.revision {
        return Err(Error::stale(spec.revision, project.revision()));
    }
    submission(spec, spec.cameras.clone(), Vec::new()).validate()?;
    let (document, scene): (Document, Scene) = match &spec.preview {
        Some(edit) => {
            project.check(edit.revision, &edit.label)?;
            project.evaluate(&edit.changes)?
        }
        None => (project.document().clone(), project.scene()?),
    };
    let measured = measure(&scene, &spec.cameras, &spec.features)?;
    let regions = check_regions(&scene, &measured, &spec.features)?;
    let review = project.evaluate_review(
        &submission(spec, measured.views.clone(), measured.unseen.clone()),
        &document,
    )?;
    let mut report = describe(&review, &measured, &regions, &scene);
    report["asset"] = json!(scene.id);
    report["preview"] = json!(spec.preview.is_some());
    report["baseline"] = json!(project.baseline().map(|b| json!({
        "review": b.review, "revision": b.revision, "same_document": b.document == document
    })));
    Ok(report)
}

/// The full report shared by assess and review.
fn describe(
    review: &Review,
    measured: &Measured,
    regions: &BTreeMap<(usize, Criterion), RegionParts>,
    scene: &Scene,
) -> Value {
    let roles: BTreeMap<_, _> = scene
        .parts
        .iter()
        .filter_map(|p| p.role.as_ref().map(|role| (&p.id, role)))
        .collect();
    let mut by_role = BTreeMap::new();
    let mut rows = Vec::new();
    let mut blockers = measured.blockers.clone();
    let mut repairs = Vec::new();
    let mut pending = 0;
    for (i, feature) in review.features.iter().enumerate() {
        let feature_roles: std::collections::BTreeSet<_> = feature
            .parts
            .iter()
            .filter_map(|id| roles.get(id).copied())
            .collect();
        let mut cells = Vec::new();
        for criterion in Criterion::ALL {
            let name = criterion.name();
            let required = review.standard.required(criterion, feature.defining_detail);
            let (Some(j), Some(shortfall)) = (
                feature.ratings.get(criterion),
                feature.shortfall(review.standard, criterion),
            ) else {
                pending += 1;
                cells.push(
                    json!({"criterion":name,"required":required,"status":"unreviewed",
                    "prompt":prompt(criterion)}),
                );
                continue;
            };
            let regressed = j.previous.is_some_and(|g| j.grade < g);
            if shortfall > 0 {
                let mut item = json!({"feature":feature.name,"parts":feature.parts,"criterion":name,
                    "grade":j.grade,"required":required,"regressed":regressed,
                    "observation":j.observation,"action":prompt(criterion),"located":j.located()});
                if let Some(region) = &j.region {
                    item["region"] = json!(region);
                    item["parts_in_region"] = json!(
                        regions
                            .get(&(i, criterion))
                            .map(|p| p.iter().take(4).collect::<Vec<_>>())
                    );
                }
                for (key, text) in [("reference", &j.reference), ("edit", &j.edit)] {
                    if let Some(text) = text {
                        item[key] = json!(text);
                    }
                }
                for role in &feature_roles {
                    *by_role.entry(*role).or_insert(0usize) += 1;
                }
                item["roles"] = json!(feature_roles);
                blockers.push(item.clone());
                repairs.push((shortfall, item));
            }
            cells.push(json!({"criterion":name,"required":required,"rating":j,
                "regressed":regressed,"status":if shortfall>0{"blocked"}else{"pass"}}));
        }
        rows.push(json!({"feature":feature.name,"parts":feature.parts,
            "roles":feature_roles,"visible_pixels":measured.coverage[i],"criteria":cells}));
    }
    // Stable: equal shortfalls keep feature and criterion order.
    repairs.sort_by_key(|(gap, _)| std::cmp::Reverse(*gap));
    json!({"status":review.status,"revision":review.revision,"reference_id":review.reference_id,
        "standard":review.standard,"views":measured.views,"features":rows,
        "shortfalls_by_role":by_role,"blockers":blockers,"unreviewed":pending,"first_repair":repairs.first().map(|(_,item)|item),
        "comparison":review.comparison,
        "scope":"Grades and observations supplied by the reviewer. VRE checks thresholds, regressions against the accepted review and visibility. This is not a physical or export certification."})
}

/// Store a critique of the current revision with the project. Grades below
/// the standard must be located critiques whose regions show their feature.
pub fn record(project: &mut Project, spec: &Record) -> Result<Value> {
    let a = &spec.assessment;
    if a.preview.is_some() {
        return Err(Error::invalid(
            "a stored review covers the committed revision; remove preview",
        )
        .with_target("assessment.preview")
        .with_hint("apply the edit first, or use assess to judge an uncommitted preview"));
    }
    if project.revision() != a.revision {
        return Err(Error::stale(a.revision, project.revision()));
    }
    let mut early = submission(a, a.cameras.clone(), Vec::new());
    early.passes = spec.passes;
    early.validate()?;
    let scene = project.scene()?;
    let measured = measure(&scene, &a.cameras, &a.features)?;
    let regions = check_regions(&scene, &measured, &a.features)?;
    let review = project
        .record_review(Submission {
            accept: spec.accept,
            passes: spec.passes,
            ..submission(a, measured.views.clone(), measured.unseen.clone())
        })?
        .clone();
    let full = describe(&review, &measured, &regions, &scene);
    Ok(json!({
        "review": review.number,
        "revision": review.revision,
        "status": review.status,
        "accepted": review.accepted,
        "comparison": review.comparison,
        "baseline": project.baseline().map(|b| json!({"review": b.review, "revision": b.revision})),
        "shortfalls_by_role":full["shortfalls_by_role"],
        "blockers": full["blockers"].as_array().map_or(0, Vec::len),
        "unreviewed": full["unreviewed"],
        "first_repair": full["first_repair"],
        "passes_allowed": review.passes,
        "next": next_step(&review),
    }))
}

/// What the loop suggests after a review.
fn next_step(review: &Review) -> &'static str {
    use vre_core::review::Verdict;
    match (review.comparison.verdict, review.accepted, review.status) {
        (Verdict::Regressed, ..) => {
            "A grade fell below the accepted review: call revert to restore its state, then try another hypothesis."
        }
        (_, true, Status::MeetsRubric) => {
            "The accepted review meets the rubric. Run the physical and export checks before delivery."
        }
        (_, true, _) => {
            "Run a repair pass on first_repair: a hypothesis and one or two changes, then review again."
        }
        (Verdict::Unchanged, false, _) => {
            "No grade moved: revert, try another hypothesis, or stop if the pass budget is spent."
        }
        (Verdict::Improved, false, _) => {
            "Grades improved without regressing: record the review with accept to keep the gains."
        }
        _ => "Accept a review to set the baseline that repair passes protect and revert restores.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn judgment(grade: u8, observation: &str) -> Option<Judgment> {
        Some(Judgment {
            grade,
            observation: observation.into(),
            previous: None,
            region: None,
            reference: None,
            edit: None,
        })
    }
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
        let j = judgment(3, "Edges remain aligned");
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
    fn stored_review_replays_perspective_after_reload() {
        let (mut project, mut spec) = fixture();
        spec.cameras[0].fov_y_deg = Some(42.);
        record(
            &mut project,
            &Record {
                assessment: spec.clone(),
                accept: true,
                passes: 2,
            },
        )
        .unwrap();
        let restored = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
        let views = &restored.reviews()[0].cameras;
        assert_eq!(views[0].fov_y_deg, Some(42.));
        assert_eq!(views[1].fov_y_deg, None);
        let scene = restored.scene().unwrap();
        for (original, fixed) in spec.cameras.iter().zip(views) {
            assert!(fixed.span.is_some() && fixed.target.is_some());
            assert_eq!(
                render::render(&scene, original).unwrap().rgba,
                render::render(&scene, fixed).unwrap().rgba
            );
        }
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
    #[test]
    fn stored_reviews_need_located_critiques_and_compare_with_the_baseline() {
        let (mut p, mut spec) = fixture();
        spec.features[1].ratings.volume = judgment(1, "The panel reads as a flat card");
        let record_of = |spec: &Assessment, accept| Record {
            assessment: spec.clone(),
            accept,
            passes: 2,
        };
        // An unlocated low grade cannot be stored.
        let error = record(&mut p, &record_of(&spec, true)).unwrap_err();
        assert_eq!(error.target.as_deref(), Some("drape/volume"));
        // A region away from the feature is refused.
        let low = spec.features[1].ratings.volume.as_mut().unwrap();
        low.reference = Some("The sample drapes in two folds".into());
        low.edit = Some("Bend the lower edge backward".into());
        low.region = Some(Region {
            view: 0,
            bounds_px: [0, 0, 3, 3],
        });
        let error = record(&mut p, &record_of(&spec, true)).unwrap_err();
        assert!(error.message.contains("none of drape"), "{error}");
        spec.features[1]
            .ratings
            .volume
            .as_mut()
            .unwrap()
            .region
            .as_mut()
            .unwrap()
            .bounds_px = [20, 20, 44, 44];
        let stored = record(&mut p, &record_of(&spec, true)).unwrap();
        assert_eq!(stored["review"], 1);
        assert_eq!(stored["accepted"], true);
        assert_eq!(stored["first_repair"]["parts_in_region"][0][0], "cloth");
        assert!(p.reviews()[0].cameras[0].span.is_some());
        // assess now reads previous grades from the accepted review.
        p.set_actor("test");
        let edit: Edit = serde_json::from_value(json!({"revision":0,"label":"thicker",
            "changes":[{"op":"define","key":"t","value":1}]}))
        .unwrap();
        edit.commit(&mut p).unwrap();
        spec.revision = 1;
        spec.features[1].ratings.color.as_mut().unwrap().grade = 2;
        let report = assess(&p, &spec).unwrap();
        assert_eq!(report["comparison"]["verdict"], "regressed");
        assert_eq!(report["baseline"]["review"], 1);
        assert_eq!(report["baseline"]["same_document"], false);
        // Previews cannot be stored.
        spec.preview = Some(edit);
        assert!(record(&mut p, &record_of(&spec, false)).is_err());
    }
}
