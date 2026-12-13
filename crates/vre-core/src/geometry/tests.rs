use super::*;
use std::collections::BTreeMap;

fn shape(json: &str) -> Shape {
    serde_json::from_str(json).unwrap()
}

// Every edge of the indexed solids has an opposite neighbour and the
// algebraic volume is positive only if the faces point outwards.
fn solid(mesh: &Mesh) -> f64 {
    let mut edges = BTreeMap::new();
    let mut volume = 0.0;
    for &[a, b, c] in &mesh.indices {
        for edge in [(a, b), (b, c), (c, a)] {
            assert!(
                edges.insert(edge, ()).is_none(),
                "repeated directed edge {edge:?}"
            );
        }
        let [a, b, c] = [a, b, c].map(|i| Vec3::from_array(mesh.positions[i as usize]).as_dvec3());
        volume += a.dot(b.cross(c)) / 6.;
    }
    assert!(edges.keys().all(|&(i, j)| edges.contains_key(&(j, i))));
    assert!(volume > 0.0);
    volume
}

#[test]
fn relic_is_complete_and_closed() {
    let doc: crate::Document =
        serde_json::from_str(include_str!("../../../../examples/relic.json")).unwrap();
    let scene = doc.compile().unwrap();
    assert_eq!(scene.id, "relic");
    for part in scene.parts {
        if let Some(mesh) = part.mesh {
            solid(&mesh);
        }
    }
}

#[test]
fn concave_profiles_in_both_orientations() {
    let mut profile = vec![[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 3.], [0., 3.]];
    for _ in 0..2 {
        let mesh = build(&Shape::Extrude {
            profile: profile.clone(),
            depth: 2.,
        })
        .unwrap();
        assert_eq!(mesh.indices.len(), 20);
        assert!((solid(&mesh) - 10.0).abs() < 1e-10);
        profile.reverse();
    }
}

#[test]
fn poles_are_shared_and_axis_edges_are_skipped() {
    let mesh = build(&shape(
        r#"{"kind":"lathe","profile":[[0,0],[1,0],[1,1],[0,1]],"segments":4}"#,
    ))
    .unwrap();
    assert_eq!(mesh.positions.len(), 10);
    assert_eq!(mesh.indices.len(), 16);
    assert!((solid(&mesh) - 2.).abs() < 1e-5);
}

