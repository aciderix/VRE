use super::*;
use vre_core::views::{ViewOrigin, Visibility};

/// A white sheet with filled boxes: `[left, top, right, bottom)` and a grey.
fn sheet(width: u32, height: u32, boxes: &[([u32; 4], u8)]) -> Raster {
    let mut rgba = vec![[255, 255, 255, 255]; (width * height) as usize];
    for &([l, t, r, b], grey) in boxes {
        for y in t..b {
            for x in l..r {
                rgba[(y * width + x) as usize] = [grey, grey.saturating_add(10), grey, 255];
            }
        }
    }
    Raster {
        width,
        height,
        rgba,
    }
}

fn defaults() -> Detect {
    Detect {
        source: "sheet".into(),
        tolerance: tolerance(),
        min_area_px: min_area(),
        merge_gap_px: merge_gap(),
        margin_px: margin(),
    }
}

fn png(raster: &Raster) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, raster.width, raster.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(raster.rgba.as_flattened()).unwrap();
    drop(writer);
    out
}

#[test]
fn panels_of_any_number_and_width_come_in_reading_order() {
    // Five panels of unequal widths above three, one of them with a detached
    // tassel and a soft shadow; two specks of dust.
    let mut boxes = vec![
        ([20, 30, 120, 230], 60),
        ([160, 40, 400, 220], 90),
        ([430, 30, 500, 230], 60),
        ([540, 35, 700, 225], 120),
        ([740, 30, 980, 230], 60),
        ([40, 330, 300, 600], 70),
        ([60, 610, 80, 640], 70),   // tassel 10 px below its panel
        ([45, 600, 300, 606], 225), // shadow, within tolerance? no: grey 225 is lighter
        ([380, 340, 560, 590], 100),
        ([700, 320, 960, 610], 80),
        ([600, 660, 603, 663], 0),
        ([1100, 20, 1102, 22], 0),
    ];
    boxes[7].1 = 200;
    let raster = sheet(1200, 700, &boxes);
    let (panels, specks) = detect(&raster, &defaults()).unwrap();
    assert_eq!(panels.len(), 8, "{panels:?}");
    assert_eq!(specks, 2);
    let order: Vec<(usize, usize)> = panels.iter().map(|p| (p.row, p.column)).collect();
    assert_eq!(
        order,
        [
            (0, 0),
            (0, 1),
            (0, 2),
            (0, 3),
            (0, 4),
            (1, 0),
            (1, 1),
            (1, 2)
        ]
    );
    // The tassel and shadow belong to their panel.
    assert_eq!(panels[5].object_px[3], 640);
    // Windows keep a margin but never reach a neighbour's object.
    for (i, a) in panels.iter().enumerate() {
        assert!(a.window_px[0] <= a.object_px[0] && a.window_px[2] >= a.object_px[2]);
        for b in &panels[i + 1..] {
            assert_eq!(vre_core::views::overlap(a.window_px, b.object_px), 0.0);
        }
    }
}

#[test]
fn a_missing_panel_leaves_a_gap_and_large_sheets_scale() {
    // A 3 × 2 grid without its middle-bottom panel.
    let cells: Vec<([u32; 4], u8)> = [(0, 0), (1, 0), (2, 0), (0, 1), (2, 1)]
        .iter()
        .map(|&(c, r)| {
            (
                [40 + c * 200, 40 + r * 200, 180 + c * 200, 180 + r * 200],
                80,
            )
        })
        .collect();
    let (panels, _) = detect(&sheet(640, 440, &cells), &defaults()).unwrap();
    assert_eq!(panels.len(), 5);
    assert_eq!((panels[4].row, panels[4].column), (1, 1));
    assert_eq!(panels[4].object_px[0], 440);
    // Thirty-two panels, four rows of eight.
    let many: Vec<([u32; 4], u8)> = (0..32)
        .map(|i| {
            let (c, r) = (i % 8, i / 8);
            ([10 + c * 60, 10 + r * 60, 50 + c * 60, 50 + r * 60], 50)
        })
        .collect();
    let (panels, _) = detect(&sheet(500, 260, &many), &defaults()).unwrap();
    assert_eq!(panels.len(), 32);
    assert_eq!((panels[31].row, panels[31].column), (3, 7));
}

