use super::*;
use vre_core::ErrorCode;

fn image(inside: impl Fn(V) -> bool) -> Raster {
    let rgba = (0..240 * 180)
        .map(|i| {
            if inside(V::new((i % 240) as f64 + 0.5, (i / 240) as f64 + 0.5)) {
                [10, 10, 10, 255]
            } else {
                [245, 245, 245, 255]
            }
        })
        .collect();
    Raster {
        rgba,
        width: 240,
        height: 180,
    }
}

fn detect(raster: &Raster, mut args: Value) -> Result<Value> {
    args["view"] = json!("test");
    let (data, png) = report(
        raster,
        [10, 10, 230, 170],
        &serde_json::from_value(args).unwrap(),
        &Control::new(),
    )?;
    let overlay = crate::views::decode(&png)?;
    assert_eq!(json!([overlay.width, overlay.height]), data["image_px"]);
    Ok(data)
}

fn point(v: &Value) -> V {
    V::new(v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

#[test]
fn calibrated_rotated_ellipse_and_circle_in_offset_crop() {
    let a = V::new(88., 95.);
    let b = V::new(176., 83.);
    let axes = V::new(44., 19.);
    let angle = 0.56f64;
    let r = image(|p| {
        (V::from_angle(-angle).rotate(p - a) / axes).length() <= 1. || p.distance(b) <= 23.
    });
    let data = detect(&r, json!({"region_px":[30,40,210,145]})).unwrap();
    for (name, center, radii) in [("ellipse", a, axes), ("circle", b, V::splat(23.))] {
        let o = data["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["kind"] == name && point(&f["center_px"]).distance(center) < 1.)
            .unwrap_or_else(|| panic!("{data}"));
        assert!(point(&o["radii_px"]).distance(radii) < 1.);
        let rotation = if name == "ellipse" { angle } else { 0. };
        let (sin, cos) = rotation.sin_cos();
        let span = 2.
            * V::new(
                (radii.x * cos).hypot(radii.y * sin),
                (radii.y * cos).hypot(radii.x * sin),
            );
        assert!(point(&o["span_px"]).distance(span) < 2.);
        assert!(o["coverage"].as_f64().unwrap() > 0.9);
        if name == "ellipse" {
            assert!((o["angle_deg"].as_f64().unwrap() - angle.to_degrees()).abs() < 2.);
        }
    }
}

#[test]
fn stripes_have_full_pitch_and_stable_pages() {
    let r = image(|p| {
        (45. ..190.).contains(&p.x) && (30. ..150.).contains(&p.y) && (p.y - 30.) % 20. < 10.
    });
    let a = detect(&r, json!({})).unwrap();
    let first = detect(&r, json!({"limit":1})).unwrap();
    let second = detect(&r, json!({"limit":1,"offset":1})).unwrap();
    assert_eq!(a["features"][0], first["features"][0]);
    assert_eq!(a["features"][1], second["features"][0]);
    assert_eq!(first["next_offset"], 1);
    let mut count = 0;
    for f in a["features"].as_array().unwrap() {
        if f["kind"] == "parallel_run" {
            count += 1;
            assert_eq!(f["members"].as_array().unwrap().len(), 6);
            assert!((f["pitch_px"].as_f64().unwrap() - 20.).abs() < 0.2);
        }
    }
    assert_eq!(count, 2);
    assert_eq!(a["counts"]["ovals"], 0);
}

#[test]
fn open_parabola_has_a_reusable_quadratic_fit() {
    let r = image(|p| p.y > 50. + (p.x - 120.).powi(2) * 0.004);
    let data = detect(&r, json!({})).unwrap();
    let fit = data["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == "quadratic")
        .find(|f| {
            let p = &f["control_px"];
            let (a, b, c) = (point(&p[0]), point(&p[1]), point(&p[2]));
            let m = (a + 2. * b + c) / 4.;
            a.distance(c) > 50. && (m.y - 50. - (m.x - 120.).powi(2) * 0.004).abs() < 1.
        });
    assert!(fit.is_some(), "{data}");
    assert_eq!(data["counts"]["ovals"], 0);
}

#[test]
fn no_hidden_rgb_edges_or_unbounded_regions() {
    let mut r = image(|p| p.x < 100.);
    for px in &mut r.rgba {
        px[3] = 0;
    }
    let empty = detect(&r, json!({})).unwrap();
    assert_eq!(empty["features"], json!([]));
    assert_eq!(empty["next_offset"], Value::Null);
    for args in [
        json!({"region_px":[0,0,180,120]}),
        json!({"region_px":[30,20,20,30]}),
        json!({"min_px":7}),
        json!({"limit":65}),
        json!({"contrast":0}),
    ] {
        assert_eq!(detect(&r, args).unwrap_err().code, ErrorCode::OutOfRange);
    }
    let control = Control::new();
    control.cancel();
    let request = serde_json::from_value(json!({"view":"x"})).unwrap();
    assert_eq!(
        report(&r, [10, 10, 230, 170], &request, &control)
            .unwrap_err()
            .code,
        ErrorCode::Cancelled
    );
}
