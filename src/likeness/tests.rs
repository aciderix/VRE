use super::*;
use crate::render::{Camera, Mode, render};
use crate::views::Raster;
use vre_core::{ErrorCode, Project};

const SIZE: u32 = 160;
/// Pixels per metre in the reference renders: 160 px over 1.2 m.
const K: f64 = SIZE as f64 / 1.2;
const VIEWS: [(&str, f32, f32); 6] = [
    ("front", 0., 0.),
    ("rear", 180., 0.),
    ("right", 90., 0.),
    ("left", -90., 0.),
    ("top", 0., 90.),
    ("base", 0., -90.),
];

/// Where the probe's movable details sit.
#[derive(Clone, Copy)]
struct Probe {
    /// The badge group: a dark disc with a brass pin, on the front.
    badge: [f64; 3],
    /// Height factor of the brass bar on the right side.
    bar_height: f64,
    /// The tab's position along its rotated parent's local X, on the left.
    tab_x: f64,
}

const TRUE: Probe = Probe {
    badge: [0.1, 0.05, 0.25],
    bar_height: 1.0,
    tab_x: 0.0,
};

/// A pale box with a badge on its front, a bar on its right side, a tab on
/// its left side under a turned parent, and a knob on top.
fn model(p: Probe) -> Project {
    Project::new(serde_json::from_value(json!({
        "version": 1, "id": "probe", "name": "Probe", "brief": "",
        "materials": {
            "pale": {"color": [0.85, 0.85, 0.82], "metallic": 0.1, "roughness": 0.5, "grain": 0.0},
            "dark": {"color": [0.1, 0.11, 0.13], "metallic": 0.2, "roughness": 0.4, "grain": 0.0},
            "brass": {"color": [0.85, 0.55, 0.15], "metallic": 0.6, "roughness": 0.3, "grain": 0.0}
        },
        "parts": [
            {"id": "body", "name": "Body", "material": "pale", "position": [0, 0, -0.25],
             "shape": {"kind": "extrude", "depth": 0.5, "profile": [[-0.4, -0.3], [0.4, -0.3], [0.4, 0.3], [-0.4, 0.3]]}},
            {"id": "badge", "name": "Badge", "position": p.badge},
            {"id": "disc", "name": "Disc", "parent": "badge", "material": "dark",
             "shape": {"kind": "lathe", "segments": 48, "profile": [[0, 0], [0.12, 0], [0.12, 0.04], [0, 0.04]]}},
            {"id": "pin", "name": "Pin", "parent": "badge", "material": "brass", "position": [0, 0, 0.04],
             "shape": {"kind": "lathe", "segments": 32, "profile": [[0, 0], [0.045, 0], [0.045, 0.04], [0, 0.04]]}},
            {"id": "bar", "name": "Bar", "material": "brass", "position": [0.4, -0.1, -0.15], "scale": [1, p.bar_height, 1],
             "shape": {"kind": "extrude", "depth": 0.3, "profile": [[0, -0.04], [0.05, -0.04], [0.05, 0.04], [0, 0.04]]}},
            {"id": "flank", "name": "Flank", "position": [-0.4, 0.1, 0], "rotation": [0, -90, 0]},
            {"id": "tab", "name": "Tab", "parent": "flank", "material": "brass", "position": [p.tab_x, 0, 0],
             "shape": {"kind": "extrude", "depth": 0.04, "profile": [[-0.08, -0.04], [0.08, -0.04], [0.08, 0.04], [-0.08, 0.04]]}},
            {"id": "knob", "name": "Knob", "material": "dark", "position": [-0.15, 0.3, 0.05], "rotation": [-90, 0, 0],
             "shape": {"kind": "lathe", "segments": 32, "profile": [[0, 0], [0.07, 0], [0.07, 0.05], [0, 0.05]]}}
        ]
    }))
    .unwrap())
    .unwrap()
}