#[test]
fn a_transparent_backdrop_uses_alpha_and_one_image_is_one_view() {
    let mut raster = sheet(300, 200, &[([50, 40, 250, 170], 255)]);
    for (i, px) in raster.rgba.iter_mut().enumerate() {
        let (x, y) = (i as u32 % 300, i as u32 / 300);
        if !(50..250).contains(&x) || !(40..170).contains(&y) {
            *px = [255, 255, 255, 0];
        }
    }
    let (panels, _) = detect(&raster, &defaults()).unwrap();
    assert_eq!(panels.len(), 1);
    assert_eq!(panels[0].object_px, [50, 40, 250, 170]);
    assert!(!panels[0].touches_border);
    let bad = Detect {
        min_area_px: 0,
        ..defaults()
    };
    assert_eq!(
        detect(&raster, &bad).unwrap_err().target.as_deref(),
        Some("min_area_px")
    );
}

fn view(id: &str, window_px: [u32; 4], role: Role) -> View {
    View {
        id: id.into(),
        source: "sheet".into(),
        window_px,
        role,
        orientation: Some(id.into()),
        camera: None,
        visibility: Visibility::Complete,
        landmarks: BTreeMap::new(),
        features: Vec::new(),
        origin: ViewOrigin::Detected,
        note: String::new(),
        silhouette: None,
    }
}

fn change(value: Value) -> Edit {
    serde_json::from_value(value).unwrap()
}

