use super::*;
use crate::{
    Document, Mesh, Project,
    geometry::{Shape, build},
};
use serde_json::json;
use std::collections::BTreeSet;

fn solid(mesh: &Mesh) -> f64 {
    let mut edges = BTreeSet::new();
    let mut volume = 0.;
    for &[a, b, c] in &mesh.indices {
        for edge in [(a, b), (b, c), (c, a)] {
            assert!(edges.insert(edge));
        }
        let [a, b, c] =
            [a, b, c].map(|i| glam::DVec3::from_array(mesh.positions[i as usize].map(f64::from)));
        volume += a.dot(b.cross(c)) / 6.;
    }
    assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
    assert!(volume > 0.);
    volume
}

fn relief(d: &str, bevel: f32) -> Shape {
    Shape::VectorRelief {
        d: d.into(),
        scale: 1.,
        depth: 1.,
        tolerance: 0.01,
        bevel,
    }
}

fn wire(d: &str) -> Shape {
    Shape::VectorWire {
        d: d.into(),
        scale: 1.,
        radius: 0.015,
        end_radius: None,
        segments: 12,
        tolerance: 0.02,
    }
}

#[test]
fn relief_accepts_both_windings_and_redundant_straight_anchors() {
    for s in ["M0,0 1,0 2,0 3,0V1H1V3H0Z", "m0 0v3h1v-2h2v-1h-3z"] {
        let mesh = build(&relief(s, 0.)).unwrap();
        assert_eq!(mesh.positions.len(), 12);
        assert!(mesh.positions.contains(&[1., -3., 1.]));
        assert!((solid(&mesh) - 5.).abs() < 1e-8);
        assert!(build(&relief(s, 0.2)).is_err());
    }
    let bevelled = build(&relief("M0 0h2v2h-2Z", 0.125)).unwrap();
    assert!(solid(&bevelled) < 4.);
    assert!(bevelled.positions.contains(&[0.125, -0.125, 0.]));
}

#[test]
fn shorthand_uses_the_previous_compatible_control_and_resets_after_a_line() {
    let points = |s| flatten(s, 1., 0.01, 256).unwrap().points;
    let svg = "m.5.5c1-1 2-1 3 0s2 1 3 0l1 0s2-1 3 0q1-1 2 0t2 0";
    let expanded = "M5e-1.5 C1.5-.5 2.5-.5 3.5.5 C4.5 1.5 5.5 1.5 6.5.5 L7.5.5 C7.5.5 9.5-.5 10.5.5 Q11.5-.5 12.5.5 Q13.5 1.5 14.5.5";
    assert_eq!(points(svg), points(expanded));
    solid(&build(&wire(svg)).unwrap());
}

#[test]
fn elliptical_arcs_follow_flags_and_correct_insufficient_radii() {
    let quarter = flatten("M1 0 A1 1 0 0 1 0 1", 1., 0.01, 256).unwrap();
    let long = flatten("M1 0 A1 1 0 1 1 0 1", 1., 0.01, 256).unwrap();
    assert!(long.points.len() > quarter.points.len() * 2);
    for [x, y] in quarter.points {
        assert!((x * x + y * y - 1.).abs() < 1e-6);
    }
    let oval = "M0 1a1 2 90 010-2a1 2 90 010 2Z";
    let mesh = build(&relief(oval, 0.)).unwrap();
    assert!((solid(&mesh) - std::f64::consts::TAU).abs() < 0.1);
    solid(&build(&wire(oval)).unwrap());
    let corrected = flatten("M0 0A0.1 0.1 0 0110 0", 1., 0.01, 256).unwrap();
    assert!(corrected.points.iter().any(|p| p[1] > 4.98));
    assert_eq!(
        flatten("M0 0A0 2 0 1 0 2 4", 1., 0.01, 256).unwrap().points,
        vec![[0., 0.], [2., -4.]]
    );
}

#[test]
fn tighter_tolerance_converges_on_the_cubic_without_subdividing_lines() {
    let data = "M-1 0H0C0 1 1 1 1 0H2";
    let path = flatten(data, 1., 0.001, 256).unwrap();
    assert!(path.points.len() > flatten(data, 1., 0.1, 256).unwrap().points.len());
    assert_eq!(path.points[1], [0., 0.]);
    for i in 0..=1000 {
        let t = i as f64 / 1000.;
        let p = DVec2::new(3. * t * t - 2. * t * t * t, -3. * t * (1. - t));
        assert!(path.points.windows(2).any(|w| {
            let a = DVec2::from_array(w[0].map(f64::from));
            let b = DVec2::from_array(w[1].map(f64::from));
            let ab = b - a;
            let closest = a + ab * ((p - a).dot(ab) / ab.length_squared()).clamp(0., 1.);
            p.distance(closest) <= 0.00101
        }));
    }
}

#[test]
fn invalid_inputs_and_excessive_tessellation_fail_without_partial_mesh() {
    for d in [
        "",
        "L0 0 2 2",
        "M0,0M2,2",
        "M0 0 1 0 0 1Z M2 2",
        "M0 0A1 1 0 2 1 2 2",
        "M0 0a-1 1 0 0 1 2 3",
        "M1 1v1e999",
        "M1e- 0",
        "M0 0Č",
        "M0 0R1 1",
        "M,1 0L1 2",
        "M0 0L1,,2",
        "M0 0L1 2,",
        "M0 0 L0 0",
        "M0 0Q99999 0 1 1",
    ] {
        assert!(build(&wire(d)).is_err(), "accepted {d}");
    }
    assert!(build(&relief("M0 0L3 3H0L3 0Z", 0.)).is_err());
    assert!(build(&relief("M0 0L1 0 1 1", 0.)).is_err());
    assert!(flatten(&" ".repeat(MAX_BYTES + 1), 1., 0.1, 256).is_err());
    assert!(flatten("M0 0C0 1 1 1 1 0", 1., 1e-25, 256).is_err());
    assert!(flatten("M0 0A1 1 0 0 0 2 0", 1., 1e-25, 256).is_err());
    assert!(flatten("M0 0v1", 1., f32::NAN, 256).is_err());
    assert!(flatten("M0 0v1", 0., 1., 256).is_err());
    assert!(flatten("M0 0H0 0 0 0 0 0 0 1", 1., 1., 4).is_err());
    let nested = Shape::Radial {
        motif: Box::new(wire("M0 0 C0 200 200 200 200 0")),
        count: 128,
        offset: [0.; 3],
        phase_degrees: 0.,
    };
    assert!(build(&nested).unwrap_err().message.contains("budget"));
}

#[test]
fn parameters_and_undo_preserve_svg_data() {
    let doc:Document=serde_json::from_value(json!({
        "version":1,"id":"art","name":"Art","brief":"Twisted wire",
        "parameters":{"gauge":0.001},
        "parts":[{"id":"scroll","name":"Scroll","shape":{"kind":"vector_wire","d":"M0 0 Q10 10 20 0","scale":0.001,"radius":"$gauge","end_radius":0.0002,"tolerance":0.0001}}]
    })).unwrap();
    let mut project = Project::new(doc.clone()).unwrap();
    let before = project.scene().unwrap();
    solid(before.parts[0].mesh.as_ref().unwrap());
    project.set("gauge", 0.002).unwrap();
    assert_ne!(before, project.scene().unwrap());
    assert_eq!(doc.parts, project.document().parts);
    project.undo().unwrap();
    assert_eq!(doc, *project.document());
    assert_eq!(before, project.scene().unwrap());
}