/// Render the six views side by side on one sheet and approve the outlines
/// that view_mask's segmentation finds.
fn references(scene: &Scene) -> (Workspace, BTreeMap<String, Raster>) {
    let n = VIEWS.len() as u32;
    let width = SIZE * n;
    let mut rgba = vec![[0u8; 4]; (width * SIZE) as usize];
    for (i, &(_, yaw, pitch)) in VIEWS.iter().enumerate() {
        let camera = Camera {
            width: SIZE,
            height: SIZE,
            yaw,
            pitch,
            target: Some([0., 0., 0.]),
            span: Some(1.2),
            mode: Mode::Beauty,
            transparent: true,
            ..Camera::default()
        };
        // A product sheet: the subject on a pale backdrop.
        let frame = render(scene, &camera).unwrap();
        for (k, p) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (k as u32 % SIZE, k as u32 / SIZE);
            let a = f64::from(p[3]) / 255.;
            let pixel = std::array::from_fn(|c| {
                if c == 3 {
                    255
                } else {
                    (f64::from(p[c]) * a + 244. * (1. - a)).round() as u8
                }
            });
            rgba[(y * width + i as u32 * SIZE + x) as usize] = pixel;
        }
    }
    let raster = Raster {
        width,
        height: SIZE,
        rgba,
    };
    let mut ws = Workspace::new("probe").unwrap();
    ws.sources.push(
        serde_json::from_value(
            json!({"id": "sheet", "file": "sheet.png", "sha256": "0".repeat(64),
            "size_px": [width, SIZE], "kind": "sheet"}),
        )
        .unwrap(),
    );
    for (i, &(id, yaw, pitch)) in VIEWS.iter().enumerate() {
        let window = [i as u32 * SIZE, 0, (i as u32 + 1) * SIZE, SIZE];
        let (data, ..) = crate::vision::report(&raster, window, &Default::default()).unwrap();
        ws.views.push(
            serde_json::from_value(
                json!({"id": id, "source": "sheet", "window_px": window, "role": "fit",
                "camera": {"yaw_deg": yaw, "pitch_deg": pitch}, "silhouette": data["silhouette"]}),
            )
            .unwrap(),
        );
    }
    (ws, BTreeMap::from([("sheet".to_string(), raster)]))
}

fn request(args: Value) -> Request {
    serde_json::from_value(args).unwrap()
}

