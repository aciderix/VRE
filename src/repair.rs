//! Repair passes: a hypothesis and one or two changes that address one
//! located critique of the latest review. The pass is measured at the
//! review's fixed cameras before anything is committed; when a check fails
//! the project keeps its last good state and only the attempt is recorded.
use crate::{
    Edit,
    clearance::{self, Clearance},
    delivery,
    render::{self, Camera, Mode},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::review::{Attempt, Criterion, Feature, Review};
use vre_core::{Error, Project, Result, Scene};

/// Contacts one pass may check.
pub const MAX_CONTACTS: usize = 4;
/// Share of a protected feature's visible pixels a pass may cover, per view.
pub const MAX_OCCLUSION: f64 = 0.1;
/// Part IDs listed per field of a report; the totals are always given.
const LISTED: usize = 32;

/// The first part IDs of a set, in order, so a report stays bounded when a
/// control drives hundreds of parts.
fn first<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    ids.into_iter().take(LISTED).collect()
}

/// Arguments of the `repair` tool.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Repair {
    /// One or two changes at the current revision, exactly as accepted by
    /// preview. The label becomes the revision's label.
    pub edit: Edit,
    /// A feature of the latest review.
    pub feature: String,
    /// Its blocked criterion that this pass addresses.
    pub criterion: Criterion,
    /// Why these changes should correct the critique, 1..=512 bytes.
    pub hypothesis: String,
    /// Features whose parts must keep their geometry and material. Defaults
    /// to every feature of the review except the target and the whole object,
    /// and to none when the target is the whole object.
    #[serde(default)]
    pub protect: Option<Vec<String>>,
    /// Up to four contacts that must stay within tolerance with no witnessed
    /// crossing after the change.
    #[serde(default)]
    pub contacts: Vec<Clearance>,
}

/// The part ID at each pixel, and visible pixels per part ID.
type Coverage = (Vec<Option<String>>, BTreeMap<String, usize>);

/// Visible pixels per part ID in one view.
fn pixels(scene: &Scene, camera: &Camera) -> Result<Coverage> {
    let frame = render::render(
        scene,
        &Camera {
            mode: Mode::Ids,
            ..camera.clone()
        },
    )?;
    let mut counts = BTreeMap::new();
    let owners: Vec<_> = frame
        .owners()
        .map(|owner| {
            owner.map(|i| {
                let id = scene.parts[i].id.clone();
                *counts.entry(id.clone()).or_default() += 1;
                id
            })
        })
        .collect();
    Ok((owners, counts))
}

fn count(counts: &BTreeMap<String, usize>, parts: &BTreeSet<&str>) -> usize {
    parts.iter().filter_map(|p| counts.get(*p)).sum()
}

/// Open, non-manifold and inconsistently wound edges of one part. Open
/// edges do not count on a double-sided material, which marks an
/// intentional sheet such as a leaf or a banner.
fn topology_issues(scene: &Scene, id: &str) -> u64 {
    let Some(part) = scene.parts.iter().find(|p| p.id == id) else {
        return 0;
    };
    let Some(mesh) = &part.mesh else {
        return 0;
    };
    let report = delivery::topology(mesh);
    let mut keys = vec!["non_manifold_edges", "winding_conflicts"];
    if !part.material.double_sided {
        keys.push("boundary_edges");
    }
    keys.iter().filter_map(|k| report[*k].as_u64()).sum()
}

fn check(name: &str, passed: bool, evidence: Value) -> Value {
    let mut item = json!({"check": name, "passed": passed});
    if let (Value::Object(map), Value::Object(extra)) = (&mut item, evidence) {
        map.extend(extra);
    }
    item
}

