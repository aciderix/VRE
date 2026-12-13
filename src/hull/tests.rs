use super::*;
use vre_core::{ErrorCode, Mesh, Project};

fn workspace() -> Workspace {
    let mut ws = Workspace::new("fixture").unwrap();
    ws.sources.push(serde_json::from_value(json!({"id":"sheet","file":"sheet.png","sha256":"0".repeat(64),"size_px":[384,64],"kind":"sheet"})).unwrap());
    for (i, (id, yaw, pitch)) in [
        ("front", 0, 0),
        ("right", 90, 0),
        ("top", 0, 90),
        ("rear", 180, 0),
        ("left", -90, 0),
        ("base", 0, -90),
    ]
    .into_iter()
    .enumerate()
    {
        let x = i * 64;
        ws.views.push(
            serde_json::from_value(json!({
                "source":"sheet","id":id,"role":"fit","window_px":[x,0,x+64,64],
                "camera":{"yaw_deg":yaw,"pitch_deg":pitch},
                "silhouette":{"outer":[[[x,0],[x+64,0],[x+64,64],[x,64]]]}
            }))
            .unwrap(),
        );
    }
    ws
}

fn request(args: Value) -> Request {
    serde_json::from_value(args).unwrap()
}

fn run(ws: &Workspace, args: Value) -> Result<Value> {
    report(ws, &request(args), &Control::new())
}

fn check_closed(mesh: &Mesh, expected_volume: f64) {
    let mut edges = std::collections::BTreeSet::new();
    let mut signed_volume = 0.;
    for &[a, b, c] in &mesh.indices {
        for edge in [(a, b), (b, c), (c, a)] {
            assert!(edges.insert(edge));
        }
        let [a, b, c] =
            [a, b, c].map(|i| glam::Vec3::from_array(mesh.positions[i as usize]).as_dvec3());
        signed_volume += a.dot(b.cross(c)) / 6.;
    }
    assert!(edges.iter().all(|&(i, j)| edges.contains(&(j, i))));
    assert!(
        (signed_volume - expected_volume).abs() < 1e-6,
        "{signed_volume}"
    );
}

#[test]
fn six_views_make_a_closed_outward_box_and_a_reversible_inferred_edit() {
    let ws = workspace();
    let result = run(&ws, json!({"resolution":16,"unit_m":2,"detail":"full"})).unwrap();
    assert_eq!(result["spanning"], true);
    assert_eq!(result["fill"], 1.);
    assert_eq!(result["triangles"], 12);
    assert_eq!(result["volume_m3"], 8.);
    let mut project = Project::new(
        serde_json::from_value(
            json!({"id":"subject","name":"Subject","brief":"","version":1,"parts":[]}),
        )
        .unwrap(),
    )
    .unwrap();
    let edit: crate::Edit = serde_json::from_value(
        json!({"label":"Reconstruct","revision":0,"changes":result["changes"]}),
    )
    .unwrap();
    let preview = edit.preview(&project).unwrap();
    assert_eq!(
        preview.parts[0].provenance.as_ref().unwrap().kind,
        vre_core::Origin::Inferred
    );
    check_closed(preview.parts[0].mesh.as_ref().unwrap(), 8.);
    edit.commit(&mut project).unwrap();
    assert_eq!(project.scene().unwrap(), preview);
    project.undo().unwrap();
    assert!(project.scene().unwrap().parts.is_empty());
}

#[test]
fn l_prism_has_no_open_seams_and_attributes_the_cut_to_one_view() {
    let mut ws = workspace();
    ws.views[0].silhouette.as_mut().unwrap().outer[0] = vec![
        [0., 0.],
        [32., 0.],
        [32., 32.],
        [64., 32.],
        [64., 64.],
        [0., 64.],
    ];
    let control = Control::new();
    let hull = reconstruct(&ws, &request(json!({"resolution":16})), &control).unwrap();
    assert_eq!(hull.alone, [1024, 0, 0, 0, 0, 0]);
    assert_eq!(hull.support[hull.index(15, 15, 0)], 5);
    assert!(hull.occupied[hull.index(15, 0, 0)]);
    check_closed(&hull.mesh(1., &control).unwrap(), 0.75);
    let page = run(&ws, json!({"detail":"parts","offset":1,"limit":2})).unwrap();
    assert_eq!(page["views"][0]["id"], "right");
    assert_eq!(page["next_offset"], 3);
    assert!(page.get("changes").is_none());
}

