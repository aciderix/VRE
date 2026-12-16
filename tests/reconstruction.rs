use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
};
use vre::{Error, Settings, inspect, plan, point, reconstruct};
#[test]
fn presets_and_limits() {
    for file in fs::read_dir("examples").unwrap() {
        let cfg: Settings =
            serde_json::from_slice(&fs::read(file.unwrap().path()).unwrap()).unwrap();
        cfg.validate().unwrap();
        let copy: Settings = serde_json::from_value(serde_json::to_value(&cfg).unwrap()).unwrap();
        assert_eq!(copy.anchors, cfg.anchors);
    }
    for value in [
        json!({"trim":9}),
        json!({"grid":1000}),
        json!({"anchors":[[0,0],[1,30],[2,-180]]}),
        json!({"views":0}),
        json!({"center":[0,1]}),
        json!({"parts":[{"id":"../foo","min":[0,0,0],"max":[1,1,1]}]}),
    ] {
        assert!(
            serde_json::from_value::<Settings>(value)
                .unwrap()
                .validate()
                .is_err()
        );
    }
    assert!(serde_json::from_str::<Settings>(r#"{"unknown":5}"#).is_err());
}

// The camera sees an ellipsoid with exact analytic silhouettes. Use lossless CFR
// frames so the metric also exercises frame indexing, segmentation and PNG I/O.
fn fixture(path: &Path) {
    let mut proc = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            "160x160",
            "-r",
            "24",
            "-i",
            "pipe:0",
            "-c:v",
            "libx264rgb",
            "-crf",
            "0",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("install FFmpeg");
    let mut stream = proc.stdin.take().unwrap();
    for frame in 0..=16 {
        let (s, c) = (std::f32::consts::TAU * frame as f32 / 16.).sin_cos();
        let r2 = (0.30 * c).powi(2) + (0.20 * s).powi(2);
        let mut rgb = vec![];
        for i in 0..160 * 160 {
            let u = ((i % 160) as f32 - 79.5) / 160.;
            let v = ((i / 160) as f32 - 79.5) / 160.;
            rgb.extend(if u * u / r2 + (v / 0.4).powi(2) < 1. {
                [120u8, 23, 60]
            } else {
                [245; 3]
            });
        }
        stream.write_all(&rgb).unwrap();
    }
    drop(stream);
    assert!(proc.wait().unwrap().success());
}
#[test]
fn reconstruction_and_history() {
    let tmp = std::env::temp_dir().join(format!("vre-fixture-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let input = tmp.join("synthetic.mp4");
    fixture(&input);
    let out = tmp.join("scene");
    let cfg:Settings=serde_json::from_value(json!({"height":160,"grid":72,"views":16,"trim":0,"closing":0,"parts":[{"id":"cap","min":[-1,0.2,-1],"max":[1,1,1]}]})).unwrap();
    let cancel = AtomicBool::new(false);
    let job = plan(&input, &cfg).unwrap();
    assert_eq!(job["frame_yaw"][4], json!([4, 90.]));
    assert!(!out.exists());
    assert!(matches!(
        reconstruct(&input, &out, &cfg, &AtomicBool::new(true)),
        Err(Error::Cancelled)
    ));
    assert!(!out.exists());
    let summary = reconstruct(&input, &out, &cfg, &cancel).unwrap();
    let doc: Value = serde_json::from_slice(&fs::read(out.join("project.json")).unwrap()).unwrap();
    assert_eq!(doc["history"][0]["settings"]["grid"], 72);
    assert_eq!(doc["history"][0]["source_sha256"], doc["source"]["sha256"]);
    assert_eq!(summary["triangles"], inspect(&out).unwrap()["triangles"]);
    assert_eq!(summary["surface_topology"]["irregular_edges"], 0);
    assert!(
        summary["mean_mask_iou"].as_f64().unwrap() > 0.965,
        "{summary}"
    );
    let glb = fs::read(out.join("model.glb")).unwrap();
    assert_eq!(&glb[..4], b"glTF");
    assert_eq!(
        u32::from_le_bytes(glb[8..12].try_into().unwrap()) as usize,
        glb.len()
    );
    let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&glb[20..20 + len]).unwrap();
    assert_eq!(json["nodes"][1]["name"], "cap");
    assert_eq!(point(&out, 0, 80, 30).unwrap()["part"], "cap");
    assert_eq!(point(&out, 0, 0, 0).unwrap()["status"], "background");
    assert!(point(&out, 0, 160, 1).is_err());
    for (frame, z) in [(0, 1.30), (4, 1.20), (8, 1.30)] {
        let p = point(&out, frame, 80, 80).unwrap();
        let error = (p["depth_relative"].as_f64().unwrap() - z).abs();
        assert!(error < 0.015, "{p}");
        if frame == 0 {
            assert!(p["normal_world"][2].as_f64().unwrap() > 0.97);
        }
    }
    assert!(reconstruct(&input, &out, &cfg, &cancel).is_err());
    let mut newer = doc.clone();
    newer["schema_version"] = json!(2);
    fs::write(out.join("project.json"), newer.to_string()).unwrap();
    assert!(inspect(&out).is_err());
    fs::write(out.join("project.json"), doc.to_string()).unwrap();
    fs::write(out.join("model.glb"), b"damaged").unwrap();
    assert!(inspect(&out).is_err());
    let fail = tmp.join("broken");
    fs::write(&fail, b"bad video").unwrap();
    assert!(reconstruct(&fail, &tmp.join("failed"), &cfg, &cancel).is_err());
    assert_eq!(fs::read_dir(&tmp).unwrap().count(), 3);
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn calibration_recipe_has_source_identity() {
    let path = std::env::temp_dir().join(format!("vre-identity-{}", std::process::id()));
    fs::write(&path, b"abc").unwrap();
    let data=json!({"operation":"calibrate.v1","source_sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","settings":{"anchors":[[0,0],[100,-360]]}}).to_string();
    assert_eq!(
        vre::settings_from_json(&path, data.as_bytes())
            .unwrap()
            .anchors[1][1],
        -360.
    );
    fs::write(&path, b"changed").unwrap();
    assert!(vre::settings_from_json(&path, data.as_bytes()).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
#[ignore = "requires VRE_DEPTH_MODEL, ONNX Runtime, NumPy and Pillow"]
fn real_depth_worker_and_fusion() {
    let tmp = std::env::temp_dir().join(format!("vre-onnx-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let input = tmp.join("synthetic.mp4");
    fixture(&input);
    let priors = tmp.join("prediction");
    let out = tmp.join("enhanced");
    let cfg = Settings {
        grid: 64,
        height: 160,
        views: 8,
        trim: 0,
        closing: 0,
        ..Settings::default()
    };
    let cancel = AtomicBool::new(false);
    vre::predict(&input, &priors, &cfg, vre::Device::Cpu, &cancel).unwrap();
    let result = vre::fuse(&input, &priors, &out, &cancel).unwrap();
    assert!(result["fusion"].is_object());
    assert_eq!(inspect(&out).unwrap()["triangles"], result["triangles"]);
    assert!(
        point(&out, 0, 80, 80).unwrap()["neural"]["relative_inverse_code"]
            .as_u64()
            .unwrap()
            > 0
    );
    let detail = tmp.join("high");
    vre::sharpen(&input, &priors, &detail, vre::Device::Cpu, &cancel).unwrap();
    let hq = tmp.join("tsdf");
    let fused = vre::tsdf(&input, &detail, &hq, &cancel).unwrap();
    assert_eq!(
        fused["triangles"].as_u64().unwrap(),
        4 * result["triangles"].as_u64().unwrap()
    );
    assert_eq!(
        inspect(&hq).unwrap()["surface_topology"]["irregular_edges"],
        0
    );
    let doc: Value = serde_json::from_slice(&fs::read(hq.join("project.json")).unwrap()).unwrap();
    assert_eq!(doc["history"][1]["operation"], "tsdf.v1");
    assert_eq!(fused["fusion"]["held_out_relief"][0]["frame"], 8);
    let p = point(&hq, 0, 80, 80).unwrap();
    assert!(p["neural"]["primary_weight"].is_number());
    assert!(p["neural"]["normal_offset"].as_f64().unwrap().abs() <= 0.04101);
    fs::write(detail.join("frame-000000.detail.f32"), b"damaged").unwrap();
    let corrupt = tmp.join("corrupted");
    assert!(vre::tsdf(&input, &detail, &corrupt, &cancel).is_err());
    assert!(!corrupt.exists());
    fs::write(priors.join("frame-000000.f32"), b"damaged").unwrap();
    let fail = tmp.join("bad-project");
    assert!(vre::fuse(&input, &priors, &fail, &cancel).is_err());
    assert!(!fail.exists());
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn editable_assembly_from_cached_project() {
    let tmp = std::env::temp_dir().join(format!("vre-components-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let input = tmp.join("scene.mp4");
    fixture(&input);
    let cancel = AtomicBool::new(false);
    let parent = tmp.join("parent");
    let cfg = Settings {
        grid: 64,
        height: 160,
        views: 8,
        trim: 0,
        closing: 0,
        ..Settings::default()
    };
    reconstruct(&input, &parent, &cfg, &cancel).unwrap();
    // A deterministic synthetic prediction keeps the non-ONNX suite offline.
    let mut doc: Value =
        serde_json::from_slice(&fs::read(parent.join("project.json")).unwrap()).unwrap();
    doc["history"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"op-2","operation":"tsdf.v1"}));
    fs::write(parent.join("project.json"), doc.to_string()).unwrap();
    let frame = parent.join("frame-000000");
    let mut buf = vec![];
    {
        let mut enc = png::Encoder::new(&mut buf, 160, 160);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Sixteen);
        enc.write_header()
            .unwrap()
            .write_image_data(&[128; 160 * 160 * 2])
            .unwrap();
    }
    fs::write(frame.join("neural.png"), buf).unwrap();
    fs::write(
        frame.join("alignment.json"),
        json!({"frame":0,"raw_min":0,"raw_max":1,"fit":{"scale":0.4,"offset":0,"usable":true}})
            .to_string(),
    )
    .unwrap();
    let recipe = json!({"asset":cfg.name,"source_sha256":doc["source"]["sha256"],"frame":0,"pieces":[{"id":"badge","outline":[[67,67],[92,67],[92,92],[67,92]],"inset":0.02,"detail":0,"explode":[0.3,0.,0.]}]});
    let job = serde_json::from_value(recipe).unwrap();
    let out = tmp.join("assembly");
    assert!(matches!(
        vre::components::build(&parent, &job, &out, None, &AtomicBool::new(true)),
        Err(Error::Cancelled)
    ));
    let summary = vre::components::build(&parent, &job, &out, None, &cancel).unwrap();
    assert_eq!(inspect(&out).unwrap()["parts"], summary["parts"]);
    assert_eq!(summary["parts"][0]["connected_shells"], 1);
    let report = vre::components::audit(&out, &cancel).unwrap();
    assert_eq!(report["contacts"][0]["parts"], json!(["badge", "body"]));
    assert_eq!(
        report["matched_pairs"],
        summary["parts"][0]["faces"]["designed_seat"]
    );
    let q = point(&out, 0, 80, 80).unwrap();
    assert_eq!(q["part"], "badge");
    assert!(
        (q["designed_contact_depth"].as_f64().unwrap() - q["front"].as_f64().unwrap() - 0.02).abs()
            < 0.0001
    );
    assert_eq!(point(&out, 0, 80, 41).unwrap()["part"], "body");
    assert_eq!(point(&out, 0, 1, 1).unwrap()["status"], "background");
    assert!(point(&out, 4, 80, 80).is_err());
    assert!(vre::components::build(&parent, &job, &out, None, &cancel).is_err());
    let study = serde_json::from_value(json!({"recipe":job,"patterns":[]})).unwrap();
    let newer = tmp.join("refined");
    let stats = vre::components::refine(&parent, &study, &newer, None, &cancel).unwrap();
    assert!(stats["refinement"]["held_out"].is_array());
    assert_eq!(
        vre::components::audit(&newer, &cancel).unwrap()["matched_pairs"],
        report["matched_pairs"]
    );
    assert_eq!(
        point(&newer, 0, 80, 80).unwrap()["refinement"]["motif_peers"],
        0
    );
    let compare = vre::components::compare(&parent, &out, &newer, &cancel).unwrap();
    assert_eq!(compare["parts"][0]["mask_iou"], 1.);
    assert_eq!(compare["parts"][1]["mask_iou"], 1.);
    let vol = tmp.join("vol");
    let mut op = vre::components::volume::Job {
        part: "body".into(),
        step_px: 2,
        votes: 2,
        margin_px: 2.,
    };
    let create = |op: &vre::components::volume::Job| {
        vre::components::volume::build(&parent, &newer, op, &vol, &cancel)
    };
    let summary = create(&op).unwrap();
    assert_eq!(
        summary["parts"][0]["triangles"],
        stats["parts"][0]["triangles"]
    );
    assert_eq!(inspect(&vol).unwrap()["target"], "body");
    assert_eq!(
        point(&vol, 0, 80, 80).unwrap()["status"],
        "inferred_intervals"
    );
    assert_eq!(point(&vol, 0, 1, 1).unwrap()["status"], "outside_target");
    assert!(point(&vol, 1, 80, 80).is_err());
    assert!(create(&op).is_err());
    let output = tmp.join("art");
    let mut plan:vre::components::volume::Study=serde_json::from_value(json!({
        "asset":cfg.name,"source_sha256":doc["source"]["sha256"],"volume":op,"passes":2,"fit_px":1.,
        "strokes":[{"id":"line","points":[[74.,80.],[86.,80.]],"radius_px":2.5,"lift_px":1.2,"search_px":0.}]
    })).unwrap();
    let run = |plan: &vre::components::volume::Study| {
        vre::components::volume::sculpt(&parent, &newer, plan, &output, &cancel)
    };
    let lines = tmp.join("traces");
    use vre::components::volume::{feature, trace};
    let result = trace(&parent, &newer, &plan, &lines, &cancel).unwrap();
    assert_eq!(result["existing"], 1);
    let proposal: vre::components::volume::Study =
        serde_json::from_slice(&fs::read(lines.join("study.json")).unwrap()).unwrap();
    assert_eq!(proposal.strokes[0].id, "line");
    assert_eq!(
        proposal.strokes.len(),
        1 + result["proposed"].as_u64().unwrap() as usize
    );
    assert!(trace(&parent, &newer, &plan, &lines, &cancel).is_err());
    if result["candidates"] != 0 {
        assert_eq!(
            feature(&lines, "ridge-0001").unwrap()["feature"]["id"],
            "ridge-0001"
        );
    }
    assert!(feature(&lines, "unknown").is_err());
    // Replicate a constant, flat prediction for the synthetic oblique views.
    for view in doc["views"].as_array().unwrap().iter().skip(1) {
        let d = parent.join(view["id"].as_str().unwrap());
        fs::copy(frame.join("neural.png"), d.join("neural.png")).unwrap();
        fs::write(d.join("alignment.json"),json!({"frame":view["frame"],"raw_min":0,"raw_max":1,"fit":{"scale":0.4,"usable":true}}).to_string()).unwrap();
    }
    let profiles = tmp.join("profiles");
    use vre::components::volume::interpret;
    let summary = interpret(&parent, &newer, &lines, &profiles, &cancel).unwrap();
    assert_eq!(summary["candidates"], result["candidates"]);
    assert_eq!(summary["raised"], 0);
    assert_eq!(summary["grooves"], 0);
    assert!(interpret(&parent, &newer, &profiles, &tmp.join("again"), &cancel).is_err());
    assert!(!tmp.join("again").exists());
    fs::write(lines.join("features.json"), b"[] ").unwrap();
    assert!(interpret(&parent, &newer, &lines, &tmp.join("tampered"), &cancel).is_err());
    assert!(
        feature(&lines, "ridge-0001")
            .unwrap_err()
            .to_string()
            .contains("hash")
    );
    let art = run(&plan).unwrap();
    assert_eq!(art["art"]["lost_supported_rays"], 0);
    assert_eq!(art["operation"], "sculpt.v1");
    assert_eq!(inspect(&output).unwrap()["art"]["strokes"]["count"], 1);
    let query = point(&output, 0, 80, 80).unwrap();
    assert_eq!(query["art"]["guide"], "line");
    assert!(query["art"]["scene_lift_px"].as_f64().unwrap() > 0.5);
    assert!(run(&plan).is_err());
    use vre::components::volume::{Filigree, Wire, detail, filigree};
    let mut lace = Filigree {
        asset: cfg.name.clone(),
        source_sha256: doc["source"]["sha256"].as_str().unwrap().into(),
        wires: vec![],
        rims: vec![],
        weave: false,
    };
    let layer = tmp.join("filigree");
    let draw = |job: &Filigree| filigree(&parent, &output, job, &layer, &cancel);
    let empty = filigree(&parent, &output, &lace, &tmp.join("gaps"), &cancel).unwrap();
    assert_eq!(empty["triangles"], 0);
    assert!(!tmp.join("gaps/model.glb").exists());
    lace.wires.push(Wire {
        guide: "line".into(),
        closed: true,
        radius_px: 1.,
        lift_px: 1.,
    });
    assert!(draw(&lace).is_err());
    assert!(!layer.exists());
    lace.wires[0].closed = false;
    let summary = draw(&lace).unwrap();
    assert_eq!(inspect(&layer).unwrap(), summary);
    assert!(draw(&lace).is_err());
    let strand = detail(&layer, "wire-line").unwrap();
    assert_eq!(strand["detail"]["topology"]["irregular_edges"], 0);
    assert!(detail(&layer, "absent").is_err());
    use vre::components::volume::fit::{Fit, fit};
    let mut limits = Fit {
        asset: cfg.name.clone(),
        clearance_px: 0.2,
        slope: 0.2,
        max_lift_px: 24.,
        max_gap_p90_px: 10.,
    };
    let fitted = tmp.join("fitted");
    let summary = fit(&output, &layer, &limits, &fitted, &cancel).unwrap();
    assert_eq!(summary["operation"], "fit.v1");
    assert_eq!(summary["assembled_parts"], 3);
    assert!(summary["fit"][0]["min_gap_px"].as_f64().unwrap() >= 0.198);
    assert_eq!(inspect(&fitted).unwrap(), summary);
    let fit_detail = detail(&fitted, "wire-line").unwrap();
    assert_eq!(
        fit_detail["detail"]["fit"]["shift_px"]
            .as_array()
            .unwrap()
            .len(),
        strand["detail"]["knots"].as_array().unwrap().len()
    );
    assert!(fit(&output, &fitted, &limits, &tmp.join("refit"), &cancel).is_err());
    limits.clearance_px = 2.;
    limits.max_lift_px = 0.1;
    assert!(fit(&output, &layer, &limits, &tmp.join("tight"), &cancel).is_err());
    assert!(!tmp.join("tight").exists());
    fs::write(fitted.join("assembled.glb"), b"tamper").unwrap();
    assert!(inspect(&fitted).is_err());
    fs::write(layer.join("parts/wire-line.ply"), b"tamper").unwrap();
    assert!(inspect(&layer).is_err());
    assert!(detail(&layer, "wire-line").is_err());
    let control = tmp.join("control");
    use vre::components::volume::{overlap, piece};
    let stats = overlap(&output, &control, &cancel).unwrap();
    assert_eq!(stats["pair_count"], 1);
    let badge = piece(&control, "badge").unwrap();
    assert_eq!(badge["piece"]["node"], 1);
    assert!(badge["piece"]["volume"].as_f64().unwrap() > 0.);
    assert!(piece(&control, "unknown").is_err());
    assert!(overlap(&output, &control, &cancel).is_err());
    fs::write(output.join("parts/badge.ply"), b"tamper").unwrap();
    assert!(inspect(&output).is_err());
    assert!(overlap(&output, &tmp.join("broken"), &cancel).is_err());
    fs::remove_dir_all(&output).unwrap();
    // Legacy settings remain optional. Enabling the post-sculpt pass must
    // preserve both the support geometry and the semantic node identities.
    assert!(art["art"]["contact"]["parts"][0].get("seat").is_none());
    plan.seat_px = Some(1.1);
    assert!(run(&plan).is_err());
    assert!(!output.exists());
    plan.seat_px = Some(0.75);
    let fitted = run(&plan).unwrap();
    let seat = &fitted["art"]["contact"]["parts"][0]["seat"];
    assert_eq!(fitted["parts"], art["parts"]);
    assert_eq!(fitted["profile"], art["profile"]);
    assert!(seat["before"]["paired"].as_u64().unwrap() >= 16);
    assert!(
        seat["after"]["penetration_px"].as_f64().unwrap()
            <= seat["before"]["penetration_px"].as_f64().unwrap()
    );
    assert!(seat["max_px"].as_f64().unwrap() <= 0.751);
    assert_eq!(
        inspect(&output).unwrap()["art"]["contact"]["parts"][0]["seat"]["applied"],
        seat["applied"]
    );
    fs::remove_dir_all(&output).unwrap();
    plan.strokes[0].lift_px = -0.5;
    let cut = run(&plan).unwrap();
    assert!(cut["art"]["ornaments"]["engraved"].as_u64().unwrap() > 0);
    assert!(
        point(&output, 0, 80, 80).unwrap()["art"]["scene_lift_px"]
            .as_f64()
            .unwrap()
            < -0.1
    );
    fs::remove_dir_all(&output).unwrap();
    plan.strokes[0].lift_px = -0.7;
    assert!(run(&plan).is_err());
    plan.strokes[0].lift_px = 100.;
    assert!(run(&plan).is_err());
    assert!(!output.exists());
    fs::write(vol.join("layers.bin"), b"tamper").unwrap();
    assert!(inspect(&vol).is_err());
    fs::remove_dir_all(&vol).unwrap();
    op.part = "badge".to_owned();
    assert!(create(&op).is_err());
    assert!(!vol.exists());
    fs::write(newer.join("changes.png"), b"tamper").unwrap();
    assert!(inspect(&newer).is_err());
    fs::write(out.join("part.png"), b"tamper").unwrap();
    assert!(inspect(&out).is_err());
    fs::remove_dir_all(tmp).unwrap();
}
