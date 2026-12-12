use super::*;
use crate::render::png_rgba;

fn fixture() -> (Project, Review, Vec<u8>) {
    let project=Project::new(serde_json::from_value(json!({
        "version":1,"id":"test","name":"Panel","brief":"Place the tile",
        "parameters":{"x":-0.4},
        "parts":[{"id":"tile","name":"Tile","position":["$x",0,0],
            "shape":{"kind":"vector_relief","d":"M-2 -2H2V2H-2Z","scale":0.1,"depth":0.1,"tolerance":0.001}}]
    })).unwrap()).unwrap();
    let spec: Review = serde_json::from_value(json!({
        "reference_id":"tile target",
        "camera":{"width":96,"height":64,"target":[0,0,0],"span":1.5,"transparent":true},
        "mask":{"kind":"alpha","threshold":128},
        "candidates":[{"missing":0},{"x":0.2},{"x":0.4},{"x":0.4}]
    }))
    .unwrap();
    let mut desired = project.clone();
    desired.set("x", 0.4).unwrap();
    let png = render::render(&desired.scene().unwrap(), &spec.camera)
        .unwrap()
        .png()
        .unwrap();
    (project, spec, png)
}
#[test]
fn compared_edits_are_revision_bound_and_reversible() {
    let (mut project, spec, png) = fixture();
    let result = compare(&project, &png, &spec, true).unwrap();
    let report = result.report;
    assert_eq!(report["baseline"]["first_check"]["kind"], "outline");
    assert_eq!(report["baseline"]["full"]["iou"], 0.);
    assert_eq!(report["selected_trial"], 2);
    assert_eq!(report["selected_loss"], 0.);
    assert_eq!(report["selected_spaces"]["missing_foreground"]["count"], 0);
    assert!(report["trials"][0]["error"].is_string());
    let bytes = result.sheet_png.unwrap();
    let reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (192, 128));
    let original = project.scene().unwrap();
    assert_eq!(project.revision(), 0);
    let edit: Edit = serde_json::from_value(report["proposed_edit"].clone()).unwrap();
    edit.commit(&mut project).unwrap();
    assert!(edit.commit(&mut project).is_err());
    let same = compare(&project, &png, &spec, false).unwrap();
    assert_eq!(same.report["baseline"]["loss"], 0.);
    assert!(same.report["proposed_edit"].is_null());
    project.undo().unwrap();
    assert_eq!(project.scene().unwrap(), original);
}

#[test]
fn guard_regions_override_improvement_and_bad_inputs_fail() {
    let (project, mut spec, png) = fixture();
    spec.regions.push(Region {
        name: "protected".into(),
        bounds_px: [20, 18, 40, 44],
        weight: 2.,
        protect: true,
    });
    let report = compare(&project, &png, &spec, false).unwrap().report;
    assert!(report["proposed_edit"].is_null());
    assert_eq!(
        report["trials"][2]["evaluation"]["blocked"],
        json!(["protected"])
    );
    spec.regions[0].bounds_px[2] = 97;
    assert!(compare(&project, &png, &spec, false).is_err());
    spec.regions.clear();
    assert!(compare(&project, &png[..png.len() / 2], &spec, false).is_err());
    spec.camera.width = 100;
    assert!(compare(&project, &png, &spec, false).is_err());
    spec.camera.width = 96;
    spec.mask = Mask::Alpha { threshold: 0 };
    assert!(compare(&project, &png, &spec, false).is_err());
}

#[test]
fn key_and_full_frame_have_explicit_segmentation_rules() {
    let (project, mut spec, _) = fixture();
    let mut pixels = [255; 96 * 64 * 4];
    pixels[0..3].fill(0);
    let bytes = png_rgba(96, 64, &pixels).unwrap();
    assert!(compare(&project, &bytes, &spec, false).is_err());
    spec.mask = Mask::Key {
        color: [255; 3],
        tolerance: 10,
    };
    let read = Target::read(&bytes, &spec).unwrap();
    assert_eq!(read.mask.iter().filter(|&&b| b).count(), 1);
    spec.mask = Mask::Frame;
    spec.camera.transparent = false;
    let report = compare(&project, &bytes, &spec, false).unwrap().report;
    assert!(report["baseline_spaces"].is_null());
    assert_eq!(report["baseline"]["full"]["shared"], 96 * 64);
    spec.objective = Objective::Silhouette;
    assert!(compare(&project, &bytes, &spec, false).is_err());
}

#[test]
fn preview_revision_and_invalid_controls_are_not_silently_ignored() {
    let (project, mut spec, png) = fixture();
    spec.preview = Some(Edit {
        revision: 1,
        label: "move".into(),
        changes: vec![Change::Set {
            key: "x".into(),
            value: 0.4,
        }],
    });
    assert!(compare(&project, &png, &spec, false).is_err());
    spec.preview.as_mut().unwrap().revision = 0;
    let report = compare(&project, &png, &spec, false).unwrap().report;
    assert_eq!(report["selected_trial"], 0);
    assert_eq!(report["trials"][0]["diff"]["changed"], json!(["tile"]));
    assert_eq!(project.revision(), 0);
}
