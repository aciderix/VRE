//! Property tests: invariants that must hold for every valid input, not
//! only for the hand-picked fixtures. Failing cases shrink to a minimal
//! example. Run more cases with `PROPTEST_CASES=2000 cargo test -p vre-core`.
use proptest::prelude::*;
use serde_json::json;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use vre_core::expr::Expr;
use vre_core::geometry::{Shape, build};
use vre_core::{Change, Document, Error, ErrorCode, Mesh, Parameter, Project, Unit};

/// Closed, consistently oriented and outward: every directed edge appears
/// once and has its reverse, and the signed volume is positive.
fn closed_outward(mesh: &Mesh) -> Result<f64, String> {
    let mut edges = BTreeMap::new();
    let mut volume = 0.0;
    for &[a, b, c] in &mesh.indices {
        for edge in [(a, b), (b, c), (c, a)] {
            if edges.insert(edge, ()).is_some() {
                return Err(format!("repeated directed edge {edge:?}"));
            }
        }
        let [a, b, c] = [a, b, c].map(|i| {
            let [x, y, z] = mesh.positions[i as usize];
            [f64::from(x), f64::from(y), f64::from(z)]
        });
        let cross = [
            b[1] * c[2] - b[2] * c[1],
            b[2] * c[0] - b[0] * c[2],
            b[0] * c[1] - b[1] * c[0],
        ];
        volume += (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.0;
    }
    if let Some(edge) = edges.keys().find(|&&(i, j)| !edges.contains_key(&(j, i))) {
        return Err(format!("open edge {edge:?}"));
    }
    if volume <= 0.0 {
        return Err(format!("non-positive volume {volume}"));
    }
    Ok(volume)
}

fn valid_mesh(mesh: &Mesh) -> Result<(), String> {
    let n = mesh.positions.len() as u32;
    if mesh.indices.iter().flatten().any(|&i| i >= n) {
        return Err("index out of range".into());
    }
    if mesh.positions.iter().flatten().any(|v| !v.is_finite()) {
        return Err("non-finite vertex".into());
    }
    Ok(())
}

/// A star-shaped polygon: simple by construction, in either orientation.
fn star_polygon() -> impl Strategy<Value = Vec<[f32; 2]>> {
    (3usize..24, 0.05f64..2.0, any::<bool>()).prop_flat_map(|(n, scale, clockwise)| {
        prop::collection::vec(0.4f64..1.0, n).prop_map(move |radii| {
            let mut points: Vec<[f32; 2]> = radii
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let a = TAU * i as f64 / radii.len() as f64;
                    [(scale * r * a.cos()) as f32, (scale * r * a.sin()) as f32]
                })
                .collect();
            if clockwise {
                points.reverse();
            }
            points
        })
    })
}

