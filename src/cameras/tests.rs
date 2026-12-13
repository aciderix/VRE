use super::*;

/// The exact bounds of a box with these sides seen from (yaw, pitch) at
/// `scale` pixels per unit, centred at `centre`.
fn seen(
    id: &str,
    group: &str,
    yaw: f64,
    pitch: f64,
    sides: [f64; 3],
    scale: f64,
    centre: [f64; 2],
) -> Observation {
    let mut o = Observation {
        id: id.into(),
        group: group.into(),
        yaw_deg: yaw,
        pitch_deg: pitch,
        bounds_px: [0.; 4],
    };
    let (right, up) = o.weights();
    let (w, h) = (scale * dot(right, sides) / 2., scale * dot(up, sides) / 2.);
    o.bounds_px = [centre[0] - w, centre[1] - h, centre[0] + w, centre[1] + h];
    o
}

const SIDES: [f64; 3] = [1.0, 0.6, 0.4];

fn sheet() -> Vec<Observation> {
    [
        ("front", 0.0, 0.0),
        ("rear", 180.0, 0.0),
        ("right", 90.0, 0.0),
        ("left", -90.0, 0.0),
        ("top", 0.0, 90.0),
        ("base", 0.0, -90.0),
        ("three_quarter", 35.0, 25.0),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(id, yaw, pitch))| {
        seen(
            id,
            "sheet",
            yaw,
            pitch,
            SIDES,
            200.,
            [300. * i as f64, 150.],
        )
    })
    .collect()
}

#[test]
fn sides_and_scale_are_recovered_from_any_set_of_orientations() {
    let solution = solve(&sheet(), 0.03).unwrap();
    for (got, want) in solution.sides.iter().zip(SIDES) {
        assert!((got.unwrap() - want).abs() < 1e-9, "{:?}", solution.sides);
    }
    assert!((solution.scales[0].1 - 200.).abs() < 1e-6);
    assert!(solution.inconsistent.is_empty());
    assert!(solution.rms_px < 1e-6);
    // Each view keeps its own centre.
    assert_eq!(solution.views[2]["centre_px"], json!([600.0, 150.0]));
    let report = report(&solution);
    assert_eq!(report["subject"]["unobserved"], json!([]));
}

#[test]
fn a_mislabelled_view_is_reported_and_unseen_sides_stay_open() {
    let mut views = sheet();
    // The right side is labelled as a front view.
    views[2].yaw_deg = 0.0;
    let solution = solve(&views, 0.03).unwrap();
    assert!(
        solution.inconsistent.contains(&"right".to_string()),
        "{:?}",
        solution.inconsistent
    );
    // Front views alone never see the depth.
    let flat = vec![
        seen("front", "sheet", 0.0, 0.0, SIDES, 200., [0., 0.]),
        seen("rear", "sheet", 180.0, 0.0, SIDES, 200., [0., 0.]),
    ];
    let solution = solve(&flat, 0.03).unwrap();
    assert_eq!(solution.sides[2], None);
    assert!((solution.sides[1].unwrap() - 0.6).abs() < 1e-9);
    assert_eq!(report(&solution)["subject"]["unobserved"], json!(["depth"]));
    assert_eq!(
        solve(&flat[..1], 0.03).unwrap_err().code,
        vre_core::ErrorCode::Precondition
    );
}

#[test]
fn views_drawn_at_different_scales_need_their_own() {
    let views = vec![
        seen("front", "a", 0.0, 0.0, SIDES, 200., [0., 0.]),
        seen("right", "b", 90.0, 0.0, SIDES, 120., [0., 0.]),
        seen("top", "c", 0.0, 90.0, SIDES, 300., [0., 0.]),
    ];
    let own = solve(&views, 0.03).unwrap();
    assert!(own.inconsistent.is_empty());
    let mut shared = views.clone();
    for v in &mut shared {
        v.group = "sheet".into();
    }
    let forced = solve(&shared, 0.03).unwrap();
    assert!(!forced.inconsistent.is_empty());
}

#[test]
fn shared_point_predicts_other_views_and_exposes_a_bad_pick() {
    let solution = solve(&sheet(), 0.03).unwrap();
    let expected = [0.35, -0.2, 0.12];
    let mut picks: std::collections::BTreeMap<_, _> = solution
        .cameras
        .iter()
        .filter(|c| matches!(c.id.as_str(), "front" | "right" | "three_quarter"))
        .map(|c| (c.id.clone(), c.project(expected)))
        .collect();
    let mut out = report(&solution);
    track::check(&solution, &picks, &mut out).unwrap();
    let actual: [f64; 3] = serde_json::from_value(out["track"]["point_relative"].clone()).unwrap();
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 1e-8)
    );
    assert!(out["track"]["rms_px"].as_f64().unwrap() < 1e-6);
    let top = &out["views"][4]["track"];
    assert_eq!(top["error_px"], Value::Null);
    assert!((top["predicted_px"][1].as_f64().unwrap() - 174.).abs() < 1e-6);
    picks.get_mut("front").unwrap()[1] += 32.;
    track::check(&solution, &picks, &mut out).unwrap();
    assert!(out["track"]["max_error_px"].as_f64().unwrap() > 15.);
    assert_eq!(out["track"]["worst_view"], "front");
}