#[test]
fn tubes_are_capped_and_taper_by_arc_length() {
    let mesh = build(&shape(r#"{"kind":"sweep","path":[[0,0,0],[0,0,1],[0,0,4]],"radius":1,"end_radius":2,"segments":4}"#)).unwrap();
    assert_eq!(mesh.indices.len(), 24);
    let at_quarter = Vec3::from_array(mesh.positions[4]);
    assert!((at_quarter.truncate().length() - 1.25).abs() < 1e-6);
    assert!((solid(&mesh) - 56. / 3.).abs() < 1e-5);
}

#[test]
fn rejects_bad_inputs_and_excessive_expansions() {
    for case in [
        r#"{"kind":"extrude","depth":1,"profile":[[0,0],[1,1],[0,1],[1,0]]}"#,
        r#"{"kind":"extrude","depth":1,"profile":[[0,0],[1,0],[2,0],[2,2]]}"#,
        r#"{"kind":"lathe","profile":[[0,0],[1,0],[1,1]],"segments":12}"#,
        r#"{"kind":"lathe","profile":[[-1,0],[1,0],[1,1]],"segments":12}"#,
        r#"{"kind":"sweep","path":[[0,0,0],[0,0,0]],"radius":1}"#,
        r#"{"kind":"sweep","path":[[0,0,0],[0,0,1],[0,0,0]],"radius":1}"#,
        r#"{"kind":"surface","positions":[[0,0,0],[1,0,0],[0,1,0]],"indices":[[0,1,3]]}"#,
        r#"{"kind":"surface","positions":[[0,0,0],[1,0,0],[0,1,0]],"indices":[[0,1,1]]}"#,
        r#"{"kind":"radial","count":128,"motif":{"kind":"lathe","segments":1024,"profile":[[0,0],[1,0],[1,1],[0,1]]}}"#,
        r#"{"kind":"radial","count":128,"motif":{"kind":"radial","count":128,"motif":{"kind":"gem","radius":1,"depth":1}}}"#,
    ] {
        assert!(build(&shape(case)).is_err(), "unexpected success: {case}");
    }
}

#[test]
fn volume_builds_a_shared_closed_surface_and_preserves_cuts() {
    let source = Ellipsoid {
        center: [0.; 3],
        radii: [1., 1., 1.],
        rotation: [0.; 3],
        blend: 0.,
        subtract: false,
    };
    let make = |strokes| {
        build(&Shape::Volume {
            resolution: 20,
            strokes,
        })
        .unwrap()
    };
    let sphere = make(vec![source.clone()]);
    assert_eq!(sphere, make(vec![source.clone()]));
    let original = solid(&sphere);
    let analytic = 4. * std::f64::consts::PI / 3.;
    assert!((original - analytic).abs() < 0.02 * analytic);
    let carving = Ellipsoid {
        center: [0., 0.4, 0.],
        radii: [0.27, 0.45, 1.5],
        rotation: [0., 0., 15.],
        blend: 0.08,
        subtract: true,
    };
    let carved = make(vec![source.clone(), carving.clone()]);
    let raised = make(vec![
        source,
        Ellipsoid {
            subtract: false,
            ..carving
        },
    ]);
    assert!(solid(&carved) < original);
    assert!(solid(&raised) > original);
}

#[test]
fn volume_rejects_bad_brushes_empty_results_and_excessive_work() {
    let brush = Ellipsoid {
        center: [0.; 3],
        radii: [1.; 3],
        rotation: [0.; 3],
        blend: 0.,
        subtract: false,
    };
    let cut = Ellipsoid {
        subtract: true,
        ..brush.clone()
    };
    for (resolution, strokes) in [
        (7, vec![brush.clone()]),
        (65, vec![brush.clone()]),
        (16, vec![]),
        (16, vec![brush.clone(); 33]),
        (16, vec![cut.clone()]),
        (16, vec![brush.clone(), cut]),
        (
            16,
            vec![Ellipsoid {
                radii: [0., 1., 1.],
                ..brush.clone()
            }],
        ),
        (
            16,
            vec![Ellipsoid {
                blend: -0.5,
                ..brush.clone()
            }],
        ),
        (
            16,
            vec![Ellipsoid {
                rotation: [f32::NAN; 3],
                ..brush.clone()
            }],
        ),
    ] {
        assert!(
            build(&Shape::Volume {
                resolution,
                strokes
            })
            .is_err()
        );
    }
    assert!(
        volume::mesh(16, &[brush], 100)
            .unwrap_err()
            .message
            .contains("triangle budget")
    );
}

#[test]
fn guardian_keeps_the_carved_skull_and_separate_inlays_closed() {
    let source: crate::Document =
        serde_json::from_str(include_str!("../../../../examples/guardian.json")).unwrap();
    let scene = source.compile().unwrap();
    for id in ["skull", "west_ear", "east_eye", "crest", "scales"] {
        let part = scene.parts.iter().find(|part| part.id == id).unwrap();
        solid(part.mesh.as_ref().unwrap());
    }
}

fn curved_patch() -> [[f32; 3]; 16] {
    std::array::from_fn(|i| {
        let (u, v) = (i % 4, i / 4);
        let raised = matches!(u, 1 | 2) && matches!(v, 1 | 2);
        [u as f32, v as f32, if raised { 1. } else { 0. }]
    })
}

#[test]
fn patch_interpolates_corners_blends_controls_and_faces_du_cross_dv() {
    let patch = Shape::BezierPatch {
        control_points: curved_patch(),
        u_segments: 4,
        v_segments: 2,
    };
    let mesh = build(&patch).unwrap();
    assert_eq!(mesh.positions.len(), 15);
    assert_eq!(mesh.indices.len(), 16);
    assert_eq!(mesh.positions[4], [3., 0., 0.]);
    assert_eq!(mesh.positions[10], [0., 3., 0.]);
    assert_eq!(mesh.positions[7], [1.5, 1.5, 0.5625]);
    for &face in &mesh.indices {
        let [a, b, c] = face.map(|i| Vec3::from_array(mesh.positions[i as usize]));
        assert!((b - a).cross(c - a).z > 0.);
    }
    let encoded = serde_json::to_string(&patch).unwrap();
    assert_eq!(shape(&encoded), patch);
}

#[test]
fn profile_sweep_orients_concave_caps_and_transports_closed_sections() {
    let rail = shape(
        r#"{"kind":"profile_sweep","path":[[0,0,0],[2,0,0]],"up":[1,1,0],
        "profile":[[0,3],[1,3],[1,1],[3,1],[3,0],[0,0]]}"#,
    );
    let mesh = build(&rail).unwrap();
    assert!(Vec3::from_array(mesh.positions[1]).abs_diff_eq(Vec3::new(0., 0., -3.), 1e-6));
    assert!(Vec3::from_array(mesh.positions[2]).abs_diff_eq(Vec3::new(0., 1., -3.), 1e-6));
    assert!((solid(&mesh) - 10.0).abs() < 1e-5);
    let looped = shape(
        r#"{"kind":"profile_sweep","path":[[0,0,0],[1,0,1],[1,3,2],[0,2,0]],
        "up":[0,1,0],"closed":true,"subdivisions":8,
        "profile":[[0,0],[0.02,0],[0.02,0.01]]}"#,
    );
    let mesh = build(&looped).unwrap();
    assert_eq!(mesh.positions.len(), 96);
    assert_eq!(mesh.indices.len(), 192);
    solid(&mesh);
    for section in mesh.positions.as_chunks::<3>().0 {
        let delta = Vec3::from_array(section[1]) - Vec3::from_array(section[0]);
        assert!((delta.length() - 0.02).abs() < 1e-6);
    }
}

