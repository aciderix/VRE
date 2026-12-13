use super::*;
use vre_core::ErrorCode;

fn fixture() -> (Workspace, Request) {
    // All donors have exact box bounds at 200 px / unit. Reconstruct the
    // target from two independent axis images, with a nonzero crop origin.
    let mut ws = Workspace::new("calibration").unwrap();
    ws.sources.push(serde_json::from_value(json!({"id":"sheet","kind":"sheet","file":"a.png","sha256":"0".repeat(64),"size_px":[1000,400]})).unwrap());
    for (i, (id, yaw, pitch)) in [("front", 0, 0), ("right", 90, 0), ("target", 20, 10)]
        .into_iter()
        .enumerate()
    {
        let x = i * 320;
        ws.views.push(
            serde_json::from_value(json!({
                "id":id,"role":"fit","source":"sheet","window_px":[x,40,x+320,360],
                "camera":{"yaw_deg":yaw,"pitch_deg":pitch},
                "silhouette":{"outer":[[[x+60,100],[x+260,100],[x+260,300],[x+60,300]]]}
            }))
            .unwrap(),
        );
    }
    ws.validate().unwrap();
    let camera = Camera {
        width: 320,
        height: 320,
        yaw: 27.,
        pitch: 16.,
        target: Some([0., 0., 0.]),
        span: Some(1.75),
        fov_y_deg: Some(35.),
        ..Default::default()
    };
    let view = View::fixed(&camera).unwrap();
    let mut marks = Vec::new();
    for i in 0..8 {
        let v = |bit| if (i & bit) == 0 { -0.3 } else { 0.3 };
        let [x, y, z] = [v(1), v(2), v(4)];
        let q = view.project(DVec3::new(x, y, z).as_vec3());
        marks.push(
            json!({"name":format!("m{i}"),"pixel":[640.+q.x as f64,40.+q.y as f64],
            "donor_px":{"front":[160.+200.*x,200.-200.*y],"right":[480.-200.*z,200.-200.*y]},
            "check_only":i>=6}),
        );
    }
    let req=serde_json::from_value(json!({"view":"target","donors":["front","right"],"search_deg":[12,12],"lens_trials_deg":[15,35,55],"landmarks":marks})).unwrap();
    (ws, req)
}

#[test]
fn two_donors_recover_pose_lens_and_unseen_marks_without_leakage() {
    let (ws, mut req) = fixture();
    req.validate(&ws).unwrap();
    let a = report(&ws, &req, &Control::new()).unwrap();
    assert_eq!(a["camera"]["fov_y_deg"], 35.);
    for (key, value) in [("pitch", 16.), ("yaw", 27.)] {
        assert!(
            (a["camera"][key].as_f64().unwrap() - value).abs() < 0.02,
            "{a}"
        );
    }
    assert!(a["trials"][2]["check_rms_px"].as_f64().unwrap() < 0.02);
    assert!(a["landmarks"][0]["donor_rms_px"].as_f64().unwrap() < 1e-6);
    req.landmarks[6].pixel[0] += 30.;
    let b = report(&ws, &req, &Control::new()).unwrap();
    assert_eq!(a["camera"], b["camera"]);
    assert_eq!(a["selected"], b["selected"]);
    assert!(b["trials"][2]["check_rms_px"].as_f64().unwrap() > 20.);
}

#[test]
fn invalid_track_roles_windows_and_ranges_fail_before_search() {
    let (mut ws, mut r) = fixture();
    r.validate(&ws).unwrap();
    r.donors[0] = "target".into();
    assert!(r.validate(&ws).is_err());
    r.donors[0] = "front".into();
    ws.views[0].role = Role::Holdout;
    assert!(r.validate(&ws).is_err());
    ws.views[0].role = Role::Fit;
    ws.views[2].role = Role::Holdout;
    assert!(r.validate(&ws).is_err());
    ws.views[2].role = Role::Fit;
    r.landmarks[0]
        .donor_px
        .insert("target".into(), [800., 210.]);
    assert!(r.validate(&ws).is_err());
    r.landmarks[0].donor_px.remove("target");
    r.landmarks[0].pixel = [960., 40.];
    assert_eq!(r.validate(&ws).unwrap_err().code, ErrorCode::OutOfRange);
    r.landmarks[0].pixel = [810., 210.];
    r.search_deg[0] = 46.;
    assert!(r.validate(&ws).is_err());
    r.search_deg = [0., 0.];
    r.lens_trials_deg = vec![30., 30.];
    assert!(r.validate(&ws).is_err());
    r.lens_trials_deg.clear();
    r.validate(&ws).unwrap();
    let c = Control::new();
    c.cancel();
    assert_eq!(report(&ws, &r, &c).unwrap_err().code, ErrorCode::Cancelled);
}

#[test]
fn explicit_model_marks_at_a_locked_pose_are_reprojected_in_source_pixels() {
    let (ws, mut req) = fixture();
    req.search_deg = [0., 0.];
    req.lens_trials_deg.clear();
    req.donors.clear();
    let camera = Camera {
        width: 320,
        height: 320,
        yaw: 20.,
        pitch: 10.,
        target: Some([0., 0., 0.]),
        span: Some(1.6),
        ..Default::default()
    };
    let view = View::fixed(&camera).unwrap();
    for m in &mut req.landmarks {
        let p = [
            (m.donor_px["front"][0] - 160.) / 200.,
            (200. - m.donor_px["front"][1]) / 200.,
            (480. - m.donor_px["right"][0]) / 200.,
        ];
        let q = view.project(DVec3::from(p).as_vec3());
        m.pixel = [640. + q.x as f64, 40. + q.y as f64];
        m.point_m = Some(p);
        m.donor_px.clear();
    }
    req.validate(&ws).unwrap();
    let a = report(&ws, &req, &Control::new()).unwrap();
    assert_eq!(a["frame"], "model_m");
    assert_eq!(a["camera"]["yaw"], 20.);
    assert!(a["trials"][0]["check_rms_px"].as_f64().unwrap() < 1e-3);
    for m in &mut req.landmarks {
        m.point_m = Some([0.; 3]);
    }
    assert!(report(&ws, &req, &Control::new()).is_err());
}
