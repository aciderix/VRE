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
    annotated_projection(None)
}

fn annotated_projection(fov_y_deg: Option<f32>) -> (Project, Registration, Vec<u8>) {
    let (project, mut review, _) = fixture();
    review.candidates.clear();
    review.asset = Some(project.document().id.clone());
    let scene = project.scene().unwrap();
    let expected = Camera {
        fov_y_deg,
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
            lens_trials_deg: vec![],
            spans: vec![],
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

#[test]
fn perspective_registration_recovers_pose_without_fitting_held_points() {
    let (project, mut spec, png) = annotated_projection(Some(45.));
    spec.lens_trials_deg = vec![20., 45., 70.];
    let fit = register(&project, &png, &spec).unwrap();
    assert_eq!(fit.lens_trials.len(), 4);
    assert!(fit.lens_trials[2].selected);
    assert_eq!(fit.lens_trials.iter().filter(|t| t.selected).count(), 1);
    let c = &fit.comparison.camera;
    assert_eq!(c.fov_y_deg, Some(45.));
    assert!((c.yaw - 23.).abs() < 0.01 && (c.pitch + 12.).abs() < 0.01);
    assert!(fit.fit_rms_px < 0.001 && fit.check_rms_px.unwrap() < 0.001);
    assert!(fit.lens_trials[0].fit_rms_px > 0.1);
    assert!(
        compare(&project, &png, &fit.comparison, false)
            .unwrap()
            .report["baseline"]["loss"]
            .as_f64()
            .unwrap()
            < 0.01
    );
    spec.landmarks[4].pixel = [1., 2.];
    let held = register(&project, &png, &spec).unwrap();
    assert_eq!(&held.comparison.camera, c);
    assert!(held.check_rms_px.unwrap() > 30.);
    spec.lens_trials_deg.clear();
    spec.review.camera.fov_y_deg = Some(45.);
    let fixed = register(&project, &png, &spec).unwrap();
    assert_eq!(fixed.lens_trials.len(), 1);
    assert_eq!(&fixed.comparison.camera, c);
    assert_eq!(project.revision(), 0);
}

#[test]
fn lens_search_rejects_ambiguous_or_unbounded_settings() {
    let (project, mut spec, png) = annotated_panel();
    for invalid in [
        vec![2.],
        vec![111.],
        vec![30., 30.],
        vec![f32::NAN],
        (10..19).map(|d| d as f32).collect(),
    ] {
        spec.lens_trials_deg = invalid;
        assert!(
            register(&project, &png, &spec)
                .unwrap_err()
                .message
                .contains("lens trials")
        );
    }
    spec.review.camera.fov_y_deg = Some(30.);
    spec.lens_trials_deg = vec![10.];
    assert!(
        register(&project, &png, &spec)
            .unwrap_err()
            .message
            .contains("orthographic seed")
    );
}

#[test]
fn span_diagnostics_do_not_steer_registration() {
    let (project, mut spec, png) = annotated_projection(Some(45.));
    spec.lens_trials_deg = vec![45., 70.];
    let initial = register(&project, &png, &spec).unwrap();
    let pair = ["corner0".to_string(), "corner4".to_string()];
    spec.spans = vec![pair.clone()];
    let fit = register(&project, &png, &spec).unwrap();
    assert_eq!(fit.comparison.camera, initial.comparison.camera);
    let replay = compare(&project, &png, &fit.comparison, false)
        .unwrap()
        .report;
    let measured = &replay["baseline"]["tracking"];
    assert_eq!(measured["check_rms_px"], json!(fit.check_rms_px));
    assert_eq!(
        measured["spans"][0]["delta_px"],
        json!(fit.spans[0].delta_px)
    );
    assert_eq!(measured["landmarks"], json!(fit.landmarks));
    let span = &fit.spans[0];
    assert!(!span.check_only);
    assert!(span.delta_px.abs() < 0.001);
    for trial in &fit.lens_trials {
        let d = trial.spans_px[0] - span.observed_px;
        assert!((span.delta_range_px[0]..=span.delta_range_px[1]).contains(&d));
    }
    assert!(span.delta_range_px[1] - span.delta_range_px[0] > 0.01);
    spec.lens_trials_deg.clear();
    let reversed = [pair[1].clone(), pair[0].clone()];
    for invalid in [
        vec![["missing".into(), "corner4".into()]],
        vec![["corner0".into(), "corner0".into()]],
        vec![pair.clone(), reversed],
        vec![pair; 65],
    ] {
        spec.spans = invalid;
        assert!(
            register(&project, &png, &spec)
                .unwrap_err()
                .message
                .contains("span")
        );
    }
}

#[test]
fn tracked_spans_block_an_improving_edit_that_shrinks_a_tile() {
    let (project, mut review, png) = fixture();
    review.candidates.clear();
    review.asset = Some(project.document().id.clone());
    review.sha256 = Some(sha256(&png));
    let end = |name: &str, x: f64| Landmark {
        name: name.into(),
        part: "tile".into(),
        fraction: [x, 0.5, 0.5],
        pixel: [48. + (0.2 + 0.4 * x) * 64. / 1.5, 32.],
        check_only: true,
    };
    review.tracking = Some(Tracking {
        landmarks: vec![end("west", 0.), end("east", 1.)],
        spans: vec![["west".into(), "east".into()]],
        max_span_increase_px: Some(1.),
    });
    let mut tile = project.document().parts[0].clone();
    tile.scale[0] = json!(0.7);
    review.preview = Some(Edit {
        revision: 0,
        label: "Move and shrink".into(),
        changes: vec![
            Change::Set {
                key: "x".into(),
                value: 0.4,
            },
            Change::Put {
                part: Box::new(tile),
            },
        ],
    });
    let report = compare(&project, &png, &review, false).unwrap().report;
    let trial = &report["trials"][0]["evaluation"];
    assert!(trial["loss"].as_f64().unwrap() < report["baseline"]["loss"].as_f64().unwrap());
    assert!(trial["tracking"]["spans"][0]["delta_px"].as_f64().unwrap() < -5.);
    assert_eq!(trial["blocked"], json!(["span(west,east)"]));
    assert!(report["proposed_edit"].is_null());
    review.tracking.as_mut().unwrap().max_span_increase_px = None;
    let allowed = compare(&project, &png, &review, false).unwrap().report;
    assert_eq!(allowed["selected_trial"], 0);
    assert_eq!(project.revision(), 0);
    review.tracking.as_mut().unwrap().max_span_increase_px = Some(-1.);
    assert!(compare(&project, &png, &review, false).is_err());
    review.tracking.as_mut().unwrap().max_span_increase_px = None;
    review.camera.span = None;
    assert!(compare(&project, &png, &review, false).is_err());
}

#[test]
fn annotated_opaque_frame_recovers_real_silhouette_and_ranked_edits() {
    let (project, mut review, _) = fixture();
    review.camera.transparent = false;
    let mut desired = project.clone();
    desired.set("x", 0.4).unwrap();
    let png = render::render(&desired.scene().unwrap(), &review.camera)
        .unwrap()
        .png()
        .unwrap();
    review.mask = Mask::Contours {
        contours: vec![vec![[56., 23.], [74., 23.], [74., 41.], [56., 41.]]],
    };
    review.objective = Objective::Silhouette;
    let report = compare(&project, &png, &review, false).unwrap().report;
    assert_eq!(report["baseline"]["full"]["iou"], 0.);
    assert_eq!(report["mask"]["points"], 4);
    assert_eq!(report["selected_trial"], 2);
    assert!(report["selected_loss"].as_f64().unwrap() < 0.15);
    assert!(
        report["baseline_spaces"]["missing_foreground"]["count"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(project.revision(), 0);
}

#[test]
fn a_better_outer_silhouette_cannot_override_a_guarded_opening() {
    // Stretching the rim improves the overall silhouette but widens its hole.
    let project = Project::new(serde_json::from_value(json!({
        "version":1,"id":"artifact","name":"Rim","brief":"Leave the centre open",
        "parameters":{"width":1.0},
        "parts":[{"id":"rim","name":"Rim","scale":["$width",1,1],
            "shape":{"kind":"lathe","profile":[[0.09,0],[0.39,0],[0.39,0.07],[0.09,0.07]],"segments":64}}]
    })).unwrap()).unwrap();
    let mut spec:Review = serde_json::from_value(json!({
        "reference_id":"rim target","camera":{"width":128,"height":128,"target":[0,0,0],"span":1.4},
        "mask":{"kind":"contours","contours":[[[12,29],[116,29],[116,99],[12,99]],[[56,57],[72,57],[72,71],[56,71]]]},
        "objective":"silhouette","candidates":[{"width":1.39}]
    })).unwrap();
    let png = png_rgba(128, 128, &vec![255; 128 * 128 * 4]).unwrap();
    let run = |s: &Review| compare(&project, &png, s, false).unwrap().report;
    assert_eq!(run(&spec)["selected_trial"], 0);
    spec.max_opening_error_increase_px = Some(0);
    let guarded = run(&spec);
    assert!(guarded["proposed_edit"].is_null());
    let trial = &guarded["trials"][0]["evaluation"];
    assert_eq!(trial["blocked"].as_array().unwrap().len(), 3);
    assert!(
        trial["opening_sections"][1]["width_delta_px"]
            .as_i64()
            .unwrap()
            > 0
    );
    spec.max_opening_error_increase_px = Some(10);
    assert_eq!(run(&spec)["selected_trial"], 0);
    spec.min_area_px = 300;
    assert!(compare(&project, &png, &spec, false).is_err());
    spec.mask = Mask::Frame;
    spec.objective = Objective::Balanced;
    assert!(compare(&project, &png, &spec, false).is_err());
    assert_eq!(project.revision(), 0);
}