#[test]
fn bevel_insets_caps_and_shares_the_middle_ring_at_half_depth() {
    let plate = |depth| {
        build(&Shape::Bevel {
            profile: vec![[0., 0.], [2., 0.], [2., 2.], [0., 2.]],
            depth,
            width: 0.5,
        })
        .unwrap()
    };
    let part = plate(2.);
    assert_eq!(part.positions[0], [0.5, 0.5, 0.]);
    assert_eq!(part.positions[4], [0., 0., 0.5]);
    assert!((solid(&part) - 19. / 3.).abs() < 1e-6);
    let edge = plate(1.);
    assert_eq!(edge.positions.len(), 12);
    assert!((solid(&edge) - 7. / 3.).abs() < 1e-6);
}

#[test]
fn rejects_bad_controls_over_budget_patches_ambiguous_frames_and_collapsed_bevels() {
    let patch = |control_points, u_segments, v_segments| Shape::BezierPatch {
        control_points,
        u_segments,
        v_segments,
    };
    assert!(
        serde_json::from_str::<Shape>(
            r#"{"kind":"bezier_patch","control_points":[],"u_segments":4,"v_segments":4}"#
        )
        .is_err()
    );
    let mut invalid = curved_patch();
    invalid[3][0] = f32::NAN;
    for part in [
        patch(invalid, 2, 2),
        patch(curved_patch(), 1, 2),
        patch(curved_patch(), 128, 129),
        patch([[0.; 3]; 16], 2, 2),
        Shape::Radial {
            motif: Box::new(patch(curved_patch(), 128, 128)),
            count: 5,
            offset: [0.; 3],
            phase_degrees: 0.,
        },
    ] {
        assert!(build(&part).is_err());
    }
    for case in [
        r#"{"kind":"profile_sweep","profile":[[0,0],[1,0],[0,1]],"path":[[0,0,0],[1,0,0]],"up":[1,0,0]}"#,
        r#"{"kind":"profile_sweep","profile":[[0,0],[1,0],[0,1]],"path":[[0,0,0],[1,0,0],[0,0,0]],"up":[0,1,0]}"#,
        r#"{"kind":"profile_sweep","profile":[[0,0],[1,0],[0,1]],"path":[[0,0,0],[0,0,0]],"up":[0,1,0]}"#,
        r#"{"kind":"bevel","profile":[[0,0],[2,0],[1,1],[2,2],[0,2]],"depth":1,"width":0.1}"#,
        r#"{"kind":"bevel","profile":[[0,0],[2,0],[2,1],[0,1]],"depth":2,"width":0.6}"#,
        r#"{"kind":"bevel","profile":[[0,0],[2,0],[2,1],[0,1]],"depth":0.1,"width":0.1}"#,
    ] {
        assert!(build(&shape(case)).is_err(), "unexpected success: {case}");
    }
}