fn part<'a>(data: &'a Value, id: &str) -> &'a Value {
    data["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("{id} not measured: {:#}", data["parts"]))
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

#[test]
fn a_model_agrees_with_its_own_renders_and_locates_a_moved_part() {
    let original = model(TRUE);
    let (mut ws, rasters) = references(&original.scene().unwrap());
    // The disc's centre, marked where the reference shows it.
    let centre = [0.1, 0.05, 0.27];
    let marks = [
        ("front", [80. + centre[0] * K, 80. - centre[1] * K]),
        (
            "top",
            [4. * 160. + 80. + centre[0] * K, 80. + centre[2] * K],
        ),
    ];
    for (id, px) in marks {
        let view = ws.views.iter_mut().find(|v| v.id == id).unwrap();
        view.landmarks.insert("disc_centre".into(), px);
    }
    let args = json!({"detail": "full", "anchors": {"disc_centre": "disc"}});
    let (data, png) = report(
        &original,
        &ws,
        &rasters,
        &request(args.clone()),
        &Control::new(),
    )
    .unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    if let Ok(dir) = std::env::var("VRE_DEBUG_DIR") {
        std::fs::write(format!("{dir}/self.png"), &png).unwrap();
    }
    let score = &data["score"];
    eprintln!("self: {score}");
    assert!(number(&score["iou"]) >= 0.97, "{score}");
    assert!(number(&score["outline_rms_px"]) <= 0.8, "{score}");
    assert!(number(&score["edge_f"]) >= 0.85, "{score}");
    for p in data["parts"].as_array().unwrap() {
        assert!(number(&p["offset_px"]) <= 1.0, "{p}");
    }
    for id in ["body", "disc", "bar", "tab"] {
        assert!(number(&part(&data, id)["views"]) >= 2.0, "{id}");
    }
    assert!(number(&data["anchors"][0]["max_error_px"]) <= 1.5);
    assert!(data["proposal"]["edit"].is_null(), "{}", data["proposal"]);

    // Move the badge 3 cm right and 2 cm down in the model only.
    let mut moved = model(Probe {
        badge: [0.13, 0.03, 0.25],
        ..TRUE
    });
    let (data, _) = report(
        &moved,
        &ws,
        &rasters,
        &request(args.clone()),
        &Control::new(),
    )
    .unwrap();
    let disc = part(&data, "disc");
    eprintln!("moved disc: {disc}");
    for (got, want) in disc["move_m"]
        .as_array()
        .unwrap()
        .iter()
        .zip([-0.03, 0.02, 0.0])
    {
        assert!((number(got) - want).abs() <= 0.006, "{disc}");
    }
    assert_eq!(disc["confirmed"], true, "{disc}");
    let anchor = &data["anchors"][0];
    for (got, want) in anchor["move_m"]
        .as_array()
        .unwrap()
        .iter()
        .zip([-0.03, 0.02, 0.0])
    {
        assert!((number(got) - want).abs() <= 0.006, "{anchor}");
    }
    let body = part(&data, "body");
    for axis in body["move_m"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(Value::as_f64)
    {
        assert!(axis.abs() <= 0.004, "{body}");
    }
    // Disc and pin agree, so the proposal moves their group back.
    let proposal = &data["proposal"];
    eprintln!("proposal: {}", proposal["moves"]);
    let first = &proposal["moves"][0];
    assert_eq!(first["node"], "badge", "{proposal}");
    assert_eq!(first["group"], true);
    for (got, want) in first["local_move_m"]
        .as_array()
        .unwrap()
        .iter()
        .zip([-0.03, 0.02, 0.0])
    {
        assert!((number(got) - want).abs() <= 0.006, "{first}");
    }
    // Measure the proposal before applying it, then apply it.
    let edit: Edit = serde_json::from_value(proposal["edit"].clone()).unwrap();
    let preview = report(
        &moved,
        &ws,
        &rasters,
        &request(json!({"preview": edit, "parts": ["disc", "pin"], "detail": "full"})),
        &Control::new(),
    )
    .unwrap()
    .0;
    assert_eq!(preview["preview"], true);
    assert!(preview["proposal"].is_null());
    edit.commit(&mut moved).unwrap();
    let (after, _) = report(&moved, &ws, &rasters, &request(args), &Control::new()).unwrap();
    eprintln!("after the proposal: {}", after["score"]);
    for id in ["disc", "pin"] {
        assert!(
            number(&part(&after, id)["offset_px"]) <= 1.0,
            "{}",
            part(&after, id)
        );
        assert!(
            number(&part(&preview, id)["offset_px"]) <= 1.0,
            "{}",
            part(&preview, id)
        );
    }
    assert!(number(&after["score"]["iou"]) >= 0.97);
}

#[test]
fn a_move_under_a_turned_parent_is_proposed_in_its_axes() {
    let (ws, rasters) = references(&model(TRUE).scene().unwrap());
    // The flank turns -90 degrees about Y, so its X runs along world Z.
    let shifted = model(Probe {
        tab_x: 0.04,
        ..TRUE
    });
    let (data, _) = report(
        &shifted,
        &ws,
        &rasters,
        &request(json!({"parts": ["tab"], "detail": "full"})),
        &Control::new(),
    )
    .unwrap();
    let tab = part(&data, "tab");
    eprintln!("shifted tab: {tab}");
    let world = tab["move_m"].as_array().unwrap();
    assert!((number(&world[2]) + 0.04).abs() <= 0.006, "{tab}");
    let first = &data["proposal"]["moves"][0];
    assert_eq!(first["node"], "tab", "{}", data["proposal"]);
    let local: Vec<f64> = first["local_move_m"]
        .as_array()
        .unwrap()
        .iter()
        .map(number)
        .collect();
    assert!(
        (local[0] + 0.04).abs() <= 0.006 && local[1].abs() <= 0.006 && local[2].abs() <= 0.006,
        "{first}"
    );
}

#[test]
fn a_taller_part_reports_the_size_that_matches() {
    let (ws, rasters) = references(&model(TRUE).scene().unwrap());
    let taller = model(Probe {
        bar_height: 1.15,
        ..TRUE
    });
    let (data, _) = report(
        &taller,
        &ws,
        &rasters,
        &request(json!({"parts": ["bar"], "detail": "full"})),
        &Control::new(),
    )
    .unwrap();
    let bar = part(&data, "bar");
    eprintln!("taller bar: {bar}");
    let height = number(&bar["scale_by"][1]);
    assert!((height - 1. / 1.15).abs() <= 0.05, "{bar}");
    assert_eq!(data["parts"].as_array().unwrap().len(), 1);
}

#[test]
fn requests_are_checked_before_rendering() {
    let project = model(TRUE);
    let (mut ws, rasters) = references(&project.scene().unwrap());
    let run = |ws: &Workspace, args: Value| {
        report(&project, ws, &rasters, &request(args), &Control::new()).unwrap_err()
    };
    let e = run(&ws, json!({"tolerance_px": 9}));
    assert_eq!(
        (e.code, e.target.as_deref()),
        (ErrorCode::OutOfRange, Some("tolerance_px"))
    );
    let e = run(&ws, json!({"anchors": {"x": "absent"}}));
    assert_eq!(
        (e.code, e.target.as_deref()),
        (ErrorCode::NotFound, Some("absent"))
    );
    let e = run(&ws, json!({"parts": ["missing"]}));
    assert_eq!(e.code, ErrorCode::NotFound);
    let e = run(&ws, json!({"views": ["front"]}));
    assert_eq!(
        (e.code, e.target.as_deref()),
        (ErrorCode::Precondition, Some("views"))
    );
    ws.views[1].role = Role::Holdout;
    let e = run(&ws, json!({"views": ["front", "rear"]}));
    assert_eq!(
        (e.code, e.target.as_deref()),
        (ErrorCode::Precondition, Some("rear"))
    );
    ws.views[1].role = Role::Fit;
    ws.views[2].silhouette = None;
    let e = run(&ws, json!({"views": ["front", "right"]}));
    assert_eq!(
        (e.code, e.target.as_deref()),
        (ErrorCode::Precondition, Some("right"))
    );
    let cancelled = Control::new();
    cancelled.cancel();
    let e = report(&project, &ws, &rasters, &request(json!({})), &cancelled).unwrap_err();
    assert_eq!(e.code, ErrorCode::Cancelled);
}
