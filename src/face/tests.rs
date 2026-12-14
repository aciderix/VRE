use super::*;

#[test]
fn rectification_inverts_the_projection_of_a_tilted_circle() {
    let plane = Plane {
        c: V::new(300., 200.),
        r0: 120.,
        q: 30f64.to_radians().cos(),
        phi: 20f64.to_radians(),
    };
    for i in 0..12 {
        let t = TAU * f64::from(i) / 12.;
        let x = V::new(t.cos(), t.sin()) * plane.r0;
        let back = plane.rectified(plane.image(x));
        assert!(back.distance(x) < 1e-9, "{back:?} {x:?}");
        // The projected circle has the ellipse's semi-axes.
        let r = plane.image(x) - plane.c;
        assert!(r.length() <= plane.r0 + 1e-9 && r.length() >= plane.r0 * plane.q - 1e-9);
    }
    assert!((plane.tilt().to_degrees() - 30.).abs() < 1e-9);
    assert!(plane.minor().x > 0.);
}

#[test]
fn a_repeated_pattern_gives_its_order_and_phase() {
    let tables = Tables::new();
    // Twelve bright spikes, the first at 10°, over three radii and channels.
    let row: Vec<f64> = (0..TURN)
        .map(|j| (12. * (TAU * j as f64 / TURN as f64 - 10f64.to_radians())).cos())
        .collect();
    let rows = vec![[row.clone(), row.clone(), row.clone()]; 3];
    let band = spectrum(&rows, &tables, 0.4, 0.46).unwrap();
    assert_eq!(band.order, 12);
    assert!(band.ratio > 1000.);
    assert!(
        (band.phase.to_degrees() - 10.).abs() < 0.5,
        "{}",
        band.phase.to_degrees()
    );
}

#[test]
fn narrow_spots_count_by_their_fundamental_not_a_harmonic() {
    // Eight narrow pulses: power at 8, 16 and 24 is nearly equal.
    let mut power = vec![1.; ORDERS + 1];
    power[8] = 95.;
    power[16] = 100.;
    power[24] = 90.;
    assert_eq!(fundamental(&power, 16), 8);
    // A lone strong order stays itself.
    let mut single = vec![1.; ORDERS + 1];
    single[16] = 100.;
    assert_eq!(fundamental(&single, 16), 16);
}

#[test]
fn a_silhouette_with_a_hole_fills_by_parity() {
    let outer = vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
    let hole = vec![[3., 3.], [7., 3.], [7., 7.], [3., 7.]];
    let mask = fill([&outer, &hole].into_iter(), V::ZERO, 10, 10);
    assert!(mask[0] && mask[9 * 10 + 9]);
    assert!(!mask[5 * 10 + 5]);
    assert_eq!(mask.iter().filter(|&&m| m).count(), 100 - 16);
}

/// Analytic inverse projection, independent of Plane::image. A coloured
/// circular rim at z=0 and a toothed plate with coloured studs at z=h.
/// The detector only sees the RGBA crop and approximate pixel seeds.
fn gauge(tilt_deg: f64, height: f64, teeth: usize, studs: usize) -> (Raster, View, Request) {
    let (sin, cos) = tilt_deg.to_radians().sin_cos();
    let radius = 160.;
    let dx = height * radius * sin;
    let mut rgba = vec![];
    for y in 0..400 {
        for x in 0..400 {
            let u = f64::from(x) + 0.5 - 200.;
            let v = f64::from(y) + 0.5 - 200.;
            let base = (u / cos).hypot(v);
            let x = (u - dx) / cos;
            let r = x.hypot(v) / radius;
            let t = x.atan2(-v);
            let spot = (0..studs).any(|i| {
                let a = TAU * i as f64 / studs as f64;
                (x - 0.31 * radius * a.sin()).hypot(v + 0.31 * radius * a.cos()) < 5.
            });
            rgba.push(if base > radius {
                [0, 0, 0, 0]
            } else if base > 0.85 * radius {
                [15, 95, 160, 255]
            } else if spot {
                [50, 242, 99, 255]
            } else if (0.45..0.68).contains(&r) && (t * teeth as f64).cos() > 0. {
                [249, 184, 40, 255]
            } else {
                [45, 42, 40, 255]
            });
        }
    }
    let view = serde_json::from_value(
        json!({"id":"dial","source":"s","window_px":[0,0,400,400],"role":"fit"}),
    )
    .unwrap();
    let request = serde_json::from_value(json!({"view":"dial","seed_px":[200.,52.],
        "centres_px":[[200.+dx+2.,199.]],"spot_px":[200.+dx,150.],"max_px":256}))
    .unwrap();
    (
        Raster {
            width: 400,
            height: 400,
            rgba,
        },
        view,
        request,
    )
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full analytic corpus runs in the release artwork job"
)]
fn recover_tilt_repeats_and_relative_height_from_pixels() {
    for (tilt, height, teeth, studs) in
        [(30., 0.22, 16, 8), (42., 0.12, 12, 6), (24., 0.16, 20, 10)]
    {
        let (r, v, q) = gauge(tilt, height, teeth, studs);
        let (data, _) = report(&r, &v, &q, &Control::new()).unwrap();
        assert!((data["plane"]["tilt_deg"].as_f64().unwrap() - tilt).abs() < 1.);
        assert!((data["plane"]["radius_px"].as_f64().unwrap() - 160.).abs() < 1.);
        assert!((data["centres"][0]["height_r0"].as_f64().unwrap() - height).abs() < 0.03);
        assert!(
            data["repeats"]
                .as_array()
                .unwrap()
                .iter()
                .any(|b| b["around"] == "centre 1" && b["order"] == teeth)
        );
        assert_eq!(data["spots"][0]["around"], "centre 1");
        assert_eq!(data["spots"][0]["order"], studs);
        assert_eq!(data["spots"][0]["seen"], studs);
    }
}