#[test]
fn profile_edits_are_previewable_and_undoable_with_stable_identity() {
    use crate::{Change, Project};
    let mut project = Project::new(
        serde_json::from_value(serde_json::json!({
            "version":1,"id":"dial","name":"Dial","brief":"Hour markers",
            "parameters":{"rim":0.1},
            "parts":[{"id":"marker","name":"Marker","shape":{
                "kind":"bevel","profile":[[0,0],[1,0],[1,1],[0,1]],"depth":1,"width":"$rim"
            }}]
        }))
        .unwrap(),
    )
    .unwrap();
    let base = project.scene().unwrap();
    let edits = [Change::Set {
        key: "rim".into(),
        value: 0.2,
    }];
    let preview = project.preview(&edits).unwrap().compile().unwrap();
    assert_eq!(preview.parts[0].id, base.parts[0].id);
    assert_ne!(preview.parts[0].mesh, base.parts[0].mesh);
    assert_eq!(project.revision(), 0);
    assert!(project.set("rim", 0.6).is_err());
    project.commit(0, "Widen bevel", &edits).unwrap();
    assert_eq!(
        project.scene().unwrap().parts[0].mesh,
        preview.parts[0].mesh
    );
    project.undo().unwrap();
    assert_eq!(project.scene().unwrap().parts[0].mesh, base.parts[0].mesh);
}

#[test]
fn interpolating_does_not_hide_repeated_controls_or_an_ambiguous_up_axis() {
    for case in [
        r#"{"kind":"sweep","path":[[0,0,0],[1,0,0],[1,0,0],[1,1,1]],"radius":0.1,"subdivisions":4}"#,
        r#"{"kind":"profile_sweep","path":[[0,0,0],[1,0,0],[1,1,0],[0,0,0]],"profile":[[0,0],[0.2,0],[0,0.2]],"up":[0,0,1],"subdivisions":4,"closed":true}"#,
        r#"{"kind":"profile_sweep","path":[[0,0,0],[1,0,0],[1,1,0]],"profile":[[0,0],[0.2,0],[0,0.2]],"up":[1,0,0],"subdivisions":4}"#,
    ] {
        assert!(build(&shape(case)).is_err(), "unexpected success: {case}");
    }
}

