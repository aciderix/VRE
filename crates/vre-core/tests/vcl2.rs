//! VCL version 2: expressions between controls, derived quantities and the
//! dependency graph that tells an agent what a change reaches.
use serde_json::{Value, json};
use std::collections::BTreeSet;
use vre_core::{Change, Document, ErrorCode, Project};

fn portal() -> Project {
    let text = include_str!("../../../examples/portal.json");
    Project::new(serde_json::from_str(text).unwrap()).unwrap()
}

fn change(value: Value) -> Change {
    serde_json::from_value(value).unwrap()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn derived_quantities_follow_their_inputs() {
    let mut project = portal();
    let values = project.document().values().unwrap();
    assert!((values["span"] - (1.2 + 2.0 * 0.36)).abs() < 1e-6);
    assert!((values["axis"] - (1.2 + 0.36) / 2.0).abs() < 1e-6);
    let before = project.scene().unwrap();
    project.set("opening", 1.5).unwrap();
    let after = project.scene().unwrap();
    let moved: BTreeSet<String> = after
        .parts
        .iter()
        .filter(|p| !before.parts.contains(p))
        .map(|p| p.id.clone())
        .collect();
    // The piers move apart and the lintel lengthens. The keystone, centred on
    // the lintel, keeps its place: a parent's shape does not move a child.
    assert_eq!(moved, set(&["west_pier", "east_pier", "lintel"]));
    let doc = project.document();
    assert_eq!(doc.affected_by("opening").unwrap(), moved);
    assert_eq!(
        doc.derived_dependents("opening"),
        set(&["span", "axis", "proportion"])
    );
    assert_eq!(doc.affected_by("span").unwrap(), set(&["lintel"]));
    // Raising the lintel moves the keystone with it.
    assert_eq!(
        doc.affected_by("height").unwrap(),
        set(&["west_pier", "east_pier", "lintel", "keystone"])
    );
}

#[test]
fn derived_quantities_cannot_be_set_and_ranges_constrain_inputs() {
    let mut project = portal();
    let error = project.set("span", 2.0).unwrap_err();
    assert_eq!(error.code, ErrorCode::Precondition);
    assert!(error.message.contains("opening, pier"), "{}", error.message);
    // Height over opening must stay at least 1.3: a wide opening is refused.
    let error = project.set("opening", 1.9).unwrap_err();
    assert_eq!(error.code, ErrorCode::OutOfRange);
    assert_eq!(error.target.as_deref(), Some("proportion"));
    assert_eq!(project.revision(), 0);
}

#[test]
fn derive_and_undefine_keep_the_graph_consistent() {
    let mut project = portal();
    let rev = project.revision();
    // A clearance derived from another derived quantity.
    project
        .commit(
            rev,
            "derive clearance",
            &[change(json!({"op":"derive","key":"clearance",
            "derived":{"expr":"span - 2 * pier","unit":"m","min":0.5}}))],
        )
        .unwrap();
    assert_eq!(
        project.document().derived_dependents("pier"),
        set(&["span", "axis", "clearance"])
    );
    // Nothing reads the clearance, so it can be removed; the opening cannot.
    let rev = project.revision();
    let used = project
        .commit(
            rev,
            "drop opening",
            &[change(json!({"op":"undefine","key":"opening"}))],
        )
        .unwrap_err();
    assert_eq!(used.code, ErrorCode::Precondition);
    let users = used.details.unwrap()["used_by"].clone();
    assert!(
        users.as_array().unwrap().iter().any(|u| u == "span"),
        "{users}"
    );
    project
        .commit(
            rev,
            "drop clearance",
            &[change(json!({"op":"undefine","key":"clearance"}))],
        )
        .unwrap();
    assert!(!project.document().derived.contains_key("clearance"));
    // A derived quantity cannot shadow a control.
    let rev = project.revision();
    let clash = project
        .commit(
            rev,
            "clash",
            &[change(
                json!({"op":"derive","key":"pier","derived":{"expr":"1"}}),
            )],
        )
        .unwrap_err();
    assert_eq!(clash.code, ErrorCode::AlreadyExists);
}

#[test]
fn cycles_and_unknown_names_are_reported_before_any_geometry() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/portal.json")).unwrap();
    doc.derived.get_mut("span").unwrap().expr = "axis * 2".into();
    doc.derived.get_mut("axis").unwrap().expr = "span / 2".into();
    let error = doc.compile().unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidDocument);
    assert!(
        error.message.contains("cycle") && error.message.contains("axis"),
        "{}",
        error.message
    );
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/portal.json")).unwrap();
    doc.derived.get_mut("span").unwrap().expr = "opening + 2 * pilaster".into();
    let error = doc.compile().unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
    assert_eq!(error.target.as_deref(), Some("pilaster"));
}