#[test]
fn invalid_face_evidence_is_refused() {
    let (r, mut v, mut q) = gauge(30., 0.22, 16, 8);
    v.role = Role::Holdout;
    assert_eq!(
        report(&r, &v, &q, &Control::new())
            .unwrap_err()
            .target
            .as_deref(),
        Some("dial")
    );
    v.role = Role::Fit;
    q.seed_px = [400., 150.];
    assert_eq!(
        report(&r, &v, &q, &Control::new())
            .unwrap_err()
            .target
            .as_deref(),
        Some("seed_px")
    );
}

#[test]
fn uniform_colour_is_not_a_ring_of_spots() {
    let (mut r, v, _) = gauge(30., 0.22, 16, 8);
    r.rgba.fill([100, 120, 155, 255]);
    let img = Image::new(&r, &v, &Control::new()).unwrap();
    let plane = Plane {
        c: V::splat(200.),
        r0: 160.,
        q: 1.,
        phi: 0.,
    };
    let result = spots(
        &img,
        &plane,
        &Tables::new(),
        V::new(200., 120.),
        16.,
        &[("face".into(), V::ZERO)],
    )
    .unwrap();
    assert_eq!(result, json!([]));
}

fn stability_gauge() -> (Raster, View, stability::Check) {
    let (r, v, q) = gauge(30., 0.22, 16, 8);
    // Marks on the inner enamel boundary. The first is displaced outward
    // and the rest alternate inward and outward by two pixels.
    let marks: Vec<_> = (0..24)
        .map(|i| {
            let t = TAU * f64::from(i) / 24.;
            let radius = if i % 2 == 0 { 138. } else { 134. };
            [
                200. + radius * 30f64.to_radians().cos() * t.cos(),
                200. + radius * t.sin(),
            ]
        })
        .collect();
    let check = serde_json::from_value(json!({
        "measurement":q,"tolerances":[14.,16.,18.],"rim_px":marks,
        "features":[{"id":"teeth","centre":1,"kind":"repeat","band_r0":[0.6,0.68]},
        {"id":"studs","centre":1,"kind":"spots","band_r0":[0.32,0.4]}]
    }))
    .unwrap();
    (r, v, check)
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full analytic corpus runs in the release artwork job"
)]
fn held_out_rim_predicts_known_plane_and_repeats() {
    let (r, v, q) = stability_gauge();
    let (data, _) = stability::report(&r, &v, &q, &Control::new()).unwrap();
    assert_eq!(data["plane"]["repeatable"], true, "{data}");
    for trial in data["trials"].as_array().unwrap() {
        assert!((trial["radius_px"].as_f64().unwrap() - 136.).abs() < 1.);
        assert!((trial["tilt_deg"].as_f64().unwrap() - 30.).abs() < 1.);
        assert!(trial["check"]["rms_px"].as_f64().unwrap() < 1.);
    }
    for (record, order) in data["records"].as_array().unwrap().iter().zip([16, 8]) {
        assert_eq!(record["repeatable"], true, "{record}");
        assert_eq!(record["observations"][0]["order"], order);
        assert_eq!(record["variation"]["height_repeatable"], true);
        for h in record["variation"]["abs_height_r0"].as_array().unwrap() {
            assert!((h.as_f64().unwrap() - 0.22 / 0.85).abs() < 0.03);
        }
    }
}