proptest! {
    #[test]
    fn extruded_star_polygons_are_closed_outward_solids(
        profile in star_polygon(),
        depth in 0.001f32..3.0,
    ) {
        match build(&Shape::Extrude { profile, depth }) {
            Ok(mesh) => {
                prop_assert!(valid_mesh(&mesh).is_ok());
                prop_assert!(closed_outward(&mesh).is_ok(), "{:?}", closed_outward(&mesh));
            }
            // A rejection must be a typed validation error, never a panic.
            Err(error) => prop_assert!(
                matches!(error.code, ErrorCode::InvalidInput | ErrorCode::OutOfRange),
                "{error:?}"
            ),
        }
    }

    #[test]
    fn gems_of_any_valid_size_are_closed_outward_solids(
        radius in 0.0005f32..5.0,
        depth in 0.0005f32..5.0,
        sides in 3u16..=128,
    ) {
        let mesh = build(&Shape::Gem { radius, depth, sides }).unwrap();
        prop_assert!(valid_mesh(&mesh).is_ok());
        prop_assert!(closed_outward(&mesh).is_ok(), "{:?}", closed_outward(&mesh));
    }

    #[test]
    fn swept_tubes_on_bounded_paths_are_closed_outward_solids(
        steps in prop::collection::vec((0.2f32..1.0, -0.6f32..0.6, -0.6f32..0.6), 1..8),
        radius in 0.005f32..0.05,
        segments in 3u16..=32,
    ) {
        // A path that advances along +X, so consecutive controls stay distinct.
        let mut path = vec![[0.0f32, 0.0, 0.0]];
        for (dx, dy, dz) in steps {
            let [x, y, z] = *path.last().unwrap();
            path.push([x + dx, y + dy * dx, z + dz * dx]);
        }
        let shape = Shape::Sweep {
            path,
            radius,
            end_radius: None,
            segments,
            subdivisions: 1,
            closed: false,
        };
        let mesh = build(&shape).unwrap();
        prop_assert!(valid_mesh(&mesh).is_ok());
        prop_assert!(closed_outward(&mesh).is_ok(), "{:?}", closed_outward(&mesh));
    }

    #[test]
    fn declared_parameters_round_trip_through_json(
        value in -1000f32..1000.0,
        spread in 0f32..100.0,
        unit in prop::option::of(prop_oneof![Just(Unit::Metre), Just(Unit::Degree), Just(Unit::Ratio)]),
        bounded in any::<bool>(),
        description in prop::option::of("[a-zA-Z ]{1,40}[a-z]"),
    ) {
        let parameter = Parameter {
            value,
            unit,
            min: bounded.then_some(value - spread),
            max: bounded.then_some(value + spread),
            description,
        };
        let text = serde_json::to_string(&parameter).unwrap();
        let back: Parameter = serde_json::from_str(&text).unwrap();
        prop_assert_eq!(&back, &parameter);
        prop_assert!(parameter.check("p", value).is_ok());
    }

    #[test]
    fn errors_round_trip_with_their_code(
        message in ".{0,64}",
        target in prop::option::of("[a-z_]{1,12}"),
    ) {
        let mut error = Error::limit(message);
        if let Some(t) = target {
            error = error.with_target(t);
        }
        let back: Error = serde_json::from_value(serde_json::to_value(&error).unwrap()).unwrap();
        prop_assert_eq!(back, error);
    }
}

#[derive(Debug, Clone)]
enum Step {
    Set(f32),
    Undo,
    Redo,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec(
        prop_oneof![
            3 => (0.05f32..0.5).prop_map(Step::Set),
            1 => Just(Step::Undo),
            1 => Just(Step::Redo),
        ],
        1..60,
    )
}

fn lantern() -> Project {
    let doc: Document = serde_json::from_value(json!({
        "version":1,"id":"lantern","name":"Lantern","brief":"",
        "parameters":{"height":{"value":0.2,"unit":"m","min":0.05,"max":0.5}},
        "parts":[{"id":"body","name":"Body","shape":{"kind":"lathe","segments":12,
            "profile":[[0,0],[0.05,0],[0.05,{"param":"height"}],[0,{"param":"height"}]]}}]
    }))
    .unwrap();
    Project::new(doc).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Any sequence of edits, undos and redos keeps the history consistent,
    /// survives a save and reload, and journals every successful step.
    #[test]
    fn history_stays_consistent_under_any_sequence(steps in steps()) {
        let mut project = lantern();
        let mut successes = 0usize;
        for step in steps {
            let before = project.revision();
            let result = match step {
                Step::Set(v) => {
                    let change = Change::Set { key: "height".into(), value: v };
                    project.commit(before, "set height", &[change])
                }
                Step::Undo => project.undo(),
                Step::Redo => project.redo(),
            };
            match result {
                Ok(()) => {
                    successes += 1;
                    prop_assert!(project.revision() > before);
                }
                Err(e) => {
                    prop_assert_eq!(e.code, ErrorCode::Precondition);
                    prop_assert_eq!(project.revision(), before);
                }
            }
            prop_assert!(project.scene().is_ok());
        }
        prop_assert_eq!(project.journal().len(), successes.min(256));
        let reloaded = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
        prop_assert_eq!(reloaded.document(), project.document());
        prop_assert_eq!(reloaded.revision(), project.revision());
        prop_assert_eq!(reloaded.journal(), project.journal());
        prop_assert_eq!(reloaded.can_undo(), project.can_undo());
        prop_assert_eq!(reloaded.can_redo(), project.can_redo());
    }
}

/// Random expressions over two names, written fully parenthesized.
fn expression() -> impl Strategy<Value = String> {
    let leaf = prop_oneof![
        (0u32..1000).prop_map(|n| format!("{}", f64::from(n) / 8.0)),
        Just("a".to_owned()),
        Just("b".to_owned()),
    ];
    leaf.prop_recursive(5, 48, 3, |inner| {
        prop_oneof![
            (
                inner.clone(),
                prop_oneof![Just('+'), Just('-'), Just('*'), Just('/')],
                inner.clone()
            )
                .prop_map(|(x, op, y)| format!("({x} {op} {y})")),
            inner.clone().prop_map(|x| format!("-({x})")),
            (inner.clone(), inner.clone()).prop_map(|(x, y)| format!("max({x}, {y})")),
            inner.clone().prop_map(|x| format!("abs({x})")),
            inner.prop_map(|x| format!("cos({x})")),
        ]
    })
}