#[test]
fn version_1_documents_must_upgrade_before_using_expressions() {
    let doc: Document = serde_json::from_value(json!({
        "version":1,"id":"post","name":"Post","brief":"",
        "parameters":{"height":0.5},
        "parts":[{"id":"shaft","name":"Shaft","shape":{"kind":"lathe","segments":8,
            "profile":[[0,0],[0.05,0],[0.05,"$height"],[0,"$height"]]}}]
    }))
    .unwrap();
    let mut project = Project::new(doc).unwrap();
    let derive = change(json!({"op":"derive","key":"double","derived":{"expr":"2 * height"}}));
    let error = project
        .commit(0, "derive", std::slice::from_ref(&derive))
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidDocument);
    assert!(error.hint.unwrap().contains("upgrade"));
    let upgrade = change(json!({"op":"upgrade","version":2}));
    project
        .commit(0, "upgrade and derive", &[upgrade, derive])
        .unwrap();
    assert_eq!(project.document().version, 2);
    assert!(
        project.journal()[0]
            .operations
            .iter()
            .any(|o| o.op == "upgrade")
    );
    let downgrade = change(json!({"op":"upgrade","version":1}));
    let rev = project.revision();
    assert_eq!(
        project
            .commit(rev, "downgrade", &[downgrade])
            .unwrap_err()
            .code,
        ErrorCode::UnsupportedVersion
    );
    // A version 1 document without the new features keeps its exact form.
    let plain: Value = json!({"version":1,"id":"post","name":"Post","brief":"","parts":[]});
    let doc: Document = serde_json::from_value(plain.clone()).unwrap();
    let written = serde_json::to_value(&doc).unwrap();
    assert!(written.get("derived").is_none());
    assert_eq!(written["version"], 1);
}

#[test]
fn expressions_reach_modifiers_and_recipe_arguments() {
    let doc: Document = serde_json::from_value(json!({
        "version":2,"id":"vase","name":"Vase","brief":"",
        "parameters":{"radius":0.1,"taper":0.5},
        "derived":{"rim":{"expr":"radius * (1 + taper)"}},
        "recipes":{"ring":{"parameters":{"r":0.1},"shape":{"kind":"rosette","petals":6,
            "radius":"$r","amplitude":"=r / 10","wire_radius":0.004}}},
        "parts":[
            {"id":"body","name":"Body","shape":{"kind":"lathe","segments":12,
                "profile":[[0,0],["$radius",0],["$rim",0.3],[0,0.3]]},
             "modifiers":[{"kind":"taper","axis":"z","start":0,"end":0.3,"factor":"=1 - taper / 4"}]},
            {"id":"lip","name":"Lip","position":[0,0,0.3],"shape":{"recipe":"ring","args":{"r":"=rim + 0.01"}}}
        ]
    }))
    .unwrap();
    doc.compile().unwrap();
    assert_eq!(doc.affected_by("taper").unwrap(), set(&["body", "lip"]));
    assert_eq!(doc.dependencies()["radius"], set(&["body", "lip"]));
    let mut broken = doc.clone();
    broken.parts[0].modifiers.clear();
    broken.parts[0].position[0] = json!("=1 / (taper - 0.5)");
    let error = broken.compile().unwrap_err();
    assert_eq!(error.code, ErrorCode::OutOfRange);
    assert_eq!(error.target.as_deref(), Some("body"));
}