#[test]
fn check_face_refuses_unsafe_or_uninformative_requests() {
    let (mut r, mut v, mut q) = stability_gauge();
    for invalid in [
        vec![14., 16.],
        vec![14., 16., 16.],
        vec![12., 13., 14.],
        vec![14., 16., 65.],
    ] {
        q.tolerances = invalid;
        assert_eq!(
            q.validate(&v).unwrap_err().target.as_deref(),
            Some("tolerances")
        );
    }
    q.tolerances = vec![14., 16., 18.];
    q.features[1].id = "teeth".to_owned();
    assert!(q.validate(&v).is_err());
    q.features[1].id = "studs".to_owned();
    q.rim_px.as_mut().unwrap()[1] = [450., 450.];
    assert!(q.validate(&v).is_err());
    q.rim_px = None;
    v.role = Role::Holdout;
    assert_eq!(
        q.validate(&v).unwrap_err().code,
        vre_core::ErrorCode::Precondition
    );
    v.role = Role::Fit;
    let c = Control::new();
    c.cancel();
    assert_eq!(
        stability::report(&r, &v, &q, &c).unwrap_err().code,
        vre_core::ErrorCode::Cancelled
    );
    r.rgba.fill([0, 0, 0, 0]);
    let (data, _) = stability::report(&r, &v, &q, &Control::new()).unwrap();
    assert_eq!(data["plane"]["repeatable"], false);
    assert!(data["plane"]["tilt_deg"].is_null());
    assert_eq!(data["records"][0]["matched"], 0);
    assert_eq!(data["records"][0]["repeatable"], false);
}

/// A calibration dial rendered by VRE with known geometry: a bevelled case,
/// a textured enamel ring crossed by 48 brass ticks, a decoy blue ring, a
/// raised steel bezel and stone, 16 teeth, 8 studs and four occluding arms.
/// The enamel plane sits at z = 0.0135 m and its outer edge at 0.085 m.
fn hard_dial() -> vre_core::Project {
    let lathe =
        |profile: serde_json::Value| json!({"kind": "lathe", "segments": 128, "profile": profile});
    vre_core::Project::new(
        serde_json::from_value(json!({
            "version": 1, "id": "dial", "name": "Calibration dial", "brief": "",
            "materials": {
                "brass": {"color": [0.78, 0.58, 0.26], "metallic": 0.7, "roughness": 0.35, "grain": 0.4},
                "enamel": {"color": [0.06, 0.22, 0.38], "metallic": 0.05, "roughness": 0.45, "grain": 0.6},
                "enamel2": {"color": [0.08, 0.26, 0.42], "metallic": 0.05, "roughness": 0.5, "grain": 0.6},
                "steel": {"color": [0.72, 0.73, 0.76], "metallic": 0.8, "roughness": 0.3, "grain": 0.0},
                "stone": {"color": [0.1, 0.7, 0.68], "metallic": 0.0, "roughness": 0.15, "grain": 0.0}
            },
            "parts": [
                {"id": "case", "name": "Case", "material": "brass",
                 "shape": lathe(json!([[0, 0], [0.1, 0], [0.1, 0.007], [0.095, 0.012], [0, 0.012]]))},
                {"id": "enamel", "name": "Enamel", "material": "enamel",
                 "shape": lathe(json!([[0.07, 0.012], [0.085, 0.012], [0.085, 0.0135], [0.07, 0.0135]]))},
                {"id": "chapter", "name": "Decoy ring", "material": "enamel2",
                 "shape": lathe(json!([[0.05, 0.012], [0.058, 0.012], [0.058, 0.0128], [0.05, 0.0128]]))},
                {"id": "bezel", "name": "Bezel", "material": "steel",
                 "shape": lathe(json!([[0.028, 0.012], [0.04, 0.012], [0.04, 0.024], [0.036, 0.03], [0.032, 0.03], [0.028, 0.026]]))},
                {"id": "stone", "name": "Stone", "material": "stone", "position": [0, 0, 0.026],
                 "shape": {"kind": "gem", "radius": 0.026, "sides": 16, "depth": 0.012}},
                {"id": "teeth", "name": "Teeth", "material": "brass", "position": [0, 0, 0.014],
                 "shape": {"kind": "radial", "count": 16, "motif": {"kind": "extrude", "depth": 0.004,
                    "profile": [[-0.0045, 0.042], [0.0045, 0.042], [0, 0.062]]}}},
                {"id": "studs", "name": "Studs", "material": "stone", "position": [0, 0, 0.0135],
                 "shape": {"kind": "radial", "count": 8, "offset": [0, 0.0775, 0],
                    "motif": {"kind": "gem", "radius": 0.004, "sides": 8, "depth": 0.003}}},
                {"id": "ticks", "name": "Ticks", "material": "brass", "position": [0, 0, 0.0135],
                 "shape": {"kind": "radial", "count": 48, "phase_degrees": 3.75, "motif": {"kind": "extrude", "depth": 0.0008,
                    "profile": [[-0.0009, 0.071], [0.0009, 0.071], [0.0009, 0.084], [-0.0009, 0.084]]}}},
                {"id": "arms", "name": "Arms", "material": "steel", "position": [0, 0, 0.03],
                 "shape": {"kind": "radial", "count": 4, "phase_degrees": 22.5, "motif": {"kind": "extrude", "depth": 0.004,
                    "profile": [[-0.005, 0.045], [0.005, 0.045], [0.005, 0.112], [-0.005, 0.112]]}}}
            ]
        }))
        .unwrap(),
    )
    .unwrap()
}

