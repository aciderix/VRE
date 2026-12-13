//! Lower declared parts straight down, along −Y, until each rests on the
//! first surface below it. The result is an edit to preview and apply, so the
//! project changes only when an agent commits it, and undo reverses it.
use crate::Edit;
use glam::{DVec2, DVec3, Mat4, Vec3};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::{Change, Error, Project, Result};

/// Arguments of `settle`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Settle {
    /// Declared parts to lower, 1 to 256. Each moves with its descendants.
    pub parts: Vec<String>,
    /// Largest drop in metres, above 0 and at most 1. Default 0.1.
    #[serde(default = "max_drop")]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub max_drop_m: f64,
    /// Gap left above the support in metres, from 0 to 0.01 and below
    /// `max_drop_m`. Default 0.0005, a touch for `assembly` at its default
    /// tolerance.
    #[serde(default = "clearance")]
    #[schemars(range(min = 0.0, max = 0.01))]
    pub clearance_m: f64,
}

fn max_drop() -> f64 {
    0.1
}

fn clearance() -> f64 {
    0.0005
}

const MAX_PARTS: usize = 256;
const EPSILON: f64 = 1e-7;

struct Triangle {
    part: usize,
    p: [DVec3; 3],
    lo: DVec3,
    hi: DVec3,
}

fn plan(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Height of triangle `t` above the plan point `q`, if `q` lies inside its
/// plan projection.
fn height(t: &[DVec3; 3], q: DVec2) -> Option<f64> {
    let [a, b, c] = t.map(plan);
    let area = cross(b - a, c - a);
    if area.abs() < 1e-14 {
        return None;
    }
    let u = cross(b - q, c - q) / area;
    let v = cross(c - q, a - q) / area;
    let w = 1. - u - v;
    (u >= -1e-12 && v >= -1e-12 && w >= -1e-12).then(|| u * t[0].y + v * t[1].y + w * t[2].y)
}

/// Vertical gaps, moving minus fixed, over the plan overlap of two
/// triangles: the least with its point on the fixed triangle, and the
/// greatest. A planar gap is linear over the convex overlap, so its extremes
/// lie at a vertex of one triangle inside the other or where two edges cross.
fn gaps(moving: &[DVec3; 3], fixed: &[DVec3; 3]) -> Option<(f64, DVec3, f64)> {
    let mut least: Option<(f64, DVec3)> = None;
    let mut greatest = f64::NEG_INFINITY;
    let mut note = |gap: f64, point: DVec3| {
        if least.is_none_or(|(g, _)| gap < g) {
            least = Some((gap, point));
        }
        greatest = greatest.max(gap);
    };
    for v in moving {
        if let Some(y) = height(fixed, plan(*v)) {
            note(v.y - y, DVec3::new(v.x, y, v.z));
        }
    }
    for w in fixed {
        if let Some(y) = height(moving, plan(*w)) {
            note(y - w.y, *w);
        }
    }
    for i in 0..3 {
        let (a, b) = (moving[i], moving[(i + 1) % 3]);
        for j in 0..3 {
            let (c, d) = (fixed[j], fixed[(j + 1) % 3]);
            let (r, s) = (plan(b) - plan(a), plan(d) - plan(c));
            let denom = cross(r, s);
            if denom.abs() < 1e-14 {
                continue;
            }
            let q = plan(c) - plan(a);
            let (t, u) = (cross(q, s) / denom, cross(q, r) / denom);
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                let (top, bottom) = (a.lerp(b, t), c.lerp(d, u));
                note(top.y - bottom.y, bottom);
            }
        }
    }
    least.map(|(gap, point)| (gap, point, greatest))
}

enum Outcome {
    Drop { gap: f64, support: usize, point: DVec3 },
    Touching(usize),
    NoSupport,
}

