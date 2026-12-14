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
    for name in MODELS
        .into_iter()
        .chain(["cube/rear", "cube/assembly", "cube/oriented"])
    {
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
    for name in MODELS
        .into_iter()
        .chain(["cube/rear", "cube/assembly", "cube/oriented"])
    {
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
    for name in ["rear", "assembly", "oriented"] {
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
            // The cassette's controls leave its housing alone. The case
            // height moves everything and is checked for joints only.
            if name == "case_height" {
                edited.undo().unwrap();
                continue;
            }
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
    let fixed = read_json(Path::new("examples/cube/compare.json")).unwrap();
    let output = vre::tools::call(&host, "compare_views", fixed).unwrap();
    let data = &output.data;
    assert!(output.images[0].starts_with(b"\x89PNG"));
    assert!(serde_json::to_vec(data).unwrap().len() < 16 * 1024);
    assert_eq!(data["views"].as_array().unwrap().len(), 6);
    let score = &data["score"];
    eprintln!("cube likeness {score}, proportions {}", data["proportions"]);
    let iou = score["iou"].as_f64().unwrap();
    assert!(iou >= 0.958, "{score}");
    assert!(score["outline_rms_px"].as_f64().unwrap() < 3.7, "{score}");
    assert!(score["edge_f"].as_f64().unwrap() >= 0.28, "{score}");
    assert_eq!(data["frame_from"], "request");
    assert_eq!(data["views"][0]["id"], "front");
    assert!(data["views"][0]["edges"]["recall"].as_f64().unwrap() >= 0.24);
    let freeze: serde_json::Value = read_json(Path::new("examples/cube/evaluate.json")).unwrap();
    for key in ["document_sha256", "workspace_sha256"] {
        assert_eq!(data[key], freeze[key]);
    }
    let mut invalid = freeze.clone();
    invalid["document_sha256"] = json!("0".repeat(64));
    let err = vre::tools::call(&host, "evaluate_views", invalid)
        .err()
        .unwrap();
    assert_eq!(err.target.as_deref(), Some("document_sha256"));
    let evaluation = vre::tools::call(&host, "evaluate_views", freeze).unwrap();
    assert!(evaluation.images[0].starts_with(b"\x89PNG"));
    assert!(evaluation.data.get("proposal").is_none());
    let views = evaluation.data["views"].as_array().unwrap();
    assert_eq!(views.len(), 2);
    for (row, id) in views.iter().zip(["front_oblique", "rear_oblique"]) {
        assert_eq!(row["id"], id);
        assert_eq!(row["silhouette"]["touches_border"], false);
        assert!(row["silhouette"]["iou"].as_f64().unwrap() >= 0.91);
        assert!(row["silhouette"]["symmetric_mean_px"].as_f64().unwrap() < 9.2);
        assert!(row["render_camera"]["target"].is_array());
    }
    // The case height control matches the sheet's proportions within 1.5%.
    for f in data["proportions"]["correct_by"].as_array().unwrap() {
        assert!(
            (f.as_f64().unwrap() - 1.).abs() <= 0.015,
            "{}",
            data["proportions"]
        );
    }
    // The outline is still beyond the proposal threshold.
    assert!(data["proposal"]["edit"].is_null(), "{}", data["proposal"]);
    assert_eq!(std::fs::read(project).unwrap(), before);
}

/// Six views of a scene side by side on a pale sheet, as a reference
/// workspace whose outlines view_mask's segmentation approved.
fn six_views(
    scene: &vre_core::Scene,
    size: u32,
) -> (
    vre_core::views::Workspace,
    std::collections::BTreeMap<String, vre::views::Raster>,
) {
    use serde_json::json;
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
        for p in &mesh.positions {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    let centre: [f32; 3] = std::array::from_fn(|i| (lo[i] + hi[i]) / 2.);
    let extent = (0..3).map(|i| hi[i] - lo[i]).fold(0., f32::max);
    let views = [
        ("front", 0., 0.),
        ("rear", 180., 0.),
        ("right", 90., 0.),
        ("left", -90., 0.),
        ("top", 0., 90.),
        ("base", 0., -90.),
    ];
    let width = size * views.len() as u32;
    let mut rgba = vec![[0u8; 4]; (width * size) as usize];
    for (i, &(_, yaw, pitch)) in views.iter().enumerate() {
        let camera = Camera {
            width: size,
            height: size,
            yaw,
            pitch,
            target: Some(centre),
            span: Some(extent * 1.2),
            mode: Mode::Beauty,
            transparent: true,
            ..Camera::default()
        };
        let frame = render(scene, &camera).unwrap();
        for (k, p) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (k as u32 % size, k as u32 / size);
            let a = f32::from(p[3]) / 255.;
            let mix = |c: u8| (f32::from(c) * a + 244. * (1. - a)).round() as u8;
            rgba[(y * width + i as u32 * size + x) as usize] =
                [mix(p[0]), mix(p[1]), mix(p[2]), 255];
        }
    }
    let raster = vre::views::Raster {
        width,
        height: size,
        rgba,
    };
    let mut ws = vre_core::views::Workspace::new("examples").unwrap();
    ws.sources.push(
        serde_json::from_value(
            json!({"id": "sheet", "file": "sheet.png", "sha256": "0".repeat(64),
            "size_px": [width, size], "kind": "sheet"}),
        )
        .unwrap(),
    );
    for (i, &(id, yaw, pitch)) in views.iter().enumerate() {
        let window = [i as u32 * size, 0, (i as u32 + 1) * size, size];
        let (data, ..) = vre::vision::report(&raster, window, &Default::default()).unwrap();
        ws.views.push(
            serde_json::from_value(
                json!({"id": id, "source": "sheet", "window_px": window, "role": "fit",
                "camera": {"yaw_deg": yaw, "pitch_deg": pitch}, "silhouette": data["silhouette"]}),
            )
            .unwrap(),
        );
    }
    (
        ws,
        std::collections::BTreeMap::from([("sheet".to_string(), raster)]),
    )
}

/// Every example agrees with renders of itself. A well-measured part moved
/// in the model alone is found, confirmed, and moved back by the proposal.
#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn every_example_agrees_with_its_own_views_and_returns_a_moved_part() {
    use serde_json::{Value, json};
    use vre::likeness;
    use vre_core::Control;
    let size = 256;
    let mut failures = Vec::new();
    let (mut recovered, mut attempted) = (0, 0);
    for name in [
        "relic",
        "portal",
        "plume",
        "guardian",
        "automaton",
        "gate",
        "gate-v2",
        "sanctuary",
        "cube/assembly",
    ] {
        let started = std::time::Instant::now();
        let project = Project::load(Path::new(&format!("examples/{name}.json"))).unwrap();
        let scene = project.scene().unwrap();
        let (ws, rasters) = six_views(&scene, size);
        let full: likeness::Request = serde_json::from_value(json!({"detail": "full"})).unwrap();
        let (own, _) = likeness::report(&project, &ws, &rasters, &full, &Control::new()).unwrap();
        let score = own["score"].clone();
        if std::env::var("VRE_LIKENESS_DEBUG").is_ok() {
            let parts = own["parts"].as_array().unwrap();
            let moved: Vec<String> = own["proposal"]["moves"]
                .as_array()
                .map(|m| {
                    m.iter()
                        .map(|m| {
                            let id = m["node"].as_str().unwrap_or("?");
                            let detail = m["parts"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .filter_map(|p| p.as_str())
                                .filter_map(|p| parts.iter().find(|r| r["id"] == p))
                                .map(|r| {
                                    let pv = r["per_view"].as_array().unwrap();
                                    let gain: f64 = pv
                                        .iter()
                                        .filter(|v| v["reliable"] == true)
                                        .map(|v| {
                                            v["inliers_after"].as_f64().unwrap()
                                                - v["inliers_before"].as_f64().unwrap()
                                        })
                                        .fold(0., f64::max);
                                    format!("{}px gain {:.2}", r["offset_px"], gain)
                                })
                                .collect::<Vec<_>>()
                                .join(",");
                            format!("{id}[{detail}]")
                        })
                        .collect()
                })
                .unwrap_or_default();
            eprintln!("{name} self proposal: {}", moved.join(" "));
            for m in own["proposal"]["moves"].as_array().into_iter().flatten() {
                for id in m["parts"].as_array().unwrap() {
                    if let Some(row) = parts.iter().find(|r| r["id"] == *id) {
                        eprintln!("{name} self row {id}: {row}");
                    }
                }
            }
        }
        let n = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        // The best-measured confirmed part that the proposal could move.
        let doc = project.document();
        let candidate = own["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["confirmed"] == true)
            .filter_map(|p| {
                let id = p["id"].as_str()?;
                let node = doc.parts.iter().find(|n| n.id == id)?;
                let literal = node.position.iter().all(Value::is_number);
                let leaf = !doc.parts.iter().any(|c| c.parent.as_deref() == Some(id));
                let points: u64 = p["per_view"]
                    .as_array()?
                    .iter()
                    .filter_map(|v| v["points"].as_u64())
                    .sum();
                (literal
                    && leaf
                    && node.repeat.is_none()
                    && node.mirror.is_none()
                    && p["views"].as_u64()? >= 3)
                    .then_some((points, id.to_string()))
            })
            .max();
        let mut row = format!(
            "{name:14} parts {:4} | own IoU {:.3} outline {:.2} px edge F {:.3} | measured {} confirmed {}",
            scene.parts.iter().filter(|p| p.mesh.is_some()).count(),
            n(&score["iou"]),
            n(&score["outline_rms_px"]),
            n(&score["edge_f"]),
            own["measured_parts"],
            own["confirmed_parts"],
        );
        if n(&score["iou"]) < 0.93 || n(&score["outline_rms_px"]) > 1.0 || n(&score["edge_f"]) < 0.7
        {
            failures.push(format!("{name}: self agreement {score}"));
        }
        // A model compared with its own views needs no correction.
        if !own["proposal"]["edit"].is_null() {
            failures.push(format!("{name}: proposes {}", own["proposal"]["moves"]));
        }
        let Some((_, id)) = candidate else {
            eprintln!("{row} | no movable confirmed part");
            continue;
        };
        // Shift it 4 px right and 3 px up in the front view.
        let k = f64::from(size)
            / f64::from(
                (0..3)
                    .map(|i| {
                        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                        for p in scene
                            .parts
                            .iter()
                            .filter_map(|p| p.mesh.as_ref())
                            .flat_map(|m| &m.positions)
                        {
                            lo = lo.min(p[i]);
                            hi = hi.max(p[i]);
                        }
                        hi - lo
                    })
                    .fold(0., f32::max)
                    * 1.2,
            );
        let shift = glam::Vec3::new((4. / k) as f32, (3. / k) as f32, 0.);
        let mut moved_doc = doc.clone();
        let node = moved_doc.parts.iter_mut().find(|n| n.id == id).unwrap();
        let local = match &node.parent {
            Some(p) => doc
                .world_transform(p)
                .unwrap()
                .inverse()
                .transform_vector3(shift),
            None => shift,
        };
        for i in 0..3 {
            node.position[i] = json!(node.position[i].as_f64().unwrap() + f64::from(local[i]));
        }
        let mut moved = Project::new(moved_doc).unwrap();
        // Keep the placement of the first comparison, as the guide advises.
        let pinned: likeness::Request = serde_json::from_value(json!({"detail": "full",
            "frame": {"centre_m": own["frame"]["centre_m"], "unit_m": own["frame"]["unit_m"]}}))
        .unwrap();
        let full = pinned;
        let (found, _) = likeness::report(&moved, &ws, &rasters, &full, &Control::new()).unwrap();
        let row_of = |data: &Value| {
            data["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == id)
                .cloned()
        };
        let measured = row_of(&found);
        if std::env::var("VRE_LIKENESS_DEBUG").is_ok() {
            eprintln!(
                "{name} {id} shift {shift:?} k {k}: {:#}",
                measured.clone().unwrap_or_default()
            );
        }
        let error_px = measured.as_ref().map(|p| {
            let m = p["move_m"].as_array().unwrap();
            let truth = [-shift.x, -shift.y, 0.];
            (0..3)
                .filter_map(|i| m[i].as_f64().map(|v| (v - f64::from(truth[i])) * k))
                .map(|d| d * d)
                .sum::<f64>()
                .sqrt()
        });
        row += &format!(
            " | moved {id}: error {:.2} px",
            error_px.unwrap_or(f64::NAN)
        );
        // Compare, apply the proposal and compare again, as an agent would.
        let mut current = found;
        let mut rounds = 0;
        let mut left = row_of(&current).map_or(f64::NAN, |p| n(&p["offset_px"]));
        while rounds < 3 && left.partial_cmp(&1.) != Some(std::cmp::Ordering::Less) {
            let edit = current["proposal"]["edit"].clone();
            if edit.is_null() {
                break;
            }
            if std::env::var("VRE_LIKENESS_DEBUG").is_ok() {
                eprintln!(
                    "{name} round {rounds} moves {}",
                    current["proposal"]["moves"]
                );
            }
            // Preview first and keep the edit only if the parts it moves
            // come closer to the references, as the guide advises.
            let names: Vec<String> = current["proposal"]["moves"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|m| m["parts"].as_array().unwrap().iter())
                .filter_map(|p| p.as_str().map(String::from))
                .collect();
            let offsets = |data: &Value| -> f64 {
                names
                    .iter()
                    .map(|id| {
                        data["parts"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|p| p["id"] == id.as_str())
                            .map_or(0., |p| n(&p["offset_px"]))
                    })
                    .sum()
            };
            let preview: likeness::Request = serde_json::from_value(json!({
                "detail": "full",
                "frame": {"centre_m": own["frame"]["centre_m"], "unit_m": own["frame"]["unit_m"]},
                "preview": edit,
            }))
            .unwrap();
            let (seen, _) =
                likeness::report(&moved, &ws, &rasters, &preview, &Control::new()).unwrap();
            if offsets(&seen) >= offsets(&current) {
                break;
            }
            let edit: vre::Edit =
                serde_json::from_value(current["proposal"]["edit"].clone()).unwrap();
            edit.commit(&mut moved).unwrap();
            rounds += 1;
            current = likeness::report(&moved, &ws, &rasters, &full, &Control::new())
                .unwrap()
                .0;
            left = row_of(&current).map_or(0., |p| n(&p["offset_px"]));
            if std::env::var("VRE_LIKENESS_DEBUG").is_ok() {
                eprintln!(
                    "{name} after round {rounds}: {}",
                    row_of(&current).unwrap_or_default()
                );
            }
        }
        // The truth: how far the part still is from where it belongs.
        let at = |d: &vre_core::Document| d.world_transform(&id).unwrap().w_axis.truncate();
        let truly = f64::from((at(moved.document()) - at(doc)).length()) * k;
        row += &format!(
            " | after {rounds} rounds {truly:.2} px off (reported {left:.2}), IoU {:.3} | {:.1} s",
            n(&current["score"]["iou"]),
            started.elapsed().as_secs_f64()
        );
        eprintln!("{row}");
        // Corrections never take a part further from where it belongs.
        if truly > 5.01 {
            failures.push(format!("{name}: {id} moved further, {truly:.2} px off"));
        }
        recovered += usize::from(truly <= 1.5);
        attempted += 1;
    }
    eprintln!("{recovered} of {attempted} moved parts returned within 1.5 px");
    assert!(2 * recovered >= attempted, "{recovered} of {attempted}");
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
#[ignore = "run with cargo test --release --test artwork -- --ignored"]
fn measured_hub_fit_uses_the_sheet_and_refuses_unrelated_targets() {
    use serde_json::{Value, json};
    use vre_core::{Control, ErrorCode};
    let project = Path::new("examples/cube/oriented.json");
    let ws = Path::new("references/cube/oriented.json");
    let before = std::fs::read(project).unwrap();
    let sheet = std::fs::read(ws).unwrap();
    let host = vre::tools::Host {
        project,
        export: None,
        actor: "test",
        control: Control::new(),
        tasks: None,
        views: Some(ws),
    };
    let fixed = read_json(Path::new("examples/cube/compare.json")).unwrap();
    let data = vre::tools::call(&host, "compare_views", fixed)
        .unwrap()
        .data;
    let score = &data["score"];
    assert!(score["iou"].as_f64().unwrap() >= 0.962);
    assert!(score["outline_rms_px"].as_f64().unwrap() < 3.4);
    assert!(score["edge_f"].as_f64().unwrap() >= 0.295);
    let freeze: Value = read_json(Path::new("examples/cube/oriented.evaluate.json")).unwrap();
    for key in ["document_sha256", "workspace_sha256"] {
        assert_eq!(data[key], freeze[key]);
    }
    // This frozen experiment fails both obliques. Keep the approved assembly separate.
    let result = vre::tools::call(&host, "evaluate_views", freeze).unwrap();
    for (i, iou) in [0.908, 0.909].into_iter().enumerate() {
        assert_eq!(result.data["views"][i]["silhouette"]["iou"], iou);
    }
    let args: Value = read_json(Path::new("examples/cube/ovals.json")).unwrap();
    let call = |q| vre::tools::call(&host, "fit_ovals", q);
    let r = call(args.clone()).unwrap().data;
    assert!(serde_json::to_vec(&r).unwrap().len() < 16 * 1024);
    let rows = &r["observations"];
    assert_eq!(rows[0]["id"], "front.oval0");
    assert_eq!(rows[1]["id"], "top.oval4");
    assert!((rows[0]["target_px"][0].as_f64().unwrap() - 46.739).abs() < 0.01);
    assert!((rows[1]["target_px"][1].as_f64().unwrap() - 58.611).abs() < 0.01);
    assert!(rows[1]["center_offset_before_px"].as_f64().unwrap() < 2.);
    assert_eq!(r["conflict"]["worse"][0]["axis"], "height");
    assert!(r["rms_after_px"].as_f64().unwrap() < r["rms_before_px"].as_f64().unwrap());
    let edit: vre::Edit = serde_json::from_value(r["edit"].clone()).unwrap();
    assert_eq!(
        edit.preview_diff(&Project::load(project).unwrap())
            .unwrap()
            .0["changed"],
        json!(["hub_cap", "roof_hub_cap"])
    );
    for (field, val, code) in [
        ("view", "front_oblique", ErrorCode::Precondition),
        ("view", "hero", ErrorCode::Precondition),
        ("view", "front", ErrorCode::Precondition),
        ("oval", "oval12345", ErrorCode::NotFound),
        ("part", "north_top_nut_head_0", ErrorCode::Precondition),
    ] {
        let mut bad = args.clone();
        bad["targets"][1][field] = json!(val);
        assert_eq!(call(bad).err().unwrap().code, code);
    }
    let mut bad = args.clone();
    bad["workspace_sha256"] = json!("0".repeat(64));
    assert_eq!(call(bad).err().unwrap().code, ErrorCode::Integrity);
    let mut bad = args.clone();
    bad["targets"][1] = bad["targets"][0].clone();
    assert!(call(bad).is_err());
    host.control.cancel();
    assert_eq!(call(args).err().unwrap().code, ErrorCode::Cancelled);
    assert_eq!(before, std::fs::read(project).unwrap());
    assert_eq!(sheet, std::fs::read(ws).unwrap());
}

#[test]
fn relative_depth_is_crop_bound_read_only_and_reversible_in_sign() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde_json::{Value, json};
    use vre_core::{Control, ErrorCode};
    let project = Path::new("examples/cube/oriented.json");
    let ws = Path::new("references/cube/oriented.json");
    let before = std::fs::read(project).unwrap();
    let host = vre::tools::Host {
        project,
        export: None,
        actor: "test",
        control: Control::new(),
        tasks: None,
        views: Some(ws),
    };
    let meta: Value = read_json(Path::new("examples/cube/oriented.evaluate.json")).unwrap();
    let sheet: Value = read_json(ws).unwrap();
    let ramp: Vec<u8> = (0..393 * 360).map(|i| (i / 720) as u8).collect();
    let req = json!({"view":"front","window_px":[9,118,369,511],
        "workspace_sha256":meta["workspace_sha256"],"source_sha256":sheet["sources"][0]["sha256"],
        "estimator":"test ramp","weights_sha256":"a".repeat(64),
        "camera":{"width":360,"height":393,"yaw":0.,"pitch":0.,"target":[0.,0.,0.],"span":1.26},
        "near_white_u8":STANDARD.encode(&ramp)});
    let call = |q| vre::tools::call(&host, "compare_depth", q);
    let output = call(req.clone()).unwrap();
    assert!(output.images[0].starts_with(b"\x89PNG"));
    assert!(serde_json::to_vec(&output.data).unwrap().len() < 16384);
    assert!(output.data["overlap_px"].as_u64().unwrap() > 50000);
    assert!(!output.data["regions"].as_array().unwrap().is_empty());
    let mut other = req.clone();
    other["near_white_u8"] =
        json!(STANDARD.encode(ramp.iter().map(|x| 255 - x).collect::<Vec<_>>()));
    let reverse = call(other).unwrap().data;
    let rho = output.data["spearman"].as_f64().unwrap();
    assert!(rho.abs() > 0.01 && (rho + reverse["spearman"].as_f64().unwrap()).abs() < 1e-6);
    for (key, value, code) in [
        ("window_px", json!([8, 118, 368, 511]), ErrorCode::Integrity),
        (
            "workspace_sha256",
            json!("f".repeat(64)),
            ErrorCode::Integrity,
        ),
        ("source_sha256", json!("f".repeat(64)), ErrorCode::Integrity),
        ("view", json!("front_oblique"), ErrorCode::Precondition),
        (
            "near_white_u8",
            json!(STANDARD.encode(vec![12; ramp.len()])),
            ErrorCode::Precondition,
        ),
    ] {
        let mut bad = req.clone();
        bad[key] = value;
        assert_eq!(call(bad).err().unwrap().code, code);
    }
    let mut malformed = req.clone();
    malformed["near_white_u8"] = json!("!".repeat(req["near_white_u8"].as_str().unwrap().len()));
    assert_eq!(
        call(malformed).err().unwrap().target.as_deref(),
        Some("near_white_u8")
    );
    let mut bad = req.clone();
    bad["camera"]["yaw"] = json!(90.);
    assert_eq!(call(bad).err().unwrap().code, ErrorCode::Precondition);
    host.control.cancel();
    assert_eq!(call(req).err().unwrap().code, ErrorCode::Cancelled);
    assert_eq!(std::fs::read(project).unwrap(), before);
}

fn relic_measure(tool: &str, file: &str, part: Option<&str>) -> serde_json::Value {
    let host = vre::tools::Host {
        project: Path::new("examples/relic.json"),
        actor: "test",
        views: Some(Path::new("references/relic.views.json")),
        export: None,
        tasks: None,
        control: vre_core::Control::new(),
    };
    let mut args: serde_json::Value = read_json(Path::new(file)).unwrap();
    if let Some(id) = part {
        args["part"] = id.into();
        args.as_object_mut().unwrap().remove("region_px");
    }
    let out = vre::tools::call(&host, tool, args).unwrap();
    assert!(out.images[0].starts_with(b"\x89PNG"));
    assert!(out.data.to_string().len() < 16 * 1024);
    out.data
}

#[test]
#[ignore = "full resolution source and render, run in release"]
fn relic_measures_paired_features_and_keeps_uncertainty() {
    // Both sides use the ring plane, so both R0 are the enamel's outer edge.
    let report = relic_measure("compare_face", "examples/metrology/compare.json", None);
    let records = &report["records"];
    assert!((24.0..32.0).contains(&report["source_plane"]["tilt_deg"].as_f64().unwrap()));
    assert!((report["render_plane"]["tilt_deg"].as_f64().unwrap() - 27.4).abs() < 1.);
    // One crown of 16 rays on both sides since the model's correction.
    for side in ["source", "render"] {
        assert_eq!(records[0][side]["order"], 16);
    }
    assert!(records[0]["delta"]["phase_deg"].as_f64().unwrap().abs() < 6.);
    // The model's eight cabochons all show; the original's ring is not
    // stable under this plane and is left unasserted.
    assert_eq!(records[1]["render"]["order"], 8);
    assert_eq!(records[1]["render"]["seen"], 8);
    assert!(records[1]["delta"]["radius_r0"].as_f64().unwrap().abs() < 0.05);
    // The stone's edge now pairs within 0.05 R0; it was 0.089 too large.
    assert_eq!(records[2]["status"], "paired");
    assert!(records[2]["delta"]["radius_r0"].as_f64().unwrap().abs() < 0.05);
    assert_eq!(records[3]["status"], "ambiguous");
    assert!(records[3]["delta"]["radius_r0"].is_null());
}

#[test]
#[ignore = "full resolution mesh inspection, run in release"]
fn relic_indexed_islands_are_separate_from_visible_repetitions() {
    for (part, count) in [("lapis", 8), ("sunburst", 16)] {
        let data = relic_measure(
            "inspect_details",
            "examples/metrology/relic.json",
            Some(part),
        );
        let geometry = &data["model_part"];
        assert_eq!(geometry["index_components"], count);
        assert!(geometry["material"]["color"].is_array());
        let probe = &data["rows"][0]["model_surface"];
        assert_eq!(probe["part"], part);
        assert!(probe["normal"].is_array() && probe["world_m"].is_array());
    }
}

#[test]
#[ignore = "ten full-resolution measurements, run in release"]
fn relic_rechecks_colour_sensitivity_and_withheld_rim_marks() {
    let colour = relic_measure("check_face", "examples/metrology/check.json", None);
    assert_eq!(colour["plane"]["repeatable"], false);
    assert!(colour["plane"]["projection_span_px"].as_f64().unwrap() > 40.);
    let rays = &colour["records"][0];
    assert_eq!(rays["observations"][3]["order"], 15);
    assert_eq!(rays["repeatable"], false);
    let stones = &colour["records"][1];
    assert_eq!(stones["matched"], 4);
    assert_eq!(stones["candidates"][3], 0);
    assert!(stones["observations"][3].is_null());

    let rim = relic_measure("check_face", "examples/metrology/check-rim.json", None);
    assert_eq!(rim["source_sha256"], colour["source_sha256"]);
    assert_ne!(rim["request_sha256"], colour["request_sha256"]);
    assert_eq!(rim["plane"]["repeatable"], false);
    assert!(rim["plane"]["projection_span_px"].as_f64().unwrap() < 5.);
    let mut witnesses = std::collections::BTreeSet::new();
    let mut unsupported = 0;
    for (fold, trial) in rim["trials"].as_array().unwrap().iter().enumerate() {
        for mark in trial["check"]["held_out"].as_array().unwrap() {
            let i = mark["index"].as_u64().unwrap() as usize;
            assert_eq!(fold, i % 5);
            assert!(witnesses.insert(i));
            unsupported += usize::from(mark["edge_px"].is_null());
        }
    }
    assert_eq!(witnesses.len(), 43);
    assert!(unsupported > 0);
    let rays = &rim["records"][0];
    assert!(
        rays["observations"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["order"] == 16)
    );
    assert_eq!(rays["repeatable"], false);
}
