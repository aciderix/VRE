use serde_json::{Value, json};
use std::path::Path;
use vre_core::{Change, Document, Project, ProjectFile};

fn fixture() -> Value {
    json!({
        "version":1,"id":"garden","name":"Garden","brief":"Two petals",
        "parameters":{"rise":1.0,"thickness":0.1},
        "recipes":{"petal":{"parameters":{"height":0.1},"shape":{
            "kind":"extrude","depth":"$height","profile":[[0,0],[1,0],[0,1]]
        }}},
        "parts":[
            {"id":"child","name":"Petal","parent":"stem",
             "shape":{"recipe":"petal","args":{"height":{"param":"thickness","scale":2}}}},
            {"id":"stem","name":"Stem","position":[0,"$rise",0]},
            {"id":"neighbor","name":"Other petal","shape":{"recipe":"petal"}}
        ]
    })
}

fn project() -> Project {
    Project::new(serde_json::from_value(fixture()).unwrap()).unwrap()
}

#[test]
fn forward_references_and_recomputation_affect_only_dependent_parts() {
    let mut p = project();
    let before = p.scene().unwrap();
    let change = Change::Set {
        key: "rise".to_owned(),
        value: 2.,
    };
    let candidate = p
        .preview(std::slice::from_ref(&change))
        .unwrap()
        .compile()
        .unwrap();
    assert_eq!(p.scene().unwrap(), before);
    assert_eq!(p.revision(), 0);
    assert_eq!(vre::diff(&before, &candidate)["changed"], json!(["child"]));
    p.commit(0, "raise stem", &[change]).unwrap();
    assert_eq!(p.scene().unwrap(), candidate);
    let part = candidate.parts.iter().find(|p| p.id == "child").unwrap();
    let mesh = part.mesh.as_ref().unwrap();
    assert!(mesh.positions.contains(&[0., 2., 0.2]));
    assert_eq!(p.document().world_transform("child").unwrap().w_axis.y, 2.);
}

#[test]
fn transactions_roll_back_on_late_failure_or_stale_revision() {
    let mut p = project();
    let original = serde_json::to_value(&p).unwrap();
    let changes = vec![
        Change::Set {
            key: "rise".into(),
            value: 2.,
        },
        Change::Remove { id: "stem".into() },
    ];
    assert!(p.commit(0, "bad deletion", &changes).is_err());
    assert!(p.commit(1, "stale", &changes[..1]).is_err());
    assert!(p.set("thickness", -1.).is_err());
    assert_eq!(serde_json::to_value(&p).unwrap(), original);
    assert!(p.undo().is_err());
    p.set("rise", 2.).unwrap();
    p.undo().unwrap();
    assert!(p.can_redo());
    p.set("rise", 3.).unwrap();
    assert!(!p.can_redo());
    assert_eq!(p.revision(), 3);
}

#[test]
fn rejects_broken_references_invalid_shapes_and_cycles() {
    for (pointer, value) in [
        ("/parts/0/id", json!("stem")),
        ("/parts/1/parent", json!("child")),
        ("/parts/0/parent", json!("missing")),
        ("/parts/1/position/1", json!("$missing")),
        ("/recipes/petal/shape", json!({"recipe":"petal"})),
        ("/parts/0/shape", json!({"kind":"misspelled"})),
        ("/parts/0/material", json!("missing")),
        ("/version", json!(42)),
    ] {
        let mut f = fixture();
        let (container, key) = pointer.rsplit_once('/').unwrap();
        let parent = f.pointer_mut(container).unwrap();
        if let Ok(i) = key.parse::<usize>() {
            parent[i] = value
        } else {
            parent[key] = value
        }
        let doc: Document = serde_json::from_value(f).unwrap();
        assert!(doc.compile().is_err(), "{pointer} accepted");
    }
}

#[test]
fn preserve_identity_and_history_across_disk_roundtrip() {
    let folder = std::env::temp_dir().join(format!("vre-roundtrip-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("garden.vre");
    let mut p = project();
    let original = p.scene().unwrap();
    let mut file = ProjectFile::create(&path, &p).unwrap();
    p.set("rise", 2.).unwrap();
    file.save(&p).unwrap();
    let (mut reopened_file, mut reopened) = ProjectFile::open(&path).unwrap();
    assert_eq!(reopened.scene().unwrap(), p.scene().unwrap());
    assert_eq!(reopened.document(), p.document());
    reopened.undo().unwrap();
    reopened_file.save(&reopened).unwrap();
    // The first session's view of the file is now out of date.
    assert_eq!(
        file.save(&p).unwrap_err().code,
        vre_core::ErrorCode::Conflict
    );
    assert_eq!(reopened.scene().unwrap(), original);
    let mut restored = Project::load(&path).unwrap();
    restored.redo().unwrap();
    assert_eq!(restored.scene().unwrap(), p.scene().unwrap());
    for (key, value) in [("format_version", 9), ("cursor", 100)] {
        let mut invalid = serde_json::to_value(&restored).unwrap();
        invalid[key] = json!(value);
        let file = folder.join("bad.vre");
        std::fs::write(&file, invalid.to_string()).unwrap();
        assert!(Project::load(&file).is_err());
    }
    assert!(vre_core::write_atomic(&folder, b"cannot replace directory").is_err());
    assert_eq!(Project::load(&path).unwrap().scene().unwrap(), original);
    // No temporary file survives the failed replacement. The lock file stays.
    let names: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.ends_with(".vre-lock"))
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn relic_preserves_relief_and_identity_through_delivery() {
    let mut p = vre::relic().unwrap();
    let edit: vre::Edit = vre_core::read_json(Path::new("examples/refine.json")).unwrap();
    let preview = edit.preview(&p).unwrap();
    let changed = vre::diff(&p.scene().unwrap(), &preview);
    assert_eq!(changed["changed"].as_array().unwrap().len(), 7);
    edit.commit(&mut p).unwrap();
    assert_eq!(p.scene().unwrap(), preview);
    let bytes = vre::delivery::glb(&preview).unwrap();
    let restored = vre::delivery::import_glb(&bytes)
        .unwrap()
        .compile()
        .unwrap();
    assert_eq!(preview.parts, restored.parts);
    assert_eq!(bytes, vre::delivery::glb(&restored).unwrap());
}
