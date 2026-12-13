use serde_json::{Value, json};
use vre_core::{Change, ErrorCode, Project};

const V3: &[u8] = include_bytes!("../../../tests/fixtures/assembly-vcl3.json");

fn source() -> Value {
    let mut doc: Value = serde_json::from_slice(V3).unwrap();
    doc["version"] = json!(4);
    doc
}

#[test]
fn explicit_upgrade_binds_shared_frames_and_round_trips() {
    let mut p = Project::from_bytes(V3).unwrap();
    let before = p.scene().unwrap();
    assert_eq!(p.document().required_version(), 3);
    let mut doc = source();
    doc["parts"][2]["relations"] = json!([{"kind":"rests_on","target":"floor"}]);
    doc["parts"][3]["relations"] = json!([{"kind":"rests_on","target":"west_base"}]);
    let changes: Vec<Change> = serde_json::from_value(json!([
        {"op":"upgrade","version":4},
        {"op":"put","part": doc["parts"][2]},
        {"op":"put","part": doc["parts"][3]}
    ]))
    .unwrap();
    let err = p.commit(0, "missing upgrade", &changes[1..]).unwrap_err();
    assert!(err.hint.unwrap().contains("\"version\":4"));
    assert_eq!(p.revision(), 0);
    p.commit(0, "bind seats", &changes).unwrap();
    assert_eq!(p.document().required_version(), 4);
    let mut reopened = Project::from_bytes(&p.to_bytes().unwrap()).unwrap();
    let scene = reopened.scene().unwrap();
    for part in &scene.parts {
        assert_eq!(
            part.mesh,
            before.parts.iter().find(|q| q.id == part.id).unwrap().mesh
        );
        if part.id.contains("_post_") {
            assert_eq!(part.relations[0].target(), part.parent.as_deref());
        } else if part.id.contains("_base_") {
            assert_eq!(part.relations[0].target(), Some("floor"));
        }
    }
    assert!(scene.parts.iter().any(|p| p.id == "east_post_1_0"));
    reopened.undo().unwrap();
    assert_eq!(reopened.document().version, 3);
    assert_eq!(reopened.scene().unwrap(), before);
    assert!(
        !serde_json::to_string(reopened.document())
            .unwrap()
            .contains("relations")
    );
    reopened.redo().unwrap();
    assert_eq!(scene, reopened.scene().unwrap());
    // Reducing the repeat count must not leave a dangling absolute target.
    let mut literal = source();
    literal["parts"][0]["relations"] = json!([{"kind":"attached_to","target":"east_post_1_0"}]);
    let mut project = Project::from_bytes(&serde_json::to_vec(&literal).unwrap()).unwrap();
    literal["parts"][1]["repeat"]["count"] = json!(1);
    let change = serde_json::from_value(json!({"op":"put","part":literal["parts"][1]})).unwrap();
    let err = project.commit(0, "remove target", &[change]).unwrap_err();
    assert_eq!(err.target.as_deref(), Some("east_post_1_0"));
    assert_eq!(project.revision(), 0);
}

#[test]
fn invalid_relations_are_rejected_before_measurement() {
    for (i, list, code) in [
        (
            2,
            json!([{"kind":"attached_to","target":"floor","tolerance_m":0.1}]),
            ErrorCode::OutOfRange,
        ),
        (
            2,
            json!([{"kind":"rests_on","target":"west_base"}]),
            ErrorCode::InvalidDocument,
        ),
        (
            2,
            json!([{"kind":"inset_into","target":"west"}]),
            ErrorCode::InvalidDocument,
        ),
        (
            2,
            json!([{"kind":"attached_to","target":"missing"}]),
            ErrorCode::NotFound,
        ),
        (1, json!([{"kind":"free"}]), ErrorCode::InvalidDocument),
        (
            2,
            json!([{"kind":"free","target":"floor"}]),
            ErrorCode::InvalidDocument,
        ),
        (
            2,
            json!([{"kind":"free"},{"kind":"attached_to","target":"floor"}]),
            ErrorCode::InvalidDocument,
        ),
        (
            2,
            json!([{"kind":"inset_into","target":"floor"},{"kind":"rests_on","target":"floor"}]),
            ErrorCode::InvalidDocument,
        ),
        (2, json!([{"kind":"rests_on"}]), ErrorCode::InvalidDocument),
        (
            2,
            json!(vec![json!({"kind":"free"}); 17]),
            ErrorCode::LimitExceeded,
        ),
    ] {
        let mut doc = source();
        doc["parts"][i]["relations"] = list;
        let err = Project::from_bytes(&serde_json::to_vec(&doc).unwrap()).unwrap_err();
        assert_eq!(err.code, code, "{err:?}");
    }
}

#[test]
fn generated_roles_and_evidence_stay_local_to_the_declaration() {
    let mut doc = source();
    doc["parts"][2]["role"] = json!("stone base");
    doc["parts"][2]["provenance"] =
        json!({"kind":"completed","evidence":"Back obscured by the stair"});
    let project = Project::from_bytes(&serde_json::to_vec(&doc).unwrap()).unwrap();
    assert_eq!(project.document().required_version(), 4);
    let scene = project.scene().unwrap();
    let east = scene.parts.iter().find(|p| p.id == "east_base_0").unwrap();
    assert_eq!(east.role.as_deref(), Some("stone base"));
    assert_eq!(
        east.provenance.as_ref().unwrap().kind,
        vre_core::Origin::Completed
    );
    assert!(
        scene
            .parts
            .iter()
            .filter(|p| p.id.contains("post"))
            .all(|p| p.provenance.is_none())
    );
    for (field, invalid) in [
        ("role", json!("  ")),
        ("role", json!("a".repeat(81))),
        ("provenance", json!({"kind":"observed","evidence":" "})),
        ("provenance", json!({"kind":"observed"})),
        ("provenance", json!({"kind":"guess","evidence":"hidden"})),
    ] {
        let mut bad = doc.clone();
        bad["parts"][2][field] = invalid;
        assert!(Project::from_bytes(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
}
