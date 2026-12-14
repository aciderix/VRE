use super::*;

fn synthetic(inverse_m: f64) -> (Workspace, Request) {
    // Use real sheet windows, but all landmarks are synthetic.
    let ws = crate::views::load(std::path::Path::new(
        "references/turntable/guardian/views.json",
    ))
    .unwrap();
    let views: Vec<_> = ["y000", "y030", "y050", "y330", "y350"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let cameras: Vec<_> = views
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let v = ws.view(id).unwrap();
            let [x, y, _, _] = v.window_px.map(f64::from);
            Camera {
                base: Fitted {
                    id: id.clone(),
                    yaw_deg: v.camera.unwrap().yaw_deg + [0., 4., -3., 5., 1.][i],
                    pitch_deg: [0., -2., 3., 1., -4.][i],
                    scale: 900. + 20. * i as f64,
                    centre_px: [x + 220., y + 260.],
                },
                inverse_m,
            }
        })
        .collect();
    let project = |p: P| {
        cameras
            .iter()
            .map(|c| c.project(p).unwrap().to_array())
            .collect::<Vec<_>>()
    };
    let mut fit_px = BTreeMap::new();
    fit_px.insert("origin".into(), project(P::ZERO));
    for i in 1..16 {
        let t = i as f64;
        fit_px.insert(
            format!("m{i}"),
            project(P::new(
                0.13 * t.cos(),
                0.15 * (1.7 * t).sin(),
                0.09 * (2.5 * t).cos(),
            )),
        );
    }
    let req = Request {
        views,
        px_per_m: 900.,
        origin: "origin".into(),
        fit_px,
        check_px: BTreeMap::from([("check".into(), project(P::new(0.06, 0.07, -0.05)))]),
        search_deg: 10.,
        max_inverse_m: 2.,
        detail: Detail::Full,
        offset: 0,
        limit: 3,
    };
    (ws, req)
}

#[test]
fn bundle_recovers_perspective_and_withholds_every_check_pixel() {
    let (ws, mut req) = synthetic(0.6);
    let solve = |r: &Request| report(&ws, r, &Control::new()).unwrap();
    let a = solve(&req);
    let trials = &a.data["trials"];
    assert!(trials[0]["check"]["rms_px"].as_f64().unwrap() > 1.);
    assert!(
        trials[2]["check"]["max_px"].as_f64().unwrap() < 1e-4,
        "{trials}"
    );
    assert!((trials[2]["inverse_m"].as_f64().unwrap() - 0.6).abs() < 1e-5);
    assert_eq!(a.data["drawings"][0]["px_per_m"], 900.);
    let p = req.check_px.get_mut("check").unwrap();
    p[0][0] += 24.;
    let b = solve(&req);
    assert_eq!(a.data["drawings"], b.data["drawings"]);
    assert_eq!(a.final_px[0], b.final_px[0]);
    assert!(b.data["trials"][2]["check"]["max_px"].as_f64().unwrap() > 23.9);
}

#[test]
fn bundle_rejects_leaks_and_bad_geometry_and_supports_pages() {
    let (mut ws, mut r) = synthetic(0.);
    r.detail = Detail::Parts;
    r.max_inverse_m = 0.;
    let solve = |ws: &Workspace, req: &Request| report(ws, req, &Control::new());
    let a = solve(&ws, &r).unwrap().data;
    assert_eq!(a["tracks"]["next_offset"], 3);
    assert!(a.get("drawings").is_none());
    assert!(a["trials"][1]["check"]["max_px"].as_f64().unwrap() < 1e-4);
    let orig = r.fit_px.clone();
    r.fit_px.get_mut("m1").unwrap().pop();
    assert!(r.validate(&ws).is_err());
    r.fit_px = orig;
    r.fit_px.insert("check".into(), r.check_px["check"].clone());
    assert!(r.validate(&ws).is_err());
    r.fit_px.remove("check");
    ws.views[0].role = Role::Holdout;
    assert!(r.validate(&ws).is_err());
    ws.views[0].role = Role::Fit;
    for v in &mut ws.views {
        v.camera.as_mut().unwrap().yaw_deg = 0.;
    }
    assert!(solve(&ws, &r).is_err());
    for row in r.fit_px.values_mut() {
        row[0][1] = 220.;
    }
    assert!(r.validate(&ws).is_err());
}

#[test]
fn registered_pose_is_bound_to_source_and_ray() {
    let (ws, mut r) = synthetic(0.4);
    let a = report(&ws, &r, &Control::new()).unwrap();
    let mut row = a.data["drawings"][0].clone();
    row["rows_px"] = json!([[r.fit_px["m1"][0], r.fit_px["m2"][0]]]);
    row["pose"]["workspace_sha256"] = json!("stale");
    let path = std::path::Path::new("references/turntable/guardian/views.json");
    let args = json!({"part":"test","drawings":[row]});
    let err = crate::views::call(Some(path), "test", "blueprint", args).unwrap_err();
    assert_eq!(err.target.as_deref(), Some("y000"));
    let c = Camera {
        base: Fitted {
            id: "a".into(),
            yaw_deg: 38.,
            pitch_deg: 14.,
            scale: 1400.,
            centre_px: [50., 70.],
        },
        inverse_m: 0.4,
    };
    let mark = V::new(65.5, 31.);
    let (o, d) = c.ray(mark);
    assert!(c.project(o + d * 0.7).unwrap().distance(mark) < 1e-9);
    assert!(c.project(o + d * 3.).is_err());
    r.detail = Detail::Summary;
    let summary = report(&ws, &r, &Control::new()).unwrap().data;
    assert!(summary.to_string().len() < 16384 && summary.get("tracks").is_none());
}

#[test]
fn registered_guardian_drawings_feed_the_existing_blueprint() {
    let path = std::path::Path::new("references/turntable/guardian/views.json");
    let run = |tool, req| crate::views::call(Some(path), "test", tool, req).unwrap();
    let request = serde_json::from_str(include_str!(
        "../../../examples/blueprint/guardian-register.json"
    ))
    .unwrap();
    let (result, images) = run("register_views", request);
    assert_eq!(crate::views::decode(&images[0]).unwrap().width, 7 * 144);
    assert!(result["bounds_hit"].as_array().unwrap().is_empty());
    assert_eq!(result["trials"][2]["check"]["count"], 21);
    assert!(result["trials"][2]["check"]["rms_px"].as_f64().unwrap() < 2.1);
    let mut brow: Value =
        serde_json::from_str(include_str!("../../../examples/blueprint/brow.json")).unwrap();
    for row in brow["drawings"].as_array_mut().unwrap() {
        let solved = result["drawings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["view"] == row["view"])
            .unwrap();
        row.as_object_mut()
            .unwrap()
            .extend(solved.as_object().unwrap().clone());
    }
    let (patch, _) = run("blueprint", brow);
    assert_eq!(patch["status"], "candidate");
    assert!(patch["rms_px"].as_f64().unwrap() < 1.);
    assert!(patch["samples"][0]["noise_m_per_px"].as_f64().unwrap() > 0.);
}