#[test]
fn an_agent_builds_corrects_and_checks_a_workspace() {
    let dir = std::env::temp_dir().join(format!("vre-views-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("subject.views.json");
    let _ = std::fs::remove_file(&path);
    let raster = sheet(
        640,
        300,
        &[
            ([30, 40, 190, 260], 70),
            ([240, 40, 400, 260], 90),
            ([450, 40, 610, 260], 110),
        ],
    );
    std::fs::write(dir.join("sheet.png"), png(&raster)).unwrap();
    let created = edit(
        &path,
        "test",
        &change(json!({"revision": 0, "label": "register the sheet",
            "changes": [{"op": "add_source", "id": "sheet", "file": "sheet.png", "kind": "sheet"}]})),
    )
    .unwrap();
    assert_eq!(created["revision"], 1);
    // Accept the proposals: three views, one held out.
    let proposed = propose(&path, &defaults()).unwrap();
    let windows: Vec<[u32; 4]> = proposed["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| serde_json::from_value(p["window_px"].clone()).unwrap())
        .collect();
    assert_eq!(windows.len(), 3);
    let mut front = view("front", windows[0], Role::Fit);
    front.landmarks.insert("hub".into(), [110.5, 150.25]);
    let puts = vec![
        json!({"op": "put_view", "view": front}),
        json!({"op": "put_view", "view": view("side", windows[1], Role::Fit)}),
        json!({"op": "put_view", "view": view("rear", windows[2], Role::Holdout)}),
    ];
    edit(
        &path,
        "test",
        &change(json!({"revision": 1, "label": "accept", "changes": puts})),
    )
    .unwrap();
    let listed = list(&path, &List::default()).unwrap();
    assert_eq!(
        listed["roles"],
        json!({"fit": 2, "holdout": 1, "unused": 0})
    );
    assert_eq!(listed["sources"][0]["bytes"], "verified");

    // Correct a crop; the journal keeps the previous window.
    let mut tighter = view("side", [236, 30, 404, 270], Role::Fit);
    tighter.origin = ViewOrigin::Agent;
    edit(
        &path,
        "test",
        &change(json!({"revision": 2, "label": "tighter side",
        "changes": [{"op": "put_view", "view": tighter}]})),
    )
    .unwrap();
    let saved = load(&path).unwrap();
    assert_eq!(
        saved.journal.last().unwrap()["replaced"][0]["window_px"],
        json!(windows[1])
    );

    // A removed view shows as an object without a view.
    edit(
        &path,
        "test",
        &change(json!({"revision": 3, "label": "drop rear",
        "changes": [{"op": "remove_view", "id": "rear"}]})),
    )
    .unwrap();
    let again = propose(&path, &defaults()).unwrap();
    assert_eq!(again["proposals"][2]["view"], Value::Null);
    assert_eq!(again["proposals"][0]["view"], "front");

    // Refusals leave the file as it was.
    let before = std::fs::read(&path).unwrap();
    let duplicate = edit(
        &path,
        "test",
        &change(json!({"revision": 4, "label": "twice",
        "changes": [{"op": "put_view", "view": view("front_again", windows[0], Role::Fit)}]})),
    )
    .unwrap_err();
    assert_eq!(duplicate.code, ErrorCode::AlreadyExists);
    let empty = edit(
        &path,
        "test",
        &change(json!({"revision": 4, "label": "empty",
        "changes": [{"op": "put_view", "view": view("gap", [195, 10, 235, 290], Role::Fit)}]})),
    )
    .unwrap_err();
    assert_eq!(
        (empty.code, empty.target.as_deref()),
        (ErrorCode::Precondition, Some("gap"))
    );
    let escape = edit(&path, "test", &change(json!({"revision": 4, "label": "escape",
        "changes": [{"op": "add_source", "id": "other", "file": "../sheet.png", "kind": "image"}]})))
    .unwrap_err();
    assert_eq!(escape.code, ErrorCode::InvalidInput);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // The measured outline can be approved and stored on the view.
    let (measured, overlay) = mask(
        &path,
        &MaskRequest {
            view: "front".into(),
            settings: crate::vision::Settings::default(),
            max_px: 128,
        },
    )
    .unwrap();
    assert_eq!(measured["mask"]["parts"], 1);
    assert_eq!(measured["mask"]["bounds_px"], json!([30, 40, 190, 260]));
    assert_eq!(decode(&overlay).unwrap().height, 128);
    let mut approved = load(&path).unwrap().view("front").unwrap().clone();
    approved.silhouette = Some(serde_json::from_value(measured["silhouette"].clone()).unwrap());
    edit(
        &path,
        "test",
        &change(json!({"revision": 4, "label": "approve the outline",
        "changes": [{"op": "put_view", "view": approved}]})),
    )
    .unwrap();
    let outline = load(&path)
        .unwrap()
        .view("front")
        .unwrap()
        .silhouette
        .clone()
        .unwrap();
    assert_eq!(outline.outer.len(), 1);
    assert_eq!(outline.outer[0].len(), 4);

    // The crop maps its landmark back to the source.
    let (data, image) = crop(
        &path,
        &Crop {
            view: "front".into(),
            max_px: 64,
            landmarks: true,
        },
    )
    .unwrap();
    let scale = data["scale"].as_f64().unwrap();
    let mark: [f64; 2] = serde_json::from_value(data["landmarks_image_px"]["hub"].clone()).unwrap();
    let front = load(&path).unwrap().view("front").unwrap().clone();
    let back = front.to_source(mark, scale);
    assert!((back[0] - 110.5).abs() < 1e-9 && (back[1] - 150.25).abs() < 1e-9);
    let decoded = decode(&image).unwrap();
    assert_eq!(decoded.width.max(decoded.height), 64);

    // Changed bytes are caught before their pixels are used.
    let mut altered = raster;
    altered.rgba[0] = [0, 0, 0, 255];
    std::fs::write(dir.join("sheet.png"), png(&altered)).unwrap();
    let error = propose(&path, &defaults()).unwrap_err();
    assert_eq!(
        (error.code, error.target.as_deref()),
        (ErrorCode::Integrity, Some("sheet"))
    );
    assert_eq!(
        list(&path, &List::default()).unwrap()["sources"][0]["bytes"],
        "changed"
    );
}

#[test]
fn the_cube_sheet_yields_its_eight_views_in_reading_order() {
    let path = Path::new("references/cube/views.json");
    let report = propose(
        path,
        &Detect {
            source: "sheet".into(),
            ..defaults()
        },
    )
    .unwrap();
    let proposals = report["proposals"].as_array().unwrap();
    let rows: Vec<u64> = proposals
        .iter()
        .map(|p| p["row"].as_u64().unwrap())
        .collect();
    assert_eq!(rows, [0, 0, 0, 0, 1, 1, 1, 1]);
    let named: Vec<&str> = proposals
        .iter()
        .map(|p| p["view"].as_str().unwrap())
        .collect();
    assert_eq!(
        named,
        [
            "front",
            "rear",
            "side_a",
            "side_b",
            "top",
            "base",
            "front_oblique",
            "rear_oblique"
        ]
    );
    assert_eq!(report["views_without_object"], json!([]));
}

#[test]
fn the_cube_sheet_is_consistent_only_with_a_scale_per_view() {
    let path = Path::new("references/cube/views.json");
    let fit = |scale: &str| {
        let request = serde_json::from_value(json!({"scale": scale})).unwrap();
        fit_cameras(path, &request).unwrap()
    };
    // One edge of the cube measures 297 to 333 pixels across the panels.
    let shared = fit("source");
    assert_eq!(shared["inconsistent"], json!(["front", "rear", "base"]));
    let own = fit("view");
    assert_eq!(own["inconsistent"], json!([]));
    let subject = &own["subject"];
    for (side, want) in [("width", 0.953), ("height", 1.0), ("depth", 0.933)] {
        let got = subject[side].as_f64().unwrap();
        assert!((got - want).abs() < 0.005, "{side}: {got}");
    }
}

#[test]
fn a_track_cannot_use_another_panel_or_infer_depth_from_opposite_sides() {
    let path = Path::new("references/cube/views.json");
    for (track, target) in [
        (
            json!({"front":[192,311],"front_oblique":[810,790]}),
            "front_oblique",
        ),
        (json!({"front":[192,311],"rear":[192,311]}), "rear"),
        (json!({"side_a":[909,322],"side_b":[1256,322]}), "track_px"),
    ] {
        let request = serde_json::from_value(json!({"scale":"view","track_px":track})).unwrap();
        assert_eq!(
            fit_cameras(path, &request).unwrap_err().target.as_deref(),
            Some(target)
        );
    }
}

#[test]
fn blueprint_draws_before_a_project_and_preserves_uncertainty() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use vre_core::views::CameraHint;
    let dir = std::env::temp_dir().join(format!("vre-blueprint-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("views.json");
    let bytes = png(&sheet(96, 32, &[([0, 8, 96, 16], 30)]));
    std::fs::write(dir.join("sheet.png"), &bytes).unwrap();
    let mut ws = Workspace::new("reference").unwrap();
    ws.sources.push(Source {
        id: "sheet".into(),
        file: "sheet.png".into(),
        sha256: crate::reference::sha256(&bytes),
        size_px: [96, 32],
        kind: SourceKind::Sheet,
        rights: String::new(),
        origin: String::new(),
    });
    for (name, x, yaw, role) in [
        ("front", 0, 0., Role::Fit),
        ("side", 32, -90., Role::Fit),
        ("check", 64, 45., Role::Holdout),
    ] {
        let mut v = view(name, [x, 0, x + 32, 32], role);
        v.camera = Some(CameraHint {
            yaw_deg: yaw,
            pitch_deg: 0.,
        });
        ws.views.push(v);
    }
    let record = serde_json::to_vec(&ws).unwrap();
    std::fs::write(&path, &record).unwrap();
    let run = |request: Value| call(Some(&path), "test", "blueprint", request);
    let front =
        json!({"view":"front","origin_px":[16,16],"px_per_m":1000,"rows_px":[[[12,10],[20,10]]]});
    let side =
        json!({"view":"side","origin_px":[48,16],"px_per_m":500,"rows_px":[[[50,13],[52,13]]]});
    let single = json!({"part":"study","drawings":[front],"detail":"full","radius_m":0.001});
    let (a, img) = run(single.clone()).unwrap();
    assert_eq!(a["status"], "unknown_depth");
    assert_eq!(decode(&img[0]).unwrap().width, 320);
    assert!(a.get("document").is_none());
    assert!(a["samples"][0]["point_m"].is_null());
    assert_eq!(a["samples"][0]["observations"][0]["ray_direction"][2], 1.);
    let mut plane = single.clone();
    plane["plane_m"] = json!(0.02);
    plane["snap_px"] = json!(3);
    let b = run(plane).unwrap().0;
    assert_eq!(b["depth"], "assumed_plane");
    assert_eq!(b["samples"][0]["point_m"][2], 0.02);
    assert_eq!(b["samples"][0]["observations"][0]["mark_px"][1], 8.);
    assert_eq!(b["document"]["parts"][0]["shape"]["kind"], "sweep");
    let mut pair = json!({"part":"drawing","drawings":[front,side],"detail":"full","tolerance_px":0.2,"radius_m":0.001});
    let c = run(pair.clone()).unwrap().0;
    for (value, expected) in c["samples"][0]["point_m"]
        .as_array()
        .unwrap()
        .iter()
        .zip([-0.004, 0.006, 0.004])
    {
        assert!((value.as_f64().unwrap() - expected).abs() < 1e-10);
    }
    assert_eq!(c["status"], "candidate");
    let map = json!({"view":"front","estimator":"test","weights_sha256":"0".repeat(64),
        "source_sha256":ws.sources[0].sha256,"window_px":[0,0,32,32],"workspace_sha256":crate::likeness::digest(&ws).unwrap(),
        "near_white_u8":STANDARD.encode([98;1024])});
    pair["drawings"][0]["depth"] = map;
    let with_depth = run(pair.clone()).unwrap().0;
    assert_eq!(with_depth["document"], c["document"]);
    assert_eq!(with_depth["samples"][1]["observations"][0]["near_u8"], 98);
    pair["drawings"][0]["depth"]["source_sha256"] = json!("0".repeat(64));
    assert!(run(pair.clone()).is_err());
    pair["drawings"][0] = front.clone();
    pair["drawings"][1]["rows_px"][0][0][1] = json!(18);
    let conflict = run(pair.clone()).unwrap().0;
    assert_eq!(conflict["status"], "conflict");
    assert_eq!(conflict["conflicts"], 1);
    assert!(conflict.get("document").is_none());
    pair["drawings"][1]["view"] = json!("check");
    assert_eq!(
        run(pair.clone()).unwrap_err().target.as_deref(),
        Some("check")
    );
    pair["drawings"][1] = front.clone();
    assert!(run(pair).is_err());
    let mut ribbon = single;
    ribbon["radius_m"] = Value::Null;
    ribbon["plane_m"] = json!(0);
    ribbon["ribbon"] = json!({"weights":[-1,0,0],"threshold":-142.5});
    let patch = run(ribbon.clone()).unwrap().0;
    assert_eq!(patch["document"]["parts"][0]["shape"]["kind"], "surface");
    assert_eq!(
        patch["samples"][0]["observations"][0]["mark_px"],
        json!([12.5, 8.0])
    );
    assert_eq!(
        patch["samples"][2]["observations"][0]["mark_px"],
        json!([12.5, 16.0])
    );
    ribbon["drawings"][0]["rows_px"][0][0][1] = json!(2);
    assert!(run(ribbon).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), record);
    std::fs::write(dir.join("sheet.png"), b"changed").unwrap();
    assert!(run(json!({"part":"drawing","drawings":[front]})).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
