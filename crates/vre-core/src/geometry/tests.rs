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