/// The first contact of the `moving` parts lowered along −Y against every
/// other mesh part, within `max_drop` metres.
fn first_contact(triangles: &[Triangle], moving: &BTreeSet<usize>, max_drop: f64) -> Outcome {
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for t in triangles.iter().filter(|t| moving.contains(&t.part)) {
        lo = lo.min(t.lo);
        hi = hi.max(t.hi);
    }
    let mut best: Option<(f64, usize, DVec3)> = None;
    let candidates: Vec<&Triangle> = triangles
        .iter()
        .filter(|s| {
            !moving.contains(&s.part)
                && s.lo.x <= hi.x
                && s.hi.x >= lo.x
                && s.lo.z <= hi.z
                && s.hi.z >= lo.z
                && s.lo.y <= hi.y
                && s.hi.y >= lo.y - max_drop
        })
        .collect();
    for m in triangles.iter().filter(|t| moving.contains(&t.part)) {
        for s in &candidates {
            if s.lo.x > m.hi.x || s.hi.x < m.lo.x || s.lo.z > m.hi.z || s.hi.z < m.lo.z {
                continue;
            }
            let Some((least, point, greatest)) = gaps(&m.p, &s.p) else {
                continue;
            };
            if greatest < -EPSILON {
                continue; // The fixed triangle is above this one.
            }
            if least < -EPSILON {
                return Outcome::Touching(s.part); // They already cross.
            }
            if best.is_none_or(|(gap, _, _)| least < gap) {
                best = Some((least.max(0.), s.part, point));
            }
        }
    }
    match best {
        Some((gap, support, point)) if gap <= max_drop => Outcome::Drop {
            gap,
            support,
            point,
        },
        _ => Outcome::NoSupport,
    }
}

/// A position component moved by `delta` metres: a number stays a number, an
/// expression or a control reference becomes an expression.
fn shifted(value: &Value, delta: f64) -> Value {
    let sign = if delta < 0. { '-' } else { '+' };
    let amount = (delta.abs() * 1e6).round() / 1e6;
    match value {
        Value::Number(n) => json!((((n.as_f64().unwrap_or(0.) + delta) * 1e6).round() / 1e6)),
        Value::String(s) if s.starts_with('=') => json!(format!("{s} {sign} {amount}")),
        Value::String(s) if s.starts_with('$') => json!(format!("={} {sign} {amount}", &s[1..])),
        other => other.clone(),
    }
}

