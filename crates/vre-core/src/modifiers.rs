//! Non-destructive layers in component space. Subdivision retains the original
//! control surface; editing a coarse layer replays all finer ones in order.
use crate::{Mesh, vcl::scalar};
use glam::Vec3;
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

pub(super) fn apply(
    mesh: &mut Mesh,
    layers: &[Modifier],
    params: &BTreeMap<String, f32>,
) -> Result<(), String> {
    if layers.is_empty() {
        return Ok(());
    }
    if layers.len() > 32 {
        return Err("at most 32 modifiers per part".into());
    }
    let mut mask = vec![false; mesh.positions.len()];
    for layer in layers {
        match *layer {
            Modifier::Subdivide => {
                if mesh.indices.len() > 37_500 {
                    return Err("subdivision exceeds part budget".into());
                }
                let mut edges = HashMap::new();
                let mut middle = |a: u32, b: u32| {
                    *edges.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        let mid = (Vec3::from_array(mesh.positions[a as usize])
                            + Vec3::from_array(mesh.positions[b as usize]))
                            * 0.5;
                        mesh.positions.push(mid.into());
                        mask.push(mask[a as usize] && mask[b as usize]);
                        (mesh.positions.len() - 1) as u32
                    })
                };
                let mut out = Vec::with_capacity(mesh.indices.len() * 4);
                for &[a, b, c] in &mesh.indices {
                    let (u, v, w) = (middle(a, b), middle(b, c), middle(c, a));
                    out.extend([[a, u, w], [b, v, u], [c, w, v], [u, v, w]]);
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