#[test]
fn smaller_outline_and_holes_carve_real_cells() {
    let mut ws = workspace();
    ws.views[0].silhouette.as_mut().unwrap().outer[0] =
        vec![[8., 8.], [56., 8.], [56., 56.], [8., 56.]];
    let data = run(&ws, json!({"scale":"source"})).unwrap();
    assert!(data["views"][0]["carved_alone"].as_u64().unwrap() > 0);
    let mut ws = workspace();
    ws.views[0].silhouette.as_mut().unwrap().holes =
        vec![vec![[16., 16.], [48., 16.], [48., 48.], [16., 48.]]];
    let h = reconstruct(&ws, &request(json!({"resolution":16})), &Control::new()).unwrap();
    assert!(!h.occupied[h.index(8, 8, 8)]);
    check_closed(&h.mesh(1., &Control::new()).unwrap(), 0.75);
}

#[test]
fn contradictory_outlines_explain_empty_intersection_without_an_edit() {
    let mut ws = workspace();
    // Two separated vertical strips against a centred rear square.
    ws.views[0].silhouette.as_mut().unwrap().outer = vec![
        vec![[0., 0.], [8., 0.], [8., 64.], [0., 64.]],
        vec![[56., 0.], [64., 0.], [64., 64.], [56., 64.]],
    ];
    ws.views[3].silhouette.as_mut().unwrap().holes = vec![
        vec![[192., 0.], [208., 0.], [208., 64.], [192., 64.]],
        vec![[240., 0.], [256., 0.], [256., 64.], [240., 64.]],
    ];
    let data = run(&ws, json!({"detail":"full"})).unwrap();
    assert_eq!(data["occupied"], 0);
    assert_eq!(data["conflict_count"], 2);
    assert_eq!(data["conflicts"][0]["view"], "front");
    assert_eq!(data["conflicts"][1]["view"], "rear");
    assert!(data.get("changes").is_none());
}

#[test]
fn insufficient_views_and_explicit_leaks_are_detected() {
    let mut ws = workspace();
    ws.views[2].visibility = Visibility::Occluded;
    ws.views[3].role = Role::Holdout;
    ws.views[4].role = Role::Unused;
    ws.views[5].visibility = Visibility::Partial;
    let data = run(&ws, json!({})).unwrap();
    assert_eq!(data["spanning"], false);
    assert_eq!(data["view_count"], 2);
    assert!(data["warning"].is_string());
    for id in ["front", "top", "rear", "left", "base"] {
        let error = run(&ws, json!({"views":["front",id]})).unwrap_err();
        assert_eq!(error.target.as_deref(), Some(id));
    }
    for args in [
        json!({"part":"?"}),
        json!({"resolution":129}),
        json!({"unit_m":0}),
        json!({"limit":0}),
    ] {
        assert!(run(&ws, args).is_err());
    }
    ws.views[1].silhouette = None;
    assert_eq!(
        run(&ws, json!({})).unwrap_err().code,
        ErrorCode::Precondition
    );
}

#[test]
fn cancellation_during_carving_stops_before_meshing() {
    let c = std::sync::Arc::new(std::sync::OnceLock::<Control>::new());
    let signal = std::sync::Arc::downgrade(&c);
    let control = Control::with_progress(move |p| {
        if p.done == 1 {
            signal.upgrade().unwrap().get().unwrap().cancel()
        }
    });
    c.set(control.clone()).unwrap();
    let err = report(&workspace(), &request(json!({"detail":"full"})), &control).unwrap_err();
    assert_eq!(err.code, ErrorCode::Cancelled);
}