/// Propose an edit that lowers each named part, with its descendants, until
/// it rests `clearance_m` above the first surface below it.
pub fn propose(project: &Project, settle: &Settle) -> Result<Value> {
    if !(1..=MAX_PARTS).contains(&settle.parts.len()) {
        return Err(Error::range(format!("parts needs 1 to {MAX_PARTS} IDs")).with_target("parts"));
    }
    if !(settle.max_drop_m > 0. && settle.max_drop_m <= 1.) {
        return Err(Error::range("max_drop_m must be above 0 and at most 1").with_target("max_drop_m"));
    }
    if !(0.0..=0.01).contains(&settle.clearance_m) || settle.clearance_m >= settle.max_drop_m {
        return Err(Error::range("clearance_m must be from 0 to 0.01 and below max_drop_m")
            .with_target("clearance_m"));
    }
    let doc = project.document();
    let values = doc.values()?;
    let instances = doc.instances(&values)?;
    let scene = project.scene()?;
    let index: BTreeMap<&str, usize> =
        scene.parts.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
    let mut children: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, part) in scene.parts.iter().enumerate() {
        if let Some(&parent) = part.parent.as_deref().and_then(|p| index.get(p)) {
            children.entry(parent).or_default().push(i);
        }
    }
    let mut triangles = Vec::new();
    for (part, p) in scene.parts.iter().enumerate() {
        let Some(mesh) = &p.mesh else { continue };
        for face in &mesh.indices {
            let Some(corners) = face
                .iter()
                .map(|&i| mesh.positions.get(i as usize).map(|v| DVec3::from_array(v.map(f64::from))))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let p = [corners[0], corners[1], corners[2]];
            let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            triangles.push(Triangle { part, p, lo, hi });
        }
    }

    let mut seen = BTreeSet::new();
    let mut changes = Vec::new();
    let mut moved = Vec::new();
    let mut skipped = Vec::new();
    for id in &settle.parts {
        if !seen.insert(id.as_str()) {
            return Err(Error::document(format!("{id} is listed twice")).with_target(id));
        }
        let node = doc
            .parts
            .iter()
            .find(|n| &n.id == id)
            .ok_or_else(|| Error::not_found("declared part", id))?;
        let copies = instances.iter().filter(|i| i.node.id == *id).count();
        if copies != 1 || !index.contains_key(id.as_str()) {
            skipped.push(json!({"id": id, "reason": "repeated",
                "detail": format!("the declaration builds {copies} parts; settle each copy by hand or declare it separately")}));
            continue;
        }
        let mut moving = BTreeSet::new();
        let mut pending = vec![index[id.as_str()]];
        while let Some(i) = pending.pop() {
            if moving.insert(i) {
                pending.extend(children.get(&i).into_iter().flatten());
            }
        }
        if !triangles.iter().any(|t| moving.contains(&t.part)) {
            skipped.push(json!({"id": id, "reason": "no_mesh"}));
            continue;
        }
        let (gap, support, point) = match first_contact(&triangles, &moving, settle.max_drop_m) {
            Outcome::Drop { gap, support, point } => (gap, support, point),
            Outcome::Touching(other) => {
                skipped.push(json!({"id": id, "reason": "touching", "support": scene.parts[other].id}));
                continue;
            }
            Outcome::NoSupport => {
                skipped.push(json!({"id": id, "reason": "no_support",
                    "detail": format!("nothing below within {} m", settle.max_drop_m)}));
                continue;
            }
        };
        let drop = gap - settle.clearance_m;
        if drop <= 1e-6 {
            skipped.push(json!({"id": id, "reason": "resting", "gap_m": gap,
                "support": scene.parts[support].id}));
            continue;
        }
        let parent = match &node.parent {
            Some(parent) => doc.world_transform(parent)?,
            None => Mat4::IDENTITY,
        };
        let local = parent
            .inverse()
            .transform_vector3(Vec3::new(0., -drop as f32, 0.));
        let mut part = node.clone();
        for (axis, delta) in local.to_array().into_iter().enumerate() {
            if delta.abs() > 5e-7 {
                part.position[axis] = shifted(&part.position[axis], f64::from(delta));
            }
        }
        changes.push(Change::Put {
            part: Box::new(part),
        });
        moved.push(json!({"id": id, "drop_m": drop, "gap_m": gap,
            "support": scene.parts[support].id, "point_m": point.to_array()}));
    }
    let edit = (!changes.is_empty()).then(|| Edit {
        revision: project.revision(),
        label: format!("Settle {} parts on their supports", changes.len()),
        changes,
    });
    Ok(json!({
        "edit": edit, "moved": moved, "skipped": skipped,
        "note": "Each part is lowered along -Y against the current scene, the other listed parts included. Preview, then apply; undo reverses it. A part driven by a control keeps the offset at other values.",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(parts: Value) -> Project {
        let doc: vre_core::Document = serde_json::from_value(json!({
            "version": 1, "id": "yard", "name": "Yard", "brief": "",
            "parts": parts
        }))
        .unwrap();
        Project::new(doc).unwrap()
    }

    fn slab(id: &str, y: f64, extra: Value) -> Value {
        let mut part = json!({"id": id, "name": id,
            "shape": {"kind": "box", "size": [1.0, 0.2, 1.0]}, "position": [0, y, 0]});
        if let (Some(target), Some(fields)) = (part.as_object_mut(), extra.as_object()) {
            target.extend(fields.clone());
        }
        part
    }

    #[test]
    fn a_floating_part_comes_to_rest_and_the_edit_round_trips() {
        let mut yard = project(json!([
            slab("ground", 0.0, json!({})),
            // 5 cm above the ground's top face, turned and under a raised parent.
            {"id": "frame", "name": "Frame", "position": [0, 0.3, 0], "rotation": [0, 30, 0]},
            slab("leaf", "=0.0 + 0.0".parse::<String>().map(|_| 0.0).unwrap(), json!({"parent": "frame",
                "shape": {"kind": "box", "size": [0.2, 0.02, 0.2]}, "position": [0.1, "=-0.04", 0]})),
            // Lands on the leaf if both are listed: settled against the current scene.
            slab("lamp", 1.0, json!({"shape": {"kind": "box", "size": [0.1, 0.1, 0.1]}, "position": [3, 1, 0]})),
        ]));
        let report = propose(
            &yard,
            &Settle {
                parts: vec!["leaf".into(), "lamp".into()],
                max_drop_m: 0.1,
                clearance_m: 0.0005,
            },
        )
        .unwrap();
        let moved = &report["moved"][0];
        assert_eq!(moved["id"], "leaf");
        assert_eq!(moved["support"], "ground");
        assert!((moved["gap_m"].as_f64().unwrap() - 0.05).abs() < 1e-5, "{report}");
        assert_eq!(report["skipped"][0]["id"], "lamp");
        assert_eq!(report["skipped"][0]["reason"], "no_support");
        let edit: Edit = serde_json::from_value(report["edit"].clone()).unwrap();
        // The expression keeps its form and gains the drop.
        let Change::Put { part } = &edit.changes[0] else {
            panic!("{report}")
        };
        assert_eq!(part.position[1], json!("=-0.04 - 0.0495"));
        edit.commit(&mut yard).unwrap();
        let again = propose(
            &yard,
            &Settle {
                parts: vec!["leaf".into()],
                max_drop_m: 0.1,
                clearance_m: 0.0005,
            },
        )
        .unwrap();
        assert_eq!(again["skipped"][0]["reason"], "resting", "{again}");
        let gap = again["skipped"][0]["gap_m"].as_f64().unwrap();
        assert!((gap - 0.0005).abs() < 1e-5, "{gap}");
    }

    #[test]
    fn touching_parts_stay_and_bad_arguments_name_their_field() {
        let yard = project(json!([
            slab("ground", 0.0, json!({})),
            slab("post", 0.15, json!({"shape": {"kind": "box", "size": [0.1, 0.1, 0.1]}})),
        ]));
        let report = propose(
            &yard,
            &Settle {
                parts: vec!["post".into()],
                max_drop_m: 0.1,
                clearance_m: 0.0005,
            },
        )
        .unwrap();
        assert_eq!(report["skipped"][0]["reason"], "touching", "{report}");
        assert_eq!(report["edit"], Value::Null);
        for (settle, field) in [
            (
                Settle {
                    parts: vec![],
                    max_drop_m: 0.1,
                    clearance_m: 0.0,
                },
                "parts",
            ),
            (
                Settle {
                    parts: vec!["post".into()],
                    max_drop_m: 0.0,
                    clearance_m: 0.0,
                },
                "max_drop_m",
            ),
            (
                Settle {
                    parts: vec!["post".into()],
                    max_drop_m: 0.1,
                    clearance_m: 0.02,
                },
                "clearance_m",
            ),
        ] {
            let error = propose(&yard, &settle).unwrap_err();
            assert_eq!(error.target.as_deref(), Some(field), "{error:?}");
        }
        let missing = propose(
            &yard,
            &Settle {
                parts: vec!["ghost".into()],
                max_drop_m: 0.1,
                clearance_m: 0.0,
            },
        )
        .unwrap_err();
        assert_eq!(missing.code, vre_core::ErrorCode::NotFound);
        assert_eq!(missing.target.as_deref(), Some("ghost"));
    }
}