/// Pixels per metre of the dial renders: a 0.26 m span over 640 px.
const DIAL_K: f64 = 640. / 0.26;

/// Where a world point lands in a parallel render looking at the origin.
fn dial_pixel(p: [f64; 3], yaw: f64, pitch: f64) -> [f64; 2] {
    let (ys, yc) = yaw.to_radians().sin_cos();
    let (ps, pc) = pitch.to_radians().sin_cos();
    let d = [ys * pc, ps, yc * pc];
    let r = [yc, 0., -ys];
    let u = [
        d[1] * r[2] - d[2] * r[1],
        d[2] * r[0] - d[0] * r[2],
        d[0] * r[1] - d[1] * r[0],
    ];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    [320. + DIAL_K * dot(p, r), 320. - DIAL_K * dot(p, u)]
}

fn dial_view(scene: &vre_core::Scene, yaw: f32, pitch: f32, key_light: [f32; 3]) -> (Raster, View) {
    let camera = crate::render::Camera {
        width: 640,
        height: 640,
        yaw,
        pitch,
        target: Some([0., 0., 0.]),
        span: Some(0.26),
        mode: crate::render::Mode::Beauty,
        key_light,
        ..Default::default()
    };
    let frame = crate::render::render(scene, &camera).unwrap();
    let raster = Raster {
        width: 640,
        height: 640,
        rgba: frame.rgba.as_chunks::<4>().0.to_vec(),
    };
    let settings = crate::vision::Settings {
        holes: false,
        ..Default::default()
    };
    let (data, ..) = crate::vision::report(&raster, [0, 0, 640, 640], &settings).unwrap();
    let view = serde_json::from_value(
        json!({"id": "dial", "source": "s", "window_px": [0, 0, 640, 640],
        "role": "fit", "silhouette": data["silhouette"]}),
    )
    .unwrap();
    (raster, view)
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full rendered dial corpus runs in the release artwork job"
)]
fn concentric_rings_recover_a_rendered_dial_plane_at_any_colour_threshold() {
    let scene = hard_dial().scene().unwrap();
    let key = [-0.49, 0.68, 0.59];
    let grazing = [-0.9, 0.1, 0.35];
    for (yaw, pitch, light, sweep) in [
        (-25., -7., key, false),
        (35., 15., grazing, false),
        (15., -35., key, true),
    ] {
        let (raster, view) = dial_view(&scene, yaw, pitch, light);
        let (yaw, pitch) = (f64::from(yaw), f64::from(pitch));
        let truth = (yaw.to_radians().cos() * pitch.to_radians().cos())
            .acos()
            .to_degrees();
        let centre = dial_pixel([0., 0., 0.0135], yaw, pitch);
        let a = 10f64.to_radians();
        let seed = dial_pixel([0.0775 * a.sin(), 0.0775 * a.cos(), 0.0135], yaw, pitch);
        let tolerances: &[f64] = if sweep { &[12., 16., 20.] } else { &[16.] };
        let mut tilts = Vec::new();
        for &tolerance in tolerances {
            let request: Request = serde_json::from_value(json!({"view": "dial", "seed_px": seed,
                "tolerance": tolerance, "max_px": 128, "plane": "rings"}))
            .unwrap();
            let (data, _) = report(&raster, &view, &request, &Control::new()).unwrap();
            let plane = &data["plane"];
            let tilt = plane["tilt_deg"].as_f64().unwrap();
            let c = plane["centre_px"].as_array().unwrap();
            let (cx, cy) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
            let radius = plane["radius_px"].as_f64().unwrap();
            assert!(
                (tilt - truth).abs() <= 1.,
                "yaw {yaw} pitch {pitch} at {tolerance}: tilt {tilt} against {truth}"
            );
            assert!(
                (cx - centre[0]).hypot(cy - centre[1]) <= 4.,
                "centre {c:?} against {centre:?}"
            );
            assert!(
                (radius - 0.085 * DIAL_K).abs() <= 4.,
                "R0 {radius} against {}",
                0.085 * DIAL_K
            );
            tilts.push(tilt);
        }
        let span = tilts.iter().cloned().fold(f64::MIN, f64::max)
            - tilts.iter().cloned().fold(f64::MAX, f64::min);
        assert!(span <= 0.5, "tilt span {span} over the colour sweep");
    }
}
