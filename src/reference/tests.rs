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
    assert!(report["trials"][0]["error"]["message"].is_string());
    assert!(report["trials"][0]["error"]["code"].is_string());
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

fn annotated_panel() -> (Project, Registration, Vec<u8>) {
    let (project, mut review, _) = fixture();
    review.candidates.clear();
    review.asset = Some(project.document().id.clone());
    let scene = project.scene().unwrap();
    let expected = Camera {
        yaw: 23.,
        pitch: -12.,
        span: Some(1.13),
        target: Some([-0.34, 0.06, 0.04]),
        ..review.camera.clone()
    };
    let png = render::render(&scene, &expected).unwrap().png().unwrap();
    review.sha256 = Some(sha256(&png));
    let view = render::View::new(&scene, &expected).unwrap();
    let landmarks = [
        [0., 0., 0.],
        [1., 0., 1.],
        [0., 1., 1.],
        [1., 1., 0.],
        [0.5, 0.5, 0.5],
    ]
    .into_iter()
    .enumerate()
    .map(|(i, fraction)| {
        let [x, y, z] = fraction;
        let v = view.project(glam::Vec3::new(
            (-0.6 + 0.4 * x) as f32,
            (-0.2 + 0.4 * y) as f32,
            (z * 0.1) as f32,
        ));
        Landmark {
            name: format!("corner{i}"),
            part: "tile".into(),
            fraction,
            pixel: [v.x as f64, v.y as f64],
            check_only: i == 4,
        }
    })
    .collect();
    (
        project,
        Registration {
            version: 1,
            source: "generated".into(),
            rights: "fixture".into(),
            intent: "align the tile".into(),
            review,
            search_deg: [45., 25.],
            padding_px: None,
            landmarks,
        },
        png,
    )
}

#[test]
fn camera_recovery_excludes_check_points_and_freezes_the_result() {
    let (project, mut spec, png) = annotated_panel();
    let result = diagnose(&project, &png, &spec).unwrap();
    let fit = result.alignment;
    let c = &fit.comparison.camera;
    assert!((c.yaw - 23.).abs() < 0.01 && (c.pitch + 12.).abs() < 0.01);
    assert!((c.span.unwrap() - 1.13).abs() < 0.001 && c.target.is_some());
    assert!(fit.fit_rms_px < 0.001 && fit.check_rms_px.unwrap() < 0.001);
    let decoder = png::Decoder::new(result.sheet.as_slice())
        .read_info()
        .unwrap();
    assert_eq!((decoder.info().width, decoder.info().height), (192, 64));
    let report = compare(&project, &png, &fit.comparison, false)
        .unwrap()
        .report;
    assert_eq!(report["sha256"], sha256(&png));
    assert!(report["baseline"]["loss"].as_f64().unwrap() < 0.01);
    spec.landmarks[4].pixel = [1., 2.];
    let held = register(&project, &png, &spec).unwrap();
    assert_eq!(&held.comparison.camera, c);
    assert!(held.check_rms_px.unwrap() > 30.);
    spec.padding_px = Some(24);
    let padded = register(&project, &png, &spec).unwrap();
    assert!(padded.comparison.camera.span.unwrap() > c.span.unwrap());
    assert!(padded.warnings.iter().any(|v| v.contains("border")));
    assert_eq!(project.revision(), 0);
}

#[test]
fn untrusted_or_unusable_correspondences_do_not_yield_a_camera() {
    let (project, spec, png) = annotated_panel();
    let mut bad = png.clone();
    bad.push(0);
    for failure in [
        register(&project, &bad, &spec).unwrap_err(),
        compare(&project, &bad, &spec.review, false).err().unwrap(),
    ] {
        assert!(failure.message.contains("SHA-256"));
        assert_eq!(failure.code, vre_core::ErrorCode::Integrity);
    }
    for i in 0..14 {
        let mut s = spec.clone();
        match i {
            0 => s.review.asset = Some("unknown".into()),
            1 => s.landmarks[0].part = "absent".into(),
            2 => s.landmarks[0].pixel[0] = 96.,
            3 => s.landmarks[0].fraction[2] = 1.01,
            4 => s.landmarks[0].check_only = true,
            5 => s.landmarks.iter_mut().for_each(|m| m.pixel[0] = 20.),
            6 => s.landmarks.iter_mut().for_each(|m| m.fraction = [0.5; 3]),
            7 => s.search_deg = [100., 30.],
            8 => s.landmarks[0].name = s.landmarks[1].name.clone(),
            9 => s.review.sha256 = None,
            10 => s.padding_px = Some(32),
            11 => s.landmarks[4].pixel = s.landmarks[0].pixel,
            12 => s.review.camera.zoom = 200.,
            _ => s.review.camera.height = 42,
        }
        assert!(
            register(&project, &png, &s).is_err(),
            "unexpected success {i}"
        );
    }
}

#[test]
fn checkpoint_validates_each_artifact_and_restores_history() {
    use crate::checkpoint::{self, Decision, Status};
    let (mut project, spec, png) = annotated_panel();
    project.set("x", -0.36).unwrap();
    let mut decision = Decision {
        revision: 0,
        status: Status::Accepted,
        note: "locked".into(),
        secondary: Camera {
            width: 64,
            height: 64,
            mode: Mode::Clay,
            yaw: -63.,
            ..Camera::default()
        },
    };
    let dir = std::env::temp_dir().join(format!("vre-checkpoint-{}", std::process::id()));
    assert!(
        checkpoint::save(&project, &png, &spec, &decision, &dir)
            .unwrap_err()
            .message
            .contains("stale")
    );
    decision.revision = 1;
    let mut same = decision.clone();
    same.secondary = register(&project, &png, &spec).unwrap().comparison.camera;
    assert!(checkpoint::save(&project, &png, &spec, &same, &dir).is_err());
    assert!(!dir.exists());
    let manifest = checkpoint::save(&project, &png, &spec, &decision, &dir).unwrap();
    assert!(checkpoint::save(&project, &png, &spec, &decision, &dir).is_err());
    let (mut restored, _) = checkpoint::verify(&dir).unwrap();
    assert_eq!(restored.scene().unwrap(), project.scene().unwrap());
    restored.undo().unwrap();
    assert_eq!(restored.document().parameters["x"].value, -0.4);
    for name in manifest.sha256.keys() {
        let path = dir.join(name);
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"changed").unwrap();
        assert!(checkpoint::verify(&dir).unwrap_err().message.contains(name));
        std::fs::write(&path, original).unwrap();
    }
    std::fs::remove_file(dir.join("manifest.json")).unwrap();
    assert!(checkpoint::verify(&dir).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
