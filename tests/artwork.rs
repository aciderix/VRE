//! Exercise the full editable assets at delivery resolution. Kept out of the
//! default debug test loop because the scenes exceed a million triangles.
use std::path::Path;
use vre::{
    delivery,
    render::{Camera, Mode, render},
};
use vre_core::{Project, read_json};

const MODELS: [&str; 7] = [
    "relic",
    "gate",
    "gate-v2",
    "guardian",
    "automaton",
    "sanctuary",
    "plume",
];

/// Every control an agent can turn is declared: unit, inclusive range and
/// purpose. Cheap enough for the default test run.
#[test]
fn every_example_control_declares_its_unit_range_and_purpose() {
    for name in MODELS.into_iter().chain(["cube/rear", "cube/assembly"]) {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let doc = project.document();
        assert!(!doc.parameters.is_empty(), "{name}");
        for (key, p) in &doc.parameters {
            let (Some(min), Some(max)) = (p.min, p.max) else {
                panic!("{name}.{key} has no range")
            };
            assert!(min < max && (min..=max).contains(&p.value), "{name}.{key}");
            assert!(p.unit.is_some(), "{name}.{key} has no unit");
            let text = p.description.as_deref().unwrap_or_default();
            assert!(text.len() > 20, "{name}.{key} needs a description");
        }
    }
}

/// Both ends of every declared range build the assembly and visibly change
/// at least one part, so no control is dead or broken within its range.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn every_example_control_builds_and_acts_at_both_ends_of_its_range() {
    for name in MODELS.into_iter().chain(["cube/rear", "cube/assembly"]) {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let base = project.scene().unwrap();
        for (key, p) in &project.document().parameters {
            for bound in [p.min.unwrap(), p.max.unwrap()] {
                if bound == p.value {
                    continue;
                }
                let mut edited = project.clone();
                edited
                    .set(key, bound)
                    .unwrap_or_else(|e| panic!("{name}.{key} = {bound}: {e}"));
                let scene = edited.scene().unwrap();
                // Changed, added and removed parts.
                let changed: std::collections::BTreeSet<String> = scene
                    .parts
                    .iter()
                    .filter(|part| !base.parts.contains(part))
                    .chain(
                        base.parts
                            .iter()
                            .filter(|part| !scene.parts.iter().any(|p| p.id == part.id)),
                    )
                    .map(|part| part.id.clone())
                    .collect();
                assert!(
                    !changed.is_empty(),
                    "{name}.{key} = {bound} changes nothing"
                );
                // The static dependency graph never misses a changed part.
                // A part that did not exist comes from a declaration whose
                // number of instances the control sets.
                let predicted = project.document().affected_by(key).unwrap();
                let counted = project.document().counted_by(key).unwrap();
                let missed: Vec<_> = changed
                    .difference(&predicted)
                    .filter(|id| {
                        base.parts.iter().any(|p| &p.id == *id)
                            || !edited
                                .document()
                                .template_of(id)
                                .is_some_and(|t| counted.contains(&t))
                    })
                    .collect();
                assert!(missed.is_empty(), "{name}.{key}: unpredicted {missed:?}");
            }
        }
    }
}

/// The editability report runs on every example, probes every control and
/// finds none inert. It reports the budget checks each study still fails.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn editability_is_measured_and_every_control_acts() {
    let query = vre::editability::Query {
        probe: true,
        budget: Default::default(),
    };
    for name in MODELS {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let report =
            vre::editability::report(project.document(), &project.scene().unwrap(), &query)
                .unwrap();
        assert!(
            report["controls"]["unused"].as_array().unwrap().is_empty(),
            "{name}"
        );
        assert!(
            report["controls"]["inert"].as_array().unwrap().is_empty(),
            "{name}"
        );
        assert_eq!(report["budget"]["declared_share"]["value"], 1.0, "{name}");
        for check in ["raw_share", "driven_share", "duplicate_share"] {
            let value = report["budget"][check]["value"].as_f64().unwrap();
            assert!((0.0..=1.0).contains(&value), "{name} {check}");
        }
        if name == "gate-v2" {
            assert_eq!(report["failed"], serde_json::json!([]));
            assert!(report["controls"]["count"].as_u64().unwrap() >= 15);
            assert!(report["repetition"]["path_arrays"].as_u64().unwrap() >= 4);
        }
        let mesh = report["parts"]["mesh"].as_u64().unwrap();
        assert!(report["driven"]["parts"].as_u64().unwrap() <= mesh);
    }
}

