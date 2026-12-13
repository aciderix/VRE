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
