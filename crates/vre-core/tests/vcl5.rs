use serde_json::{Value, json};
use vre_core::{Change, ErrorCode, Project};

const V4: &[u8] = include_bytes!("../../../tests/fixtures/delivery-vcl4.json");
fn edit(check: Value) -> Vec<Change> {
    serde_json::from_value(json!([{"op":"upgrade","version":5},
        {"op":"requirements","requirements":{"intent":"partial_preservation","viewing_distances_m":[1.25,4.],
        "exclusions":["No rig"],"checks":{"seat":check}}}])).unwrap()
}

#[test]
fn the_delivery_brief_is_revision_bound_and_reversible() {
    let mut p = Project::from_bytes(V4).unwrap();
    let before = p.scene().unwrap();
    let changes =
        edit(json!({"kind":"extent","part":"east_base_1","axis":"x","min_m":0.95,"max_m":1.05}));
    let error = p.commit(0, "no upgrade", &changes[1..]).unwrap_err();
    assert!(error.hint.unwrap().contains("\"version\":5"));
    assert_eq!(p.revision(), 0);
    p.commit(0, "protect east seat", &changes).unwrap();
    assert_eq!(p.document().required_version(), 5);
    assert_eq!(p.scene().unwrap(), before);
    let mut p = Project::from_bytes(&p.to_bytes().unwrap()).unwrap();
    let requirement = p.document().requirements.clone().unwrap();
    assert_eq!(requirement.exclusions, ["No rig"]);
    assert_eq!(
        p.journal().last().unwrap().operations.last().unwrap().op,
        "requirements"
    );
    p.undo().unwrap();
    assert_eq!(p.document().version, 4);
    assert!(
        !serde_json::to_string(p.document())
            .unwrap()
            .contains("requirements")
    );
    p.redo().unwrap();
    let mut root = p.document().parts[1].clone();
    root.repeat.as_mut().unwrap().count = json!(1);
    let err = p
        .commit(
            p.revision(),
            "drop target",
            &[Change::Put {
                part: Box::new(root),
            }],
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotFound);
    assert_eq!(err.target.as_deref(), Some("east_base_1"));
    p.commit(
        p.revision(),
        "remove checks",
        &[Change::ClearRequirements {}],
    )
    .unwrap();
    assert!(p.document().requirements.is_none());
    p.undo().unwrap();
    assert_eq!(p.document().requirements.as_ref(), Some(&requirement));
}

#[test]
fn bad_briefs_cannot_enter_history() {
    let mut p = Project::from_bytes(V4).unwrap();
    for check in [
        json!({"kind":"bytes","max":0}),
        json!({"kind":"gap","a":"floor","b":"floor","min_m":0.001}),
        json!({"kind":"extent","axis":"x","min_m":0.5,"max_m":0.1}),
        json!({"kind":"extent","part":"west_0","axis":"x","min_m":0.,"max_m":1.}),
    ] {
        assert!(p.commit(0, "bad brief", &edit(check)).is_err());
    }
    for (field, val) in [
        ("checks", json!({})),
        ("exclusions", json!([" "])),
        ("viewing_distances_m", json!([0.])),
    ] {
        let mut changes = serde_json::to_value(edit(json!({"kind":"joints"}))).unwrap();
        changes[1]["requirements"][field] = val;
        let changes: Vec<Change> = serde_json::from_value(changes).unwrap();
        assert!(p.commit(0, "bad metadata", &changes).is_err());
    }
    assert_eq!(p.revision(), 0);
}