/// Default agent responses stay small on the largest example, where the
/// complete reports exceed 600 KiB.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn default_agent_responses_stay_small_on_the_largest_scene() {
    let dir = std::env::temp_dir().join(format!("vre-bounded-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shrine.vre");
    let project = Project::load(Path::new("examples/sanctuary.json")).unwrap();
    vre_core::ProjectFile::create(&path, &project).unwrap();
    let host = vre::tools::Host {
        project: &path,
        export: None,
        actor: "test",
        control: vre_core::Control::new(),
        tasks: None,
        views: None,
    };
    for (name, args) in [
        ("summary", serde_json::json!({})),
        ("delivery", serde_json::json!({})),
        ("inspect", serde_json::json!({})),
        ("inspect", serde_json::json!({"detail":"parts"})),
        ("critique", serde_json::json!({})),
        ("assembly", serde_json::json!({})),
        ("assembly", serde_json::json!({"detail":"parts"})),
        ("source", serde_json::json!({})),
        ("history", serde_json::json!({})),
        (
            "render",
            serde_json::json!({"camera":{"width":256,"height":256}}),
        ),
    ] {
        let output = vre::tools::call(&host, name, args.clone()).unwrap();
        if name == "assembly" && args.get("detail").is_none() {
            let joints = &output.data["relations"];
            assert_eq!(joints["declared"], 50);
            assert_eq!(joints["met"], 40);
            assert_eq!(joints["failed"], 10);
            assert_eq!(output.data["floating"]["unexplained_parts"], 22);
            assert!(
                joints["by_role"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row["role"] == "water drop" && row["failed"] == 6)
            );
        }
        let size = output.data.to_string().len();
        assert!(size < 16 * 1024, "{name} {args}: {size} bytes");
    }
    let full = vre::tools::call(&host, "inspect", serde_json::json!({"detail":"full"})).unwrap();
    assert!(full.data.to_string().len() > 100 * 1024);

    // The review loop stays bounded when a pass changes 159 parts.
    let camera = serde_json::json!({"width":256,"height":256,"pitch":30});
    let frame = vre::tools::call(
        &host,
        "render",
        serde_json::json!({"camera":camera,"detail":"full"}),
    )
    .unwrap();
    let water = frame.data["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "water")
        .unwrap()["bounds_px"]
        .clone();
    let [left, top, right, bottom] = serde_json::from_value::<[u32; 4]>(water).unwrap();
    let grade = |g: u8| serde_json::json!({"grade":g,"observation":"Evidence in both views."});
    let review = serde_json::json!({"accept":true,"assessment":{
    "revision":0,"reference_id":"shrine-brief","standard":"delivery",
    "cameras":[camera,{"width":256,"height":256,"yaw":40,"pitch":35}],
    "features":[
        {"name":"Shrine","parts":[],"ratings":{"composition":grade(2)}},
        {"name":"Pool","parts":["water"],"ratings":{"volume":{"grade":1,
            "observation":"The pool reads as a thin film around the rock.",
            "region":{"view":0,"bounds_px":[left,top,right + 1,bottom + 1]},
            "reference":"The brief floods the court.","edit":"Raise the tide."}}},
        {"name":"Bell","parts":["bell"],"ratings":{"identity":grade(3)}}
    ]}});
    let stored = vre::tools::call(&host, "review", review).unwrap();
    assert_eq!(stored.data["review"], 1, "{}", stored.data);
    let pass = vre::tools::call(
        &host,
        "repair",
        serde_json::json!({"edit":{"revision":0,"label":"Raise the tide",
            "changes":[{"op":"set","key":"tide","value":0.2}]},
            "feature":"Pool","criterion":"volume",
            "hypothesis":"A higher tide floods the court and thickens the pool."}),
    )
    .unwrap();
    assert!(
        pass.data["changed_total"].as_u64().unwrap() > 32,
        "{}",
        pass.data
    );
    assert_eq!(pass.data["changed"].as_array().unwrap().len(), 32);
    for (name, output) in [
        ("review", stored.data),
        ("repair", pass.data),
        (
            "reviews",
            vre::tools::call(&host, "reviews", serde_json::json!({}))
                .unwrap()
                .data,
        ),
    ] {
        let size = output.to_string().len();
        assert!(size < 16 * 1024, "{name}: {size} bytes");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn full_resolution_artwork_preserves_topology_identity_and_framing() {
    for name in MODELS {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let scene = project.scene().unwrap();
        let report = delivery::inspect(&scene);
        assert_eq!(report["valid"], true, "{name}");
        for part in report["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p.get("topology").is_some())
        {
            let t = &part["topology"];
            assert_eq!(t["non_manifold_edges"], 0, "{name} {}", part["id"]);
            assert_eq!(t["winding_conflicts"], 0, "{name} {}", part["id"]);
            if t["boundary_edges"] != 0 {
                assert_eq!(
                    part["material"]["double_sided"], true,
                    "{name} {}",
                    part["id"]
                );
            }
        }
        let camera: Camera = read_json(Path::new(&format!("examples/{name}.camera.json"))).unwrap();
        assert_eq!(camera.mode, Mode::Beauty);
        let frame = render(&scene, &camera).unwrap();
        let w = frame.width as usize;
        let h = frame.height as usize;
        assert!(
            frame.silhouette().filter(|v| *v).count() > w * h / 10,
            "{name}"
        );
        for (i, visible) in frame.silhouette().enumerate() {
            if visible {
                assert!(
                    i % w > 0 && i % w < w - 1 && i / w > 0 && i / w < h - 1,
                    "{name} touches frame edge"
                );
            }
        }
        drop(frame);
        let bytes = delivery::glb(&scene).unwrap();
        let restored = delivery::import_glb(&bytes).unwrap().compile().unwrap();
        assert!(scene.parts == restored.parts, "{name} lost component data");
        assert!(
            bytes == delivery::glb(&restored).unwrap(),
            "{name} changed on re-export"
        );
    }
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn refinement_checks_contact_even_when_a_trial_reproduces_the_reference() {
    let mut project = Project::load(Path::new("examples/plume.json")).unwrap();
    let before = project.scene().unwrap();
    project.set("jewel", 0.006).unwrap();
    let review: vre::reference::Review =
        read_json(Path::new("examples/plume.compare.json")).unwrap();
    let target = std::fs::read("docs/artwork/plume-target.png").unwrap();
    let result = vre::reference::compare(&project, &target, &review, true)
        .unwrap()
        .report;
    let trials = &result["trials"];
    assert_eq!(trials[0]["evaluation"]["blocked"][0], "contact(opal,bezel)");
    assert_eq!(trials[3]["evaluation"]["blocked"][0], "heel");
    assert_eq!(result["selected_trial"], 2);
    assert_eq!(result["baseline"]["first_check"]["kind"], "contact");
    let edit: vre::Edit = serde_json::from_value(result["proposed_edit"].clone()).unwrap();
    assert_eq!(project.revision(), 1);
    edit.commit(&mut project).unwrap();
    assert!(project.scene().unwrap() == before);
    project.undo().unwrap();
    assert_eq!(project.document().parameters["jewel"].value, 0.006);
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn original_references_match_and_report_holdout_failures() {
    for name in ["relic", "automaton", "gate", "guardian", "sanctuary"] {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let spec = read_json(Path::new(&format!("references/{name}.json"))).unwrap();
        let png = std::fs::read(format!("references/{name}.png")).unwrap();
        let result = vre::reference::register(&project, &png, &spec).unwrap();
        assert!(result.fit_rms_px < result.seed_rms_px, "{name}");
        assert!(
            result.landmarks.iter().all(|l| l.visible_part_pixels > 0),
            "{name}"
        );
        let regression = result.check_rms_px.unwrap() > result.seed_check_rms_px.unwrap();
        assert_eq!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("check error increased")),
            regression
        );
        assert!(result.landmarks.iter().filter(|l| l.check_only).count() >= 2);
        let frame = render(
            &project.scene().unwrap(),
            &Camera {
                mode: Mode::Ids,
                ..result.comparison.camera
            },
        )
        .unwrap();
        let (w, h) = (frame.width as usize, frame.height as usize);
        assert!(
            frame
                .silhouette()
                .enumerate()
                .all(|(i, on)| !on
                    || ((8..w - 8).contains(&(i % w)) && (8..h - 8).contains(&(i / w)))),
            "{name} clipped"
        );
    }
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn lens_trials_compare_the_same_border_and_report_persistent_span_errors() {
    for name in ["relic", "automaton", "gate", "guardian", "sanctuary"] {
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let mut spec: vre::reference::Registration =
            read_json(Path::new(&format!("references/{name}.json"))).unwrap();
        let png = std::fs::read(format!("references/{name}.png")).unwrap();
        spec.lens_trials_deg = vec![12., 20., 28., 36., 45., 55., 65.];
        let result = vre::reference::register(&project, &png, &spec).unwrap();
        assert_eq!(result.lens_trials.len(), 8);
        let baseline = &result.lens_trials[0];
        assert_eq!(baseline.camera.fov_y_deg, None);
        assert!(result.fit_rms_px <= baseline.fit_rms_px);
        assert!(result.spans.iter().any(|s| s.check_only));
        let delta = result.check_delta_vs_orthographic_px.unwrap();
        assert_eq!(
            result.warnings.iter().any(|w| w.contains("worsened check")),
            delta > 0.
        );
        match name {
            "relic" => assert!(delta > 2.),
            "sanctuary" => {
                assert!(delta < -15. && result.check_rms_px.unwrap() < 60.);
                let lanterns = result
                    .spans
                    .iter()
                    .find(|s| s.landmarks == ["western_cage", "eastern_cage"])
                    .unwrap();
                assert!(lanterns.check_only && lanterns.delta_range_px[1] < -90.);
            }
            "gate" => assert!(baseline.selected),
            "automaton" | "guardian" => assert!(result.spans[0].delta_range_px[0] > 30.),
            _ => unreachable!(),
        }
        let scene = project.scene().unwrap();
        for trial in result.lens_trials {
            assert_eq!(trial.spans_px.len(), spec.spans.len());
            let frame = render(
                &scene,
                &Camera {
                    mode: Mode::Ids,
                    ..trial.camera
                },
            )
            .unwrap();
            let (w, h) = (frame.width as usize, frame.height as usize);
            let pad = spec.padding_px.unwrap() as usize;
            assert!(frame.silhouette().any(|on| on));
            assert!(
                frame.silhouette().enumerate().all(|(i, on)| !on
                    || ((pad..w - pad).contains(&(i % w)) && (pad..h - pad).contains(&(i / w)))),
                "{name} clipped"
            );
        }
    }
}

/// Both studies use identical original pixels, tracing, perspective, crops and
/// lights. These are regressions on measured geometry, never artistic grades.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn gate_revision_preserves_support_and_reduces_mismatch_at_fixed_framing() {
    let before = Project::load(Path::new("examples/gate.json")).unwrap();
    let after = Project::load(Path::new("examples/gate-v2.json")).unwrap();
    let settings: vre::reference::Review =
        read_json(Path::new("examples/gate-v2.compare.json")).unwrap();
    let camera: Camera = read_json(Path::new("examples/gate-v2.camera.json")).unwrap();
    assert_eq!(settings.camera, camera);
    let png = std::fs::read("references/gate.png").unwrap();
    let measure = |p| {
        vre::reference::compare(p, &png, &settings, false)
            .unwrap()
            .report
    };
    let a = measure(&before);
    let b = measure(&after);
    for path in [
        "/baseline/loss",
        "/baseline/full/contour_error_px",
        "/baseline_spaces/expected_holes/regions/0/other_foreground_px",
    ] {
        let read = |r: &serde_json::Value| r.pointer(path).unwrap().as_f64().unwrap();
        assert!(read(&b) < read(&a), "{path}");
    }
    assert!(b["baseline"]["full"]["iou"].as_f64().unwrap() > 0.87);
    let sections = &b["baseline_spaces"]["expected_holes"]["regions"][0]["sections"];
    assert_eq!(sections[1]["expected_x_px"], serde_json::json!([470, 832]));
    assert!(sections[1]["width_delta_px"].as_i64().unwrap().abs() < 25);
    let scene = after.scene().unwrap();
    let query = serde_json::from_value(serde_json::json!({"detail":"full"})).unwrap();
    let assembly = vre::assembly::analyze(&scene, &query).unwrap();
    let joints = &assembly["relations"];
    assert_eq!(joints["declared"], 24);
    assert_eq!(joints["met"], joints["declared"], "{}", joints["findings"]);
    assert!(
        joints["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["part"] == "east_hem" && c["relation"]["target"] == "east_sash")
    );
    let leaves: Vec<_> = assembly["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|part| part["id"].as_str().unwrap().contains("_bed_leaf_"))
        .collect();
    assert!(leaves.len() >= 56);
    for leaf in leaves {
        assert_eq!(leaf["anchored"], true, "{leaf}");
    }
    let review: vre::assessment::Record =
        read_json(Path::new("examples/gate-v2.review.json")).unwrap();
    let side: Camera = read_json(Path::new("examples/gate-v2.side.json")).unwrap();
    assert_eq!(review.assessment.cameras, [camera, side.clone()]);
    assert_eq!(review.assessment.reference_id, settings.reference_id);
    let frame = render(&scene, &side).unwrap();
    let w = side.width as usize;
    let h = side.height as usize;
    for (i, pixel) in frame.silhouette().enumerate() {
        assert!(
            !pixel || (i % w > 0 && i % w < w - 1 && i / w > 0 && i / w < h - 1),
            "side view clips the gate"
        );
    }
    let report = vre::assessment::record(&mut after.clone(), &review).unwrap();
    assert_eq!(report["status"], "needs_work");
    assert_eq!(report["unreviewed"], 0);
    assert!(report["shortfalls_by_role"]["guardian"].as_u64().unwrap() > 0);
    for (a, b, relation) in [
        ("west_foot", "tread3_block_3", "near"),
        ("west_high_foot", "tread3_block_2", "near"),
        ("west_wing_foot", "tread3_block_1", "near"),
        ("east_foot", "tread3_block_9", "near"),
        ("east_high_foot", "tread3_block_10", "near"),
        ("east_wing_foot", "tread3_block_11", "near"),
        ("ecliptic", "sky", "clear"),
        ("ecliptic", "bezel", "clear"),
        ("west_high_roof", "outer_band", "clear"),
        ("east_high_roof", "outer_band", "clear"),
        ("west_lynx", "west_point", "clear"),
        ("east_lynx", "east_point", "clear"),
    ] {
        let check = vre::clearance::measure(
            &scene,
            &vre::clearance::Clearance {
                a: a.into(),
                b: b.into(),
                tolerance_m: 0.0001,
            },
        )
        .unwrap();
        assert_eq!(check["relation"], relation, "{a}, {b}");
        assert!(check["crossing"].is_null(), "{a}, {b}");
    }
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn gate_delivery_catches_both_profile_and_geometry_regressions() {
    let mut project = Project::load(Path::new("examples/gate-v2.json")).unwrap();
    let request: delivery::Request =
        read_json(Path::new("examples/gate-v2.delivery.json")).unwrap();
    let preview = delivery::prepare(&project, &request).unwrap();
    assert_eq!(preview.report["status"], "ready");
    assert!(preview.proof.as_ref().unwrap().starts_with(b"\x89PNG"));
    assert!(preview.report["proof"]["changed_pixels"].as_u64().unwrap() > 0);
    request.preview.unwrap().commit(&mut project).unwrap();
    let indexed = delivery::Request {
        profile: delivery::Profile::Indexed,
        ..Default::default()
    };
    let (report, bytes) = delivery::prepare(&project, &indexed)
        .unwrap()
        .into_export()
        .unwrap();
    assert_eq!(preview.report["sha256"], report["sha256"]);
    assert_eq!(report["bytes"], bytes.len());
    let atlas = delivery::prepare(&project, &Default::default()).unwrap();
    assert_eq!(atlas.report["blocked"], serde_json::json!(["download"]));
    assert_eq!(atlas.report["triangles"], report["triangles"]);
    assert!(atlas.into_export().is_err());
    project.set("opening", 3.50).unwrap();
    let narrow = delivery::prepare(&project, &indexed).unwrap();
    assert_eq!(narrow.report["blocked"], serde_json::json!(["passage"]));
    assert!(
        narrow.report["checks"]["passage"]["actual"]
            .as_f64()
            .unwrap()
            < 3.4
    );
}

/// The longest native operation, a comparison with four trials on the gate,
/// runs as a background task. It reports each render, stops between renders
/// when cancelled and writes nothing, runs again to completion, and reports
/// once the project has moved on, so its revision no longer accepts edits.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn a_long_comparison_runs_as_a_task_cancels_and_reports_stale_results() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!("vre-task-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("gate.vre");
    let _ = std::fs::remove_file(&path);
    let project = Project::load(Path::new("examples/gate-v2.json")).unwrap();
    vre_core::ProjectFile::create(&path, &project).unwrap();
    let before = std::fs::read(&path).unwrap();
    let tasks = vre::tasks::Tasks::new();
    let host = vre::tools::Host {
        project: &path,
        export: None,
        actor: "test",
        control: vre_core::Control::new(),
        tasks: Some(&tasks),
        views: None,
    };
    let call = |name: &str, args: serde_json::Value| vre::tools::call(&host, name, args);
    let png = STANDARD.encode(std::fs::read("references/gate.png").unwrap());
    let mut settings: serde_json::Value =
        read_json(Path::new("examples/gate-v2.compare.json")).unwrap();
    settings["candidates"] =
        json!([{"opening":3.58},{"opening":3.64},{"opening":3.68},{"opening":3.50}]);
    let start = |settings: &serde_json::Value| {
        let args = json!({"settings": settings, "png_base64": png});
        let started = call("start", json!({"tool": "compare", "arguments": args})).unwrap();
        started.data["task_id"].as_str().unwrap().to_owned()
    };
    let id = start(&settings);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    let progress = loop {
        let status = call("task", json!({"task_id": id})).unwrap().data;
        if status["progress"]["done"].as_u64().unwrap_or(0) >= 1 {
            break status["progress"].clone();
        }
        assert_eq!(status["status"], "working", "{status}");
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(progress["total"], 5, "{progress}");
    assert_eq!(progress["stage"], "trial 1 of 4");
    call("cancel", json!({"task_id": id})).unwrap();
    let stopped = call("task", json!({"task_id": id, "wait_ms": 30000}))
        .unwrap()
        .data;
    assert_eq!(stopped["status"], "cancelled", "{stopped}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    settings["candidates"] = json!([{"opening":3.58}]);
    let id = start(&settings);
    let done = call("task", json!({"task_id": id, "wait_ms": 30000}))
        .unwrap()
        .data;
    assert_eq!(done["status"], "completed", "{done}");
    assert_eq!(done["revision"], 0);
    assert_eq!(done["stale"], false);
    assert_eq!(done["result"]["trials"].as_array().unwrap().len(), 1);

    let nudge = |revision: u64| {
        json!({"revision": revision, "label": "Shorter suspension",
            "changes": [{"op": "set", "key": "pendulum", "value": 0.6}]})
    };
    call("apply", nudge(0)).unwrap();
    let later = call("task", json!({"task_id": id})).unwrap().data;
    assert_eq!(later["stale"], true, "{later}");
    assert_eq!(later["current_revision"], 1);
    // An edit planned on the task's result is refused.
    let refused = call("apply", nudge(0)).unwrap_err();
    assert_eq!(refused.code, vre_core::ErrorCode::StaleRevision);
}

/// Masks are checked on renders whose exact coverage is known before they
/// measure a supplied sheet: a dark gradient backdrop with a ground shadow,
/// and the gate, whose passage must open as a hole.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn view_masks_match_the_exact_coverage_of_calibrated_renders() {
    use vre::vision::{Settings, segment};
    // Model, yaw, pitch, least IoU, a ground shadow in frame, a passage.
    let cases = [
        ("portal", 0.0, 0.0, 0.97, true, false),
        ("gate-v2", -18.0, 3.0, 0.95, true, true),
        ("relic", 30.0, 10.0, 0.95, false, false),
    ];
    for (name, yaw, pitch, floor, shadow, passage) in cases {
        let scene = Project::load(Path::new(&format!("examples/{name}.json")))
            .unwrap()
            .scene()
            .unwrap();
        let camera = Camera {
            width: 512,
            height: 512,
            yaw,
            pitch,
            mode: Mode::Beauty,
            ground_shadow: true,
            ..Camera::default()
        };
        let frame = render(&scene, &camera).unwrap();
        let raster = vre::views::Raster {
            width: frame.width,
            height: frame.height,
            rgba: frame.rgba.as_chunks::<4>().0.to_vec(),
        };
        let seg = segment(&raster, [0, 0, 512, 512], &Settings::default()).unwrap();
        let truth: Vec<bool> = frame.silhouette().collect();
        let both = seg
            .inside
            .iter()
            .zip(&truth)
            .filter(|(a, b)| **a && **b)
            .count();
        let either = seg
            .inside
            .iter()
            .zip(&truth)
            .filter(|(a, b)| **a || **b)
            .count();
        let iou = both as f64 / either as f64;
        assert!(iou >= floor, "{name}: IoU {iou:.4}");
        if shadow {
            assert!(
                seg.shaded_backdrop_px > 0,
                "{name}: the ground shadow stays backdrop"
            );
        }
        println!("{name}: IoU {iou:.4}, shaded {}", seg.shaded_backdrop_px);
        if passage {
            assert!(seg.hole.iter().any(|&h| h), "{name}: the passage is a hole");
        }
    }
}

/// With automatic settings, each of the cube's sheet views gives one part
/// without holes, and the face views are mirror-symmetric.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn the_cube_views_give_one_symmetric_part_each() {
    let path = Path::new("references/cube/views.json");
    let workspace = vre::views::load(path).unwrap();
    for view in workspace.views.iter().filter(|v| v.source == "sheet") {
        let request =
            serde_json::from_value(serde_json::json!({"view": view.id, "max_px": 64})).unwrap();
        let (report, _) = vre::views::mask(path, &request).unwrap();
        assert_eq!(report["mask"]["parts"], 1, "{}", view.id);
        assert_eq!(report["mask"]["holes"], 0, "{}", view.id);
        let symmetry = report["symmetry"]["vertical"]["iou"].as_f64().unwrap();
        let floor = if view.id.ends_with("oblique") {
            0.85
        } else {
            0.97
        };
        assert!(symmetry >= floor, "{}: {symmetry}", view.id);
        // The stored outline is the one measured now.
        let measured: vre_core::views::Silhouette =
            serde_json::from_value(report["silhouette"].clone()).unwrap();
        assert_eq!(view.silhouette.as_ref(), Some(&measured), "{}", view.id);
    }
}

/// Cameras are fitted on renders whose box and scale are known: masks from
/// the rendered pixels, then a parallel fit across eight orientations.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn fitted_cameras_recover_a_rendered_box_and_report_a_mislabelled_view() {
    use vre::cameras::{Observation, solve};
    use vre::vision::{Settings, segment};
    let doc: vre_core::Document = serde_json::from_value(serde_json::json!({
        "version": 1, "id": "crate", "name": "Crate", "brief": "",
        "parts": [{"id": "body", "name": "Body", "position": [0, 0, -0.2],
            "shape": {"kind": "extrude", "depth": 0.4,
                "profile": [[-0.6, -0.3], [0.6, -0.3], [0.6, 0.3], [-0.6, 0.3]]}}]
    }))
    .unwrap();
    let scene = Project::new(doc).unwrap().scene().unwrap();
    let orientations = [
        (0.0, 0.0),
        (180.0, 0.0),
        (90.0, 0.0),
        (-90.0, 0.0),
        (0.0, 90.0),
        (0.0, -90.0),
        (35.0, 25.0),
        (-120.0, -20.0),
    ];
    let mut observations = Vec::new();
    for (i, &(yaw, pitch)) in orientations.iter().enumerate() {
        let camera = Camera {
            width: 512,
            height: 512,
            yaw,
            pitch,
            target: Some([0., 0., 0.]),
            span: Some(2.0),
            mode: Mode::Beauty,
            ..Camera::default()
        };
        let frame = render(&scene, &camera).unwrap();
        let raster = vre::views::Raster {
            width: frame.width,
            height: frame.height,
            rgba: frame.rgba.as_chunks::<4>().0.to_vec(),
        };
        let seg = segment(&raster, [0, 0, 512, 512], &Settings::default()).unwrap();
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for (k, _) in seg.inside.iter().enumerate().filter(|(_, inside)| **inside) {
            let (x, y) = ((k % 512) as f64, (k / 512) as f64);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1.), b[3].max(y + 1.)];
        }
        observations.push(Observation {
            id: format!("view{i}"),
            group: "renders".into(),
            yaw_deg: yaw as f64,
            pitch_deg: pitch as f64,
            bounds_px: b,
        });
    }
    let solution = solve(&observations, 0.03).unwrap();
    let sides = solution.sides.map(Option::unwrap);
    for (got, want) in sides.iter().zip([1.0, 0.5, 1.0 / 3.0]) {
        assert!((got - want).abs() < 0.02, "{sides:?}");
    }
    // 256 pixels per metre; the largest side, 1.2 m, is the unit.
    let scale = solution.scales[0].1;
    assert!((scale / (256.0 * 1.2) - 1.0).abs() < 0.02, "{scale}");
    assert!(
        solution.inconsistent.is_empty(),
        "{:?}",
        solution.inconsistent
    );
    // Label the side view as a front view: it no longer fits.
    let mut wrong = observations.clone();
    wrong[2].yaw_deg = 0.0;
    let solution = solve(&wrong, 0.03).unwrap();
    assert!(solution.inconsistent.contains(&"view2".to_string()));
}

/// Only the six axis masks inform the hull. The seventh render checks
/// projection of the recovered chamfers from a new direction.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn visual_hull_from_rendered_masks_predicts_an_oblique_silhouette() {
    use serde_json::json;
    use vre::{hull, views::Raster, vision};
    use vre_core::{Control, views::Workspace};
    let project=Project::new(serde_json::from_value(json!({
        "version":1,"id":"test","name":"Box","brief":"",
        "parts":[{"id":"shell","name":"Shell","position":[0,0,-0.5],
        "shape":{"kind":"extrude","depth":1,"profile":[[-0.38,0],[0.38,0],[0.5,0.12],[0.5,0.88],[0.38,1],[-0.38,1],[-0.5,0.88],[-0.5,0.12]]}}]
    })).unwrap()).unwrap();
    let scene = project.scene().unwrap();
    let mut ws = Workspace::new("known").unwrap();
    let mut checks = Vec::new();
    for (i, (yaw, pitch)) in [
        (0., 0.),
        (90., 0.),
        (180., 0.),
        (-90., 0.),
        (0., 90.),
        (0., -90.),
        (35., 25.),
    ]
    .into_iter()
    .enumerate()
    {
        let cam = Camera {
            width: 384,
            height: 384,
            yaw,
            pitch,
            target: Some([0., 0.5, 0.]),
            span: Some(2.),
            mode: Mode::Beauty,
            ..Default::default()
        };
        let frame = render(&scene, &cam).unwrap();
        let mask: Vec<bool> = frame.silhouette().collect();
        if i < 6 {
            let raster = Raster {
                width: 384,
                height: 384,
                rgba: frame.rgba.as_chunks::<4>().0.to_vec(),
            };
            let window = [0, 0, 384, 384];
            let (_, _, outer, holes) =
                vision::report(&raster, window, &Default::default()).unwrap();
            let id = format!("view{i}");
            ws.sources.push(serde_json::from_value(json!({"id":id,"file":format!("{id}.png"),"size_px":[384,384],"sha256":"0".repeat(64),"kind":"image"})).unwrap());
            ws.views.push(serde_json::from_value(json!({"id":id,"source":id,"window_px":window,"role":"fit","camera":{"yaw_deg":yaw,"pitch_deg":pitch},"silhouette":{"outer":outer,"holes":holes}})).unwrap());
        }
        checks.push((cam, mask));
    }
    let report = hull::report(
        &ws,
        &serde_json::from_value(json!({"detail":"full"})).unwrap(),
        &Control::new(),
    )
    .unwrap();
    let volume = report["volume_m3"].as_f64().unwrap();
    let actual = 1. - 2. * 0.12_f64.powi(2);
    eprintln!("chamfered box {volume}, analytic {actual}");
    assert!((actual..=actual + 0.02).contains(&volume));
    let edit: vre::Edit = serde_json::from_value(
        json!({"revision":0,"label":"Check hull","changes":report["changes"]}),
    )
    .unwrap();
    let mut empty = project.document().clone();
    empty.parts.clear();
    let recovered = edit.preview(&Project::new(empty).unwrap()).unwrap();
    for (cam, mask) in checks {
        let frame = render(&recovered, &cam).unwrap();
        let (mut both, mut either) = (0, 0);
        for (a, b) in mask.into_iter().zip(frame.silhouette()) {
            both += usize::from(a && b);
            either += usize::from(a || b);
        }
        let iou = both as f64 / either as f64;
        eprintln!("yaw {}, pitch {}, IoU {iou}", cam.yaw, cam.pitch);
        assert!(iou >= 0.95);
    }
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn cube_remains_connected_through_control_edits() {
    for name in ["rear", "assembly"] {
        check_cube_controls(name);
    }
}

fn check_cube_controls(name: &str) {
    let path = format!("examples/cube/{name}.json");
    let source = Path::new(&path);
    let project = Project::load(source).unwrap();
    let base = project.scene().unwrap();
    let check = |scene: &vre_core::Scene| {
        let result = vre::assembly::analyze(
            scene,
            &vre::assembly::Query {
                tolerance_m: 0.00005,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result["components"]["count"], 1, "{result}");
        assert_eq!(result["contacts"]["crossing"], 0, "{result}");
        assert_eq!(result["contacts"]["undetermined"], 0);
    };
    check(&base);
    for (name, p) in &project.document().parameters {
        for bound in [p.min.unwrap(), p.max.unwrap()] {
            let mut edited = project.clone();
            edited.set(name, bound).unwrap();
            let scene = edited.scene().unwrap();
            check(&scene);
            for id in ["shell", "carrier", "seal", "liner"] {
                let part =
                    |s: &vre_core::Scene| s.parts.iter().find(|p| p.id == id).unwrap().clone();
                assert_eq!(part(&base), part(&scene));
            }
            edited.undo().unwrap();
            assert_eq!(edited.scene().unwrap(), base);
        }
    }
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn cube_fit_reports_a_conflict_and_can_recover_an_undersized_hub() {
    let mut project = Project::load(Path::new("examples/cube/assembly.json")).unwrap();
    let request = read_json(Path::new("examples/cube/fit.json")).unwrap();
    let fit = |p: &Project| vre::fit::views::solve(p, &request, &vre_core::Control::new()).unwrap();
    let r = fit(&project);
    assert!(r["edit"].is_null());
    assert_eq!(r["conflict"]["worse"][0]["id"], "front.oval0");
    assert_eq!(r["conflict"]["worse"][0]["axis"], "height");
    project.set("hub_radius", 0.0671875).unwrap();
    let before = project.scene().unwrap();
    let r = fit(&project);
    assert!(r["rms_after_px"].as_f64().unwrap() < 1.);
    let edit: vre::Edit = serde_json::from_value(r["edit"].clone()).unwrap();
    let preview = edit.preview(&project).unwrap();
    let changed = vre::diff(&before, &preview);
    assert_eq!(
        changed["changed"],
        serde_json::json!(["hub_cap", "roof_hub_cap"])
    );
    edit.commit(&mut project).unwrap();
    assert_eq!(project.scene().unwrap(), preview);
    project.undo().unwrap();
    assert_eq!(project.scene().unwrap(), before);
}

/// The construction views measure the authored cube: its outline, its
/// proportions and the parts whose edges disagree, without changing it.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn the_cube_assembly_is_compared_with_its_construction_views() {
    use serde_json::json;
    let project = std::path::Path::new("examples/cube/assembly.json");
    let before = std::fs::read(project).unwrap();
    let host = vre::tools::Host {
        project,
        export: None,
        actor: "test",
        control: vre_core::Control::new(),
        tasks: None,
        views: Some(std::path::Path::new("references/cube/views.json")),
    };
    let output = vre::tools::call(&host, "compare_views", json!({})).unwrap();
    let data = &output.data;
    assert!(output.images[0].starts_with(b"\x89PNG"));
    assert!(serde_json::to_vec(data).unwrap().len() < 16 * 1024);
    assert_eq!(data["views"].as_array().unwrap().len(), 6);
    let score = &data["score"];
    eprintln!("cube likeness {score}, proportions {}", data["proportions"]);
    let iou = score["iou"].as_f64().unwrap();
    assert!((0.9..0.96).contains(&iou), "{score}");
    // The authored case is about 5% too short for the sheet's proportions.
    let taller = data["proportions"]["correct_by"][1].as_f64().unwrap();
    assert!((1.03..1.07).contains(&taller), "{}", data["proportions"]);
    // The front outline falls short along the top and the bottom.
    let runs = &data["views"][0]["silhouette"]["worst_runs"];
    assert!(
        runs.as_array()
            .unwrap()
            .iter()
            .take(2)
            .all(|r| r["mean_px"].as_f64().unwrap() < -4.),
        "{runs}"
    );
    assert!(data["confirmed_parts"].as_u64().unwrap() > 0);
    assert_eq!(std::fs::read(project).unwrap(), before);
}
