//! Non-destructive layers in component space. Subdivision retains the original
//! control surface; editing a coarse layer replays all finer ones in order.
use crate::{Error, Result};
use crate::{
    Mesh,
    geometry::{MAX_COORDINATE, MAX_TRIANGLES, MAX_VERTICES},
    vcl::{scalar, vector},
};
use glam::{Quat, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Modifier {
    /// Repeat the current mesh and mask in local coordinates. Copy i rotates
    /// i * angle_degrees about center, then translates by i * step metres.
    Array {
        #[schemars(range(min = 2, max = 128))]
        count: u16,
        #[serde(default = "z_axis")]
        axis: Axis,
        #[serde(default = "origin")]
        center: [Value; 3],
        #[serde(default = "origin")]
        step: [Value; 3],
        #[serde(default = "zero")]
        angle_degrees: Value,
    },
    /// Split every triangle at each shared edge midpoint.
    Subdivide,
    /// Mask a ball in the current layer. Protected vertices remain fixed in following edits.
    Protect { center: [f32; 3], radius: f32 },
    /// Displace in a chosen direction with smooth compact falloff.
    Sculpt {
        center: [f32; 3],
        radius: f32,
        direction: [f32; 3],
        amount: Value,
    },
    /// Scale both axes perpendicular to axis, linearly along `[start, end]`.
    Taper {
        axis: Axis,
        start: f32,
        end: f32,
        factor: Value,
    },
    /// Signed offset in the XY projection from a piecewise linear guide.
    /// Each point is [coordinate along axis, delta in metres].
    Guide {
        along: Axis,
        move_axis: Axis,
        points: Vec<[f32; 2]>,
    },
}

fn z_axis() -> Axis {
    Axis::Z
}
fn zero() -> Value {
    Value::from(0)
}
fn origin() -> [Value; 3] {
    [zero(), zero(), zero()]
}

pub(super) fn apply(
    mesh: &mut Mesh,
    layers: &[Modifier],
    params: &BTreeMap<String, f32>,
    remaining_vertices: usize,
    remaining_triangles: usize,
) -> Result<()> {
    if layers.is_empty() {
        return Ok(());
    }
    if layers.len() > 32 {
        return Err(Error::limit("at most 32 modifiers per part"));
    }
    let mut mask = vec![false; mesh.positions.len()];
    for layer in layers {
        match *layer {
            Modifier::Array {
                count,
                axis,
                ref center,
                ref step,
                ref angle_degrees,
            } => {
                if !(2..=128).contains(&count) {
                    return Err("array needs 2..=128 copies including the source".into());
                }
                let copies = usize::from(count);
                let vertices = mesh.positions.len();
                let triangles = mesh.indices.len();
                // Include all earlier modifiers and previous arrays. Check by
                // division before reserving space or multiplying any counts.
                if vertices > MAX_VERTICES.min(remaining_vertices) / copies
                    || triangles > MAX_TRIANGLES.min(remaining_triangles) / copies
                {
                    return Err(Error::limit("array exceeds part or remaining scene budget"));
                }
                let center = vector(center, params)?;
                let step = vector(step, params)?;
                if center.abs().max_element() > MAX_COORDINATE
                    || step.abs().max_element() > MAX_COORDINATE
                {
                    return Err("array center or step out of range".into());
                }
                let angle = scalar(angle_degrees, params)? % 360.;
                if step == Vec3::ZERO && (1..copies).any(|i| (angle * i as f32) % 360. == 0.) {
                    return Err("array repeats an identical transform, adjust step or angle".into());
                }
                let axis = match axis {
                    Axis::X => Vec3::X,
                    Axis::Y => Vec3::Y,
                    Axis::Z => Vec3::Z,
                };
                mesh.positions.reserve((copies - 1) * vertices);
                mesh.indices.reserve((copies - 1) * triangles);
                mask.reserve((copies - 1) * vertices);
                for i in 1..copies {
                    // Transform the original each time to avoid cumulative drift.
                    let degrees = (angle * i as f32) % 360.;
                    let rotation = Quat::from_axis_angle(axis, degrees.to_radians());
                    let offset = step * i as f32;
                    let base = i * vertices;
                    mesh.positions.extend_from_within(..vertices);
                    for vertex in &mut mesh.positions[base..] {
                        let p = Vec3::from_array(*vertex);
                        let rotated = if degrees == 0. {
                            p
                        } else {
                            center + rotation * (p - center)
                        };
                        *vertex = (rotated + offset).into();
                    }
                    mesh.indices.extend_from_within(..triangles);
                    for face in &mut mesh.indices[i * triangles..] {
                        *face = face.map(|index| index + base as u32);
                    }
                    mask.extend_from_within(..vertices);
                }
            }
            Modifier::Subdivide => {
                if mesh.indices.len() > MAX_TRIANGLES.min(remaining_triangles) / 4 {
                    return Err(Error::limit("subdivision exceeds part budget"));
                }
                // Count shared edges once. A conservative 3 vertices per
                // triangle would incorrectly reject meshes near the budget.
                let mut edges = HashMap::new();
                let mut midpoints = Vec::new();
                let mut middle = |a: u32, b: u32| {
                    *edges.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        midpoints.push((a as usize, b as usize));
                        (mesh.positions.len() + midpoints.len() - 1) as u32
                    })
                };
                let mut out = Vec::with_capacity(mesh.indices.len() * 4);
                for &[a, b, c] in &mesh.indices {
                    let (u, v, w) = (middle(a, b), middle(b, c), middle(c, a));
                    out.extend([[a, u, w], [b, v, u], [c, w, v], [u, v, w]]);
                }
                if mesh.positions.len() + midpoints.len() > MAX_VERTICES.min(remaining_vertices) {
                    return Err(Error::limit(
                        "subdivision exceeds part or remaining scene vertex budget",
                    ));
                }
                for (a, b) in midpoints {
                    let mid = (Vec3::from_array(mesh.positions[a])
                        + Vec3::from_array(mesh.positions[b]))
                        * 0.5;
                    mesh.positions.push(mid.into());
                    mask.push(mask[a] && mask[b]);
                }
                mesh.indices = out;
            }
            Modifier::Protect { center, radius } | Modifier::Sculpt { center, radius, .. } => {
                let center = Vec3::from_array(center);
                if !center.is_finite() || !radius.is_finite() || radius <= 0. {
                    return Err("invalid brush center or radius".into());
                }
                let delta = if let Modifier::Sculpt {
                    direction, amount, ..
                } = layer
                {
                    Some(
                        Vec3::from_array(*direction)
                            .try_normalize()
                            .ok_or("invalid brush direction")?
                            * scalar(amount, params)?,
                    )
                } else {
                    None
                };
                for (p, protect) in mesh.positions.iter_mut().zip(mask.iter_mut()) {
                    if *protect {
                        continue;
                    }
                    let v = Vec3::from_array(*p);
                    let t = 1. - v.distance(center) / radius;
                    if t > 0. {
                        if let Some(delta) = delta {
                            *p = (v + delta * (t * t * (3. - 2. * t))).into();
                        } else {
                            *protect = true
                        }
                    }
                }
            }
            Modifier::Taper {
                axis,
                start,
                end,
                ref factor,
            } => {
                let factor = scalar(factor, params)?;
                if factor <= 0. || !start.is_finite() || !end.is_finite() || end <= start {
                    return Err("taper needs positive factor and increasing range".into());
                }
                for (p, protected) in mesh.positions.iter_mut().zip(&mask) {
                    if *protected {
                        continue;
                    }
                    let k = 1.
                        + (factor - 1.) * ((p[axis.index()] - start) / (end - start)).clamp(0., 1.);
                    for (i, c) in p.iter_mut().enumerate() {
                        if i != axis.index() {
                            *c *= k
                        }
                    }
                }
            }
            Modifier::Guide {
                along,
                move_axis,
                ref points,
            } => {
                if points.len() < 2
                    || points.len() > 256
                    || along == move_axis
                    || points.iter().flatten().any(|x| !x.is_finite())
                    || points.windows(2).any(|p| p[0][0] >= p[1][0])
                {
                    return Err(
                        "guide needs distinct axes and 2..256 strictly ordered points".into(),
                    );
                }
                for (p, protected) in mesh.positions.iter_mut().zip(&mask) {
                    let x = p[along.index()];
                    if *protected || x < points[0][0] || x > points[points.len() - 1][0] {
                        continue;
                    }
                    let i = points.partition_point(|q| q[0] < x).max(1);
                    let ([a, u], [b, v]) = (points[i - 1], points[i]);
                    p[move_axis.index()] += u + (v - u) * (x - a) / (b - a);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Mesh {
        Mesh {
            positions: vec![[2., 0., 0.], [2., 1., 0.], [2., 0., 1.]],
            indices: vec![[0, 1, 2]],
        }
    }

    #[test]
    fn array_rotates_about_local_center_then_translates_using_bound_parameters() {
        let layers: Vec<Modifier> = serde_json::from_value(json!([{
            "kind":"array","count":3,"center":["$pivot",0,0],"axis":"y",
            "step":[0,{"param":"rise","scale":0.5},0],"angle_degrees":"$turn"
        }]))
        .unwrap();
        let params = BTreeMap::from([
            ("pivot".into(), 1.),
            ("turn".into(), 90.),
            ("rise".into(), 1.),
        ]);
        let mut mesh = sample();
        apply(&mut mesh, &layers, &params, 9, 3).unwrap();
        assert_eq!(mesh.indices, vec![[0, 1, 2], [3, 4, 5], [6, 7, 8]]);
        assert_eq!(mesh.positions[..3], sample().positions);
        assert!(Vec3::from_array(mesh.positions[3]).abs_diff_eq(Vec3::new(1., 0.5, -1.), 1e-6));
        assert!(Vec3::from_array(mesh.positions[6]).abs_diff_eq(Vec3::new(0., 1., 0.), 1e-6));
        // The original face normal points to +X and rotates to -Z in copy 1.
        let [a, b, c] = mesh.indices[1].map(|i| Vec3::from_array(mesh.positions[i as usize]));
        assert!((b - a).cross(c - a).abs_diff_eq(-Vec3::Z, 1e-6));
    }

    #[test]
    fn arrays_copy_masks_and_later_edits_can_reach_one_copy() {
        let layers: Vec<Modifier> = serde_json::from_value(json!([
            {"kind":"protect","center":[2,0,0],"radius":0.1},
            {"kind":"array","count":2,"step":[3,0,0]},
            {"kind":"subdivide"},
            {"kind":"sculpt","center":[5,0,0],"radius":2,"direction":[0,0,1],"amount":1}
        ]))
        .unwrap();
        let mut mesh = sample();
        apply(&mut mesh, &layers, &BTreeMap::new(), 12, 8).unwrap();
        assert_eq!(mesh.indices.len(), 8);
        assert_eq!(mesh.positions.len(), 12);
        assert_eq!(mesh.positions[..3], sample().positions);
        assert_eq!(mesh.positions[3], [5., 0., 0.]);
        assert_eq!(mesh.positions[4], [5., 1., 0.5]);
    }

    #[test]
    fn arrays_check_remaining_scene_and_part_budgets_before_expanding() {
        let layers: Vec<Modifier> = serde_json::from_value(json!([
            {"kind":"array","count":3,"step":[2,0,0]}
        ]))
        .unwrap();
        for (v, t) in [(8, 3), (9, 2)] {
            let mut mesh = sample();
            let error = apply(&mut mesh, &layers, &BTreeMap::new(), v, t).unwrap_err();
            assert!(error.message.contains("budget"));
            assert_eq!(error.code, crate::ErrorCode::LimitExceeded);
            assert_eq!(mesh, sample());
        }
        let mut mesh = sample();
        mesh.indices.resize(MAX_TRIANGLES / 3 + 1, [0, 1, 2]);
        let error = apply(&mut mesh, &layers, &BTreeMap::new(), 500_000, 500_000).unwrap_err();
        assert!(error.message.contains("budget"));
        assert_eq!(error.code, crate::ErrorCode::LimitExceeded);
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices.len(), MAX_TRIANGLES / 3 + 1);
    }

    #[test]
    fn subdivision_accounts_for_shared_edges_after_an_array() {
        let mut mesh = sample();
        mesh.positions.push([2., 1., 1.]);
        mesh.indices.push([2, 1, 3]);
        let layers: Vec<Modifier> = serde_json::from_value(json!([
            {"kind":"array","count":2,"step":[1,0,0]},
            {"kind":"subdivide"}
        ]))
        .unwrap();
        let mut rejected = mesh.clone();
        let error = apply(&mut rejected, &layers, &BTreeMap::new(), 17, 16).unwrap_err();
        assert!(error.message.contains("vertex budget"));
        assert_eq!(error.code, crate::ErrorCode::LimitExceeded);
        assert_eq!(rejected.positions.len(), 8);
        apply(&mut mesh, &layers, &BTreeMap::new(), 18, 16).unwrap();
        assert_eq!(mesh.positions.len(), 18);
        assert_eq!(mesh.indices.len(), 16);
    }

    #[test]
    fn arrays_reject_invalid_or_duplicate_transforms() {
        for layer in [
            json!({"kind":"array","count":1,"step":[1,0,0]}),
            json!({"kind":"array","count":129,"step":[1,0,0]}),
            json!({"kind":"array","count":3}),
            json!({"kind":"array","count":3,"angle_degrees":180}),
            json!({"kind":"array","count":2,"angle_degrees":"$missing"}),
            json!({"kind":"array","count":2,"step":[0,0,10001]}),
        ] {
            let mut mesh = sample();
            let layer = serde_json::from_value(layer).unwrap();
            assert!(apply(&mut mesh, &[layer], &BTreeMap::new(), 500_000, 500_000).is_err());
            assert_eq!(mesh, sample());
        }
    }
}