#[test]
fn path_array_uses_arc_length_and_parallel_transport() {
    let p = sweep::placements(
        &[[0., 0., 0.], [0.2, 0., 0.], [4., 0., 0.]],
        [0., 0., 1.],
        1,
        false,
        4,
    )
    .unwrap();
    for (i, (v, r)) in p.iter().enumerate() {
        assert!((v.x - (i as f32 + 0.5)).abs() < 1e-6);
        assert!((*r * Vec3::Z).distance(Vec3::Z) < 1e-6);
        assert!((*r * Vec3::X).distance(Vec3::X) < 1e-6);
    }
    let ring = [[1., 0., 0.], [0., 1., 0.], [-1., 0., 0.], [0., -1., 0.]];
    let looped = sweep::placements(&ring, [0., 0., 1.], 8, true, 8).unwrap();
    for (v, r) in &looped {
        assert!((*r * Vec3::Z).distance(Vec3::Z) < 1e-5);
        assert!(v.cross(*r * Vec3::X).z > 0.85);
    }
    let motif = shape(
        r#"{"kind":"bevel","profile":[[-0.1,-0.1],[0.1,-0.1],[0.1,0.1],[-0.1,0.1]],"depth":0.1,"width":0.01}"#,
    );
    let volume = solid(&build(&motif).unwrap());
    let array = Shape::PathArray {
        motif: Box::new(motif),
        count: 8,
        path: ring.into(),
        up: [0., 0., 1.],
        subdivisions: 8,
        closed: true,
    };
    let mesh = build(&array).unwrap();
    assert!((solid(&mesh) - 8. * volume).abs() < 1e-6);
    assert_eq!(build(&array).unwrap(), mesh);
}

#[test]
fn path_array_rejects_bad_frames_and_nested_budget_overruns() {
    let base = serde_json::json!({"kind":"path_array","motif":{"kind":"gem","radius":0.05,"depth":0.04},"count":3,"path":[[0,0,0],[1,0,0]],"up":[0,0,1]});
    for (key, value) in [
        ("count", serde_json::json!(129)),
        ("count", serde_json::json!(0)),
        ("up", serde_json::json!([1, 0, 0])),
        ("path", serde_json::json!([[0, 0, 0], [0, 0, 0]])),
        (
            "motif",
            serde_json::json!({"kind":"radial","count":1,"motif":base}),
        ),
        (
            "motif",
            serde_json::json!({"kind":"radial","count":128,"motif":{"kind":"gem","sides":128,"radius":1,"depth":1}}),
        ),
    ] {
        let mut bad = base.clone();
        bad[key] = value;
        assert!(build(&serde_json::from_value(bad).unwrap()).is_err());
    }
}

#[test]
fn reliefs_are_closed_faceted_solids_and_reject_tangled_outlines() {
    // The study's ray: a kite raised to a ridge in front, shallow behind.
    let ray = shape(
        r#"{"kind":"relief","outline":[[0.1,0,0],[0.25,-0.04,0],[0.6,0,0],[0.25,0.04,0]],
            "front":[0.25,0,0.05],"back":[0.25,0,-0.02]}"#,
    );
    let mesh = build(&ray).unwrap();
    assert_eq!((mesh.positions.len(), mesh.indices.len()), (6, 8));
    assert!(solid(&mesh) > 0.0);
    // A folded leaf: the outline leaves the XY plane.
    let leaf = shape(
        r#"{"kind":"relief","outline":[[0,-1,-0.1],[0.6,-0.2,0.05],[0.7,0.2,0.1],[0,0.4,0.04],
            [-0.7,0.2,0.1],[-0.6,-0.2,0.05]],"front":[0,-0.05,0.2],"back":[0,-0.05,-0.04]}"#,
    );
    assert!(solid(&build(&leaf).unwrap()) > 0.0);
    // Clockwise, not star-shaped around the point, or inverted points fail.
    for bad in [
        r#"{"kind":"relief","outline":[[0,0,0],[0,1,0],[1,0,0]],"front":[0.3,0.3,0.1],"back":[0.3,0.3,-0.1]}"#,
        r#"{"kind":"relief","outline":[[0,0,0],[1,0,0],[0,1,0]],"front":[2,2,0.1],"back":[0.3,0.3,-0.1]}"#,
        r#"{"kind":"relief","outline":[[0,0,0],[1,0,0],[0,1,0]],"front":[0.3,0.3,-0.1],"back":[0.3,0.3,0.1]}"#,
    ] {
        assert!(build(&shape(bad)).is_err(), "{bad}");
    }
}