/// The same computation done directly in Rust, mirroring the grammar. Like
/// VRE, it rejects every non-finite intermediate value, so `max` cannot
/// hide a division by zero.
fn reference(text: &str, a: f64, b: f64) -> Option<f64> {
    // Evaluate with a tiny independent interpreter over the generated forms.
    fn go(s: &str, a: f64, b: f64) -> Option<f64> {
        step(s, a, b).filter(|v| v.is_finite())
    }
    fn step(s: &str, a: f64, b: f64) -> Option<f64> {
        let s = s.trim();
        if let Some(inner) = s.strip_prefix("-(").and_then(|r| r.strip_suffix(')')) {
            return go(inner, a, b).map(|v| -v);
        }
        for (name, f) in [
            ("abs(", f64::abs as fn(f64) -> f64),
            ("cos(", |x: f64| x.to_radians().cos()),
        ] {
            if let Some(inner) = s.strip_prefix(name).and_then(|r| r.strip_suffix(')')) {
                return go(inner, a, b).map(f);
            }
        }
        if let Some(inner) = s.strip_prefix("max(").and_then(|r| r.strip_suffix(')')) {
            let (x, y) = split(inner, ',')?;
            return Some(go(x, a, b)?.max(go(y, a, b)?));
        }
        if let Some(inner) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
            for op in ['+', '-', '*', '/'] {
                if let Some((x, y)) = split(inner, op) {
                    let (x, y) = (go(x, a, b)?, go(y, a, b)?);
                    return Some(match op {
                        '+' => x + y,
                        '-' => x - y,
                        '*' => x * y,
                        _ => x / y,
                    });
                }
            }
            return None;
        }
        match s {
            "a" => Some(a),
            "b" => Some(b),
            _ => s.parse().ok(),
        }
    }
    /// Split at the first top-level `sep` surrounded by the generator's spacing.
    fn split(s: &str, sep: char) -> Option<(&str, &str)> {
        let mut depth = 0i32;
        let bytes = s.as_bytes();
        for (i, c) in s.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ if c == sep && depth == 0 => {
                    let spaced = sep == ','
                        || (i > 0 && bytes[i - 1] == b' ' && bytes.get(i + 1) == Some(&b' '));
                    if spaced {
                        return Some((&s[..i], &s[i + 1..]));
                    }
                }
                _ => {}
            }
        }
        None
    }
    go(text, a, b).filter(|v| v.is_finite())
}

proptest! {
    /// Parsing and evaluation agree with an independent interpreter, and a
    /// non-finite result is always reported, never returned.
    #[test]
    fn expressions_evaluate_like_an_independent_interpreter(
        text in expression(),
        a in -10.0f64..10.0,
        b in 0.5f64..10.0,
    ) {
        let parsed = Expr::parse(&text);
        prop_assume!(parsed.is_ok());
        let lookup = |name: &str| match name { "a" => Some(a), "b" => Some(b), _ => None };
        let result = parsed.unwrap().eval(&lookup);
        match (result, reference(&text, a, b)) {
            (Ok(v), Some(expected)) => {
                let scale = expected.abs().max(1.0);
                prop_assert!((v - expected).abs() <= 1e-9 * scale, "{text}: {v} vs {expected}");
            }
            (Err(e), None) => prop_assert_eq!(e.code, ErrorCode::OutOfRange),
            (Ok(v), None) => prop_assert!(false, "{text}: {v} but the reference is not finite"),
            (Err(e), Some(expected)) => prop_assert!(false, "{text}: {e:?} but expected {expected}"),
        }
    }
}

/// The case that random testing found: `max` must not hide a division by
/// zero, here or in the reference.
#[test]
fn a_division_by_zero_inside_max_is_reported() {
    let text = "max((a / (a - a)), 0)";
    assert_eq!(reference(text, 0.0, 0.5), None);
    let lookup = |name: &str| (name == "a").then_some(0.0);
    let error = Expr::parse(text).unwrap().eval(&lookup).unwrap_err();
    assert_eq!(error.code, ErrorCode::OutOfRange);
}