/// Measure a pass and record it. A pass whose checks all succeed commits its
/// changes as one revision; a failed check leaves the document unchanged.
pub fn run(project: &mut Project, spec: &Repair) -> Result<Value> {
    if !(1..=2).contains(&spec.edit.changes.len()) {
        return Err(Error::range("a repair pass holds one or two changes")
            .with_target("edit.changes")
            .with_hint("split a larger correction into several passes, each reviewed"));
    }
    if spec.contacts.len() > MAX_CONTACTS {
        return Err(Error::range("at most four contacts per pass").with_target("contacts"));
    }
    let review: Review = project
        .check_pass(spec.edit.revision, &spec.feature, spec.criterion)?
        .clone();
    let target = review.feature(&spec.feature)?;
    // A critique of the whole object may change any part unless protected explicitly.
    let whole = review.features[0].name == target.name;
    let protected: Vec<&Feature> = match &spec.protect {
        Some(names) => {
            if names.len() > review.features.len() {
                return Err(Error::range(
                    "protect lists more features than the review has",
                ));
            }
            names
                .iter()
                .map(|name| {
                    if *name == target.name {
                        Err(Error::invalid("the target feature cannot be protected")
                            .with_target(name))
                    } else {
                        review.feature(name)
                    }
                })
                .collect::<Result<_>>()?
        }
        None if whole => Vec::new(),
        None => review
            .features
            .iter()
            .skip(1)
            .filter(|f| f.name != target.name)
            .collect(),
    };
    if spec.edit.changes.iter().any(|change| {
        matches!(
            change,
            vre_core::Change::Requirements { .. } | vre_core::Change::ClearRequirements {}
        )
    }) {
        return Err(
            Error::precondition("edit delivery requirements separately from a repair")
                .with_target("edit.changes"),
        );
    }
    let before = project.scene()?;
    let after = spec.edit.preview(project)?;
    let target_parts: BTreeSet<&str> = target.parts.iter().map(String::as_str).collect();
    let guarded: BTreeSet<&str> = protected
        .iter()
        .flat_map(|f| &f.parts)
        .map(String::as_str)
        .filter(|id| !target_parts.contains(id))
        .collect();

    // Parts whose compiled geometry or material changed, appeared or vanished.
    let mut changed = BTreeSet::new();
    for part in &after.parts {
        if !before
            .parts
            .iter()
            .any(|p| p.id == part.id && p.mesh == part.mesh && p.material == part.material)
        {
            changed.insert(part.id.as_str());
        }
    }
    for part in &before.parts {
        if !after.parts.iter().any(|p| p.id == part.id) {
            changed.insert(part.id.as_str());
        }
    }
    let touched: Vec<_> = changed.intersection(&guarded).copied().collect();

    let mut views = Vec::new();
    // Pixels whose visible part changed, and visible pixels of changed parts.
    let (mut swaps, mut shown) = (0usize, 0usize);
    let mut occluded = Vec::new();
    let mut target_visible = Vec::new();
    for (k, camera) in review.cameras.iter().enumerate() {
        let (old, old_counts) = pixels(&before, camera)?;
        let (new, new_counts) = pixels(&after, camera)?;
        let swapped = old.iter().zip(&new).filter(|(a, b)| a != b).count();
        let changed_visible = count(&old_counts, &changed).max(count(&new_counts, &changed));
        swaps += swapped;
        shown += changed_visible;
        let target_pixels = if whole {
            [old_counts.values().sum(), new_counts.values().sum()]
        } else {
            [
                count(&old_counts, &target_parts),
                count(&new_counts, &target_parts),
            ]
        };
        target_visible.push(target_pixels[1]);
        for feature in &protected {
            let parts: BTreeSet<&str> = feature
                .parts
                .iter()
                .map(String::as_str)
                .filter(|id| !target_parts.contains(id))
                .collect();
            let (was, now) = (count(&old_counts, &parts), count(&new_counts, &parts));
            if was > 0 && (now as f64) < (was as f64) * (1. - MAX_OCCLUSION) {
                occluded.push(json!({"feature": feature.name, "view": k,
                    "visible_pixels": [was, now]}));
            }
        }
        views.push(json!({"view": k, "changed_pixels": swapped,
            "target_pixels": target_pixels}));
    }
    let visible = if whole {
        target_visible.iter().all(|&n| n > 0)
    } else {
        target_visible.iter().any(|&n| n > 0)
    };
    let worse: Vec<_> = changed
        .iter()
        .filter(|id| topology_issues(&after, id) > topology_issues(&before, id))
        .collect();
    let mut contacts = Vec::new();
    let mut contacts_ok = true;
    for contact in &spec.contacts {
        let measured = clearance::measure(&after, contact)?;
        let ok = measured["relation"] == "near" && measured["crossing"].is_null();
        contacts_ok &= ok;
        contacts.push(json!({"a": contact.a, "b": contact.b, "passed": ok,
            "distance_m": measured["distance_m"], "crossing": !measured["crossing"].is_null()}));
    }

    let mut checks = vec![
        check(
            "protected",
            touched.is_empty(),
            json!({"changed_protected_parts": first(touched.iter().copied()),
                "changed_protected_total": touched.len()}),
        ),
        check(
            "occlusion",
            occluded.is_empty(),
            json!({"occluded": occluded,
            "limit": MAX_OCCLUSION}),
        ),
        check("visibility", visible, json!({})),
        check(
            "effect",
            swaps + shown > 0,
            json!({"swapped_pixels": swaps, "changed_part_pixels": shown}),
        ),
        check(
            "topology",
            worse.is_empty(),
            json!({"worse_parts": first(worse.iter().map(|id| **id)), "worse_total": worse.len()}),
        ),
        check("contacts", contacts_ok, json!({"measured": contacts})),
    ];
    if before
        .parts
        .iter()
        .chain(&after.parts)
        .any(|p| !p.relations.is_empty())
    {
        let issues = crate::assembly::regressions(&before, &after);
        checks.push(check(
            "relations",
            issues.is_empty(),
            json!({"examples":issues}),
        ));
    }
    let failed: Vec<String> = checks
        .iter()
        .filter(|c| c["passed"] == false)
        .filter_map(|c| c["check"].as_str().map(str::to_owned))
        .collect();
    let pass = project
        .record_pass(Attempt {
            expected: spec.edit.revision,
            label: spec.edit.label.clone(),
            feature: spec.feature.clone(),
            criterion: spec.criterion,
            hypothesis: spec.hypothesis.clone(),
            changes: spec.edit.changes.clone(),
            failed,
        })?
        .clone();
    let (used, allowed) = project.pass_budget().unwrap_or_default();
    let applied = pass.revision.is_some();
    Ok(json!({
        "pass": pass.number,
        "status": if applied { "applied" } else { "rejected" },
        "review": pass.review,
        "feature": pass.feature,
        "criterion": pass.criterion,
        "revision": project.revision(),
        "changed": first(changed.iter().copied()),
        "changed_total": changed.len(),
        "checks": checks,
        "views": views,
        "budget": {"used": used, "allowed": allowed},
        "next": if applied {
            "Render the review cameras, grade the feature and its neighbours, then record a review. Revert if a grade falls below the accepted review."
        } else {
            "Nothing changed. Adjust the hypothesis or the changes and try another pass, or record a review."
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assessment::{Assessment, Judgment, Ratings, Record, Region, Standard, record};

    fn project() -> Project {
        Project::new(
            serde_json::from_value(json!({
                "version":1,"id":"pair","name":"Two blocks","brief":"A post beside a crate",
                "parameters":{"post":0.5,"crate":0.3},
                "parts":[
                  {"id":"post","name":"Post","position":[-0.5,0,0],"shape":{"kind":"extrude","depth":0.2,
                    "profile":[[-0.1,0],[0.1,0],[0.1,"$post"],[-0.1,"$post"]]}},
                  {"id":"crate","name":"Crate","position":[0.5,0,0],"shape":{"kind":"extrude","depth":0.2,
                    "profile":[[-0.2,0],[0.2,0],[0.2,"$crate"],[-0.2,"$crate"]]}}
                ]
            }))
            .unwrap(),
        )
        .unwrap()
    }

    fn graded(grade: u8, region: Option<Region>) -> Option<Judgment> {
        Some(Judgment {
            grade,
            observation: format!("grade {grade}"),
            previous: None,
            reference: region
                .as_ref()
                .map(|_| "The post is twice the crate's height".into()),
            edit: region.as_ref().map(|_| "Raise the post".into()),
            region,
        })
    }

    fn review(project: &mut Project) {
        let camera = Camera {
            width: 96,
            height: 96,
            ..Camera::default()
        };
        let all = Ratings {
            composition: graded(3, None),
            identity: graded(3, None),
            color: graded(3, None),
            volume: graded(3, None),
            detail: graded(3, None),
        };
        let spec = Assessment {
            revision: project.revision(),
            reference_id: "sketch".into(),
            standard: Standard::Delivery,
            cameras: [camera.clone(), Camera { yaw: 30., ..camera }],
            features: vec![
                vre_core::review::Feature {
                    name: "pair".into(),
                    parts: vec![],
                    defining_detail: false,
                    ratings: all.clone(),
                },
                vre_core::review::Feature {
                    name: "post".into(),
                    parts: vec!["post".into()],
                    defining_detail: false,
                    ratings: Ratings {
                        composition: graded(
                            1,
                            Some(Region {
                                view: 0,
                                bounds_px: [0, 0, 48, 96],
                            }),
                        ),
                        ..all.clone()
                    },
                },
                vre_core::review::Feature {
                    name: "crate".into(),
                    parts: vec!["crate".into()],
                    defining_detail: false,
                    ratings: all,
                },
            ],
            preview: None,
        };
        record(
            project,
            &Record {
                assessment: spec,
                accept: true,
                passes: 3,
            },
        )
        .unwrap();
    }

    fn pass(project: &Project, key: &str, value: f32) -> Repair {
        serde_json::from_value(json!({
            "edit": {"revision": project.revision(), "label": format!("set {key}"),
                     "changes": [{"op":"set","key":key,"value":value}]},
            "feature": "post", "criterion": "composition",
            "hypothesis": "A taller post restores the reference proportion"
        }))
        .unwrap()
    }

    #[test]
    fn a_pass_that_touches_a_protected_neighbour_changes_nothing() {
        let mut p = project();
        review(&mut p);
        let revision = p.revision();
        let report = {
            let spec = pass(&p, "crate", 0.6);
            run(&mut p, &spec)
        }
        .unwrap();
        assert_eq!(report["status"], "rejected", "{report}");
        assert_eq!(report["checks"][0]["changed_protected_parts"][0], "crate");
        assert_eq!(p.revision(), revision);
        assert_eq!(p.passes()[0].failed, ["protected"]);

        let report = {
            let spec = pass(&p, "post", 0.9);
            run(&mut p, &spec)
        }
        .unwrap();
        assert_eq!(report["status"], "applied", "{report}");
        assert_eq!(report["changed"], json!(["post"]));
        assert!(
            report["views"][0]["target_pixels"][1].as_u64()
                > report["views"][0]["target_pixels"][0].as_u64()
        );
        assert_eq!(p.revision(), revision + 1);
        assert_eq!(report["budget"], json!({"used": 2, "allowed": 3}));
    }

    #[test]
    fn passes_without_effect_or_beyond_two_changes_are_refused() {
        let mut p = project();
        review(&mut p);
        // Setting the current value changes nothing visible.
        let report = {
            let spec = pass(&p, "post", 0.5);
            run(&mut p, &spec)
        }
        .unwrap();
        assert_eq!(report["status"], "rejected");
        assert!(p.passes()[0].failed.contains(&"effect".to_string()));
        let mut large = pass(&p, "post", 0.6);
        large.edit.changes = vec![large.edit.changes[0].clone(); 3];
        assert_eq!(
            run(&mut p, &large).unwrap_err().code,
            vre_core::ErrorCode::OutOfRange
        );
        let mut erase = pass(&p, "post", 0.6);
        erase
            .edit
            .changes
            .push(vre_core::Change::ClearRequirements {});
        assert_eq!(
            run(&mut p, &erase).unwrap_err().target.as_deref(),
            Some("edit.changes")
        );
        // Only blocked cells can be addressed.
        let mut passing = pass(&p, "post", 0.6);
        passing.criterion = Criterion::Color;
        assert_eq!(
            run(&mut p, &passing).unwrap_err().code,
            vre_core::ErrorCode::Precondition
        );
    }

    #[test]
    fn open_edges_fail_a_pass_unless_the_material_declares_a_sheet() {
        let mut p = project();
        review(&mut p);
        let sheet = |material: Option<&str>| {
            json!({"op":"put","part":{"id":"post","name":"Post","position":[-0.5,0,0],
                "material":material,"shape":{"kind":"surface",
                "positions":[[-0.1,0,0.1],[0.1,0,0.1],[0.1,0.9,0.1],[-0.1,0.9,0.1]],
                "indices":[[0,1,2],[0,2,3]]}}})
        };
        let mut open = pass(&p, "post", 0.9);
        open.edit.changes = vec![serde_json::from_value(sheet(None)).unwrap()];
        let report = run(&mut p, &open).unwrap();
        assert_eq!(report["status"], "rejected");
        assert_eq!(report["checks"][4]["worse_parts"], json!(["post"]));
        let mut declared = pass(&p, "post", 0.9);
        declared.edit.changes = vec![
            serde_json::from_value(json!({"op":"material","id":"banner",
                "material":{"color":[0.6,0.1,0.1],"double_sided":true}}))
            .unwrap(),
            serde_json::from_value(sheet(Some("banner"))).unwrap(),
        ];
        let report = run(&mut p, &declared).unwrap();
        assert_eq!(report["status"], "applied", "{report}");
    }

    #[test]
    fn a_whole_object_critique_protects_only_the_features_it_names() {
        let mut p = project();
        review(&mut p);
        // Review again with a located critique of the whole object.
        let mut latest = p.reviews()[0].clone();
        latest.features[0].ratings.composition = graded(
            1,
            Some(Region {
                view: 0,
                bounds_px: [0, 0, 96, 96],
            }),
        );
        let spec = Assessment {
            revision: p.revision(),
            reference_id: latest.reference_id,
            standard: latest.standard,
            cameras: latest.cameras,
            features: latest.features,
            preview: None,
        };
        record(
            &mut p,
            &Record {
                assessment: spec,
                accept: false,
                passes: 2,
            },
        )
        .unwrap();
        let mut whole = pass(&p, "crate", 0.6);
        whole.feature = "pair".into();
        whole.protect = Some(vec!["crate".into()]);
        let report = run(&mut p, &whole).unwrap();
        assert_eq!(report["status"], "rejected");
        whole.protect = None;
        let report = run(&mut p, &whole).unwrap();
        assert_eq!(report["status"], "applied", "{report}");
    }

    #[test]
    fn revert_restores_the_accepted_state_after_a_regressing_pass() {
        let mut p = project();
        review(&mut p);
        let accepted = p.document().clone();
        {
            let spec = pass(&p, "post", 0.9);
            run(&mut p, &spec)
        }
        .unwrap();
        assert_ne!(*p.document(), accepted);
        p.revert(p.revision()).unwrap();
        assert_eq!(*p.document(), accepted);
    }

    #[test]
    fn repair_cannot_detach_a_joint_or_discard_its_requirement() {
        let mut doc = json!(project().document());
        doc["version"] = json!(4);
        doc["parts"][0]["relations"] = json!([{"kind":"attached_to","target":"cap"}]);
        doc["parts"].as_array_mut().unwrap().push(json!({
            "id":"cap","name":"Cap","position":[-0.5,0.5,0],
            "shape":{"kind":"extrude","depth":0.2,"profile":[[-0.1,0],[0.1,0],[0.1,0.05],[-0.1,0.05]]}
        }));
        let mut p = Project::new(serde_json::from_value(doc).unwrap()).unwrap();
        review(&mut p);
        let mut spec = pass(&p, "post", 0.35);
        let report = run(&mut p, &spec).unwrap();
        assert_eq!(report["status"], "rejected", "{report}");
        assert_eq!(p.passes()[0].failed, ["relations"]);
        assert_eq!(p.revision(), 0);
        let mut post = p.document().parts[0].clone();
        post.relations.clear();
        spec.edit.changes.push(vre_core::Change::Put {
            part: Box::new(post),
        });
        let report = run(&mut p, &spec).unwrap();
        assert_eq!(report["status"], "rejected", "{report}");
        assert_eq!(p.passes()[1].failed, ["relations"]);
        assert_eq!(p.revision(), 0);
        assert!(p.undo().is_err());
    }
}
