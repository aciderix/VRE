//! VCL parametric solids and surfaces. Inputs are in metres, right-handed with +Y up.
//! Each solid is an indexed, outward-wound mesh. Repetitions preserve the
//! independent shells of their source instead of silently unioning them.
use crate::{Error, Mesh, Result};

use glam::{Quat, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

mod patch;
mod profile;
mod sweep;
mod vector;
mod volume;
pub use volume::Ellipsoid;
#[cfg(test)]
mod tests;

pub(crate) const MAX_TRIANGLES: usize = 150_000;
pub(crate) const MAX_VERTICES: usize = 3 * MAX_TRIANGLES;
pub(crate) const MAX_COORDINATE: f32 = 10_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    /// Editable implicit brush field. Resolution counts cells on the longest axis.
    Volume {
        resolution: u16,
        strokes: Vec<Ellipsoid>,
    },
    /// Explicit CCW triangles for measured surfaces, including open boundaries.
    Surface {
        positions: Vec<[f32; 3]>,
        indices: Vec<[u32; 3]>,
    },
    /// Open bicubic Bézier surface. The 4×4 controls are row-major (U fastest).
    /// Both segment counts are in 2..=128. Front faces point along dU × dV.
    BezierPatch {
        control_points: [[f32; 3]; 16],
        #[schemars(range(min = 2, max = 128))]
        u_segments: u16,
        #[schemars(range(min = 2, max = 128))]
        v_segments: u16,
    },
    /// Convex XY extrusion with equal 45° chamfers on both caps.
    Bevel {
        #[schemars(length(min = 3, max = 256))]
        profile: Vec<[f32; 2]>,
        depth: f32,
        width: f32,
    },
    /// Sweep a simple polygon along a path. Up defines the initial local +Y.
    ProfileSweep {
        #[schemars(length(min = 3, max = 256))]
        profile: Vec<[f32; 2]>,
        #[schemars(length(min = 2, max = 2048))]
        path: Vec<[f32; 3]>,
        up: [f32; 3],
        #[serde(default = "one")]
        #[schemars(range(min = 1, max = 64))]
        subdivisions: u16,
        #[serde(default)]
        closed: bool,
    },
    /// One closed SVG path reflected from drawing Y-down to local Y-up.
    VectorRelief {
        /// Editable path data, including initial M and final Z.
        #[schemars(length(min = 1, max = 32768))]
        d: String,
        /// Metres per drawing unit.
        scale: f32,
        /// Maximum curve flattening deviation in metres before f32 rounding.
        tolerance: f32,
        /// Extrusion length along local +Z, in metres.
        depth: f32,
        /// Optional 45-degree chamfer width in metres, convex outlines only.
        #[serde(default)]
        bevel: f32,
    },
    /// Round wire sweeping one SVG path reflected from drawing Y-down to local Y-up.
    VectorWire {
        /// Editable path data. Z closes the wire.
        #[schemars(length(min = 1, max = 32768))]
        d: String,
        /// Metres per drawing unit.
        scale: f32,
        /// Maximum curve flattening deviation in metres before f32 rounding.
        tolerance: f32,
        /// Initial radius in metres.
        radius: f32,
        /// Optional final radius for a tapered open wire, in metres.
        #[serde(default)]
        end_radius: Option<f32>,
        #[serde(default = "eight")]
        #[schemars(range(min = 3, max = 128))]
        segments: u16,
    },
    /// Simple XY outline, implicitly closed. Extrudes from Z=0 toward +Z.
    Extrude { profile: Vec<[f32; 2]>, depth: f32 },
    /// Closed cross-section of [radius, z] points, revolved around +Z.
    Lathe {
        profile: Vec<[f32; 2]>,
        segments: u16,
    },
    /// Sweep a round section along an open or closed path. More than one
    /// subdivision per span interpolates a Catmull–Rom spline.
    Sweep {
        path: Vec<[f32; 3]>,
        radius: f32,
        #[serde(default)]
        end_radius: Option<f32>,
        #[serde(default = "eight")]
        segments: u16,
        #[serde(default = "one")]
        subdivisions: u16,
        #[serde(default)]
        closed: bool,
    },
    /// A faceted stone with a flat table, staggered crown, girdle and pavilion.
    Gem {
        radius: f32,
        depth: f32,
        #[serde(default = "eight")]
        sides: u16,
    },
    /// A periodic wire in XY. Lift staggers alternate crossings along Z.
    Rosette {
        petals: u16,
        radius: f32,
        amplitude: f32,
        wire_radius: f32,
        #[serde(default)]
        lift: f32,
    },
    /// Place rigid copies at the midpoints of equal arc-length intervals.
    /// Local X follows the tangent. Local Z follows the transported up direction.
    PathArray {
        motif: Box<Shape>,
        #[schemars(range(min = 1, max = 128))]
        count: u16,
        #[schemars(length(min = 2, max = 2048))]
        path: Vec<[f32; 3]>,
        up: [f32; 3],
        #[serde(default = "one")]
        #[schemars(range(min = 1, max = 64))]
        subdivisions: u16,
        #[serde(default)]
        closed: bool,
    },
    /// A faceted low relief: a fan from a raised `front` point to a closed
    /// outline and a fan from a `back` point behind it. The outline runs
    /// counterclockwise seen from +Z and must be star-shaped around both
    /// points' XY positions; it may leave the XY plane, as along a folded leaf.
    Relief {
        #[schemars(length(min = 3, max = 256))]
        outline: Vec<[f32; 3]>,
        front: [f32; 3],
        back: [f32; 3],
    },
    /// Translate the motif by offset, then repeat about Z in equal steps.
    Radial {
        motif: Box<Shape>,
        count: u16,
        #[serde(default)]
        offset: [f32; 3],
        #[serde(default)]
        phase_degrees: f32,
    },
}

fn one() -> u16 {
    1
}
fn eight() -> u16 {
    8
}

fn positive(length: f32, field: &str) -> Result<()> {
    if length > 0.0 && length <= MAX_COORDINATE {
        Ok(())
    } else {
        Err(Error::range(format!(
            "{field} must be positive and at most {MAX_COORDINATE} m"
        ))
        .with_target(field))
    }
}

fn reserve(vertices: usize, triangles: usize, limit: usize) -> Result<Mesh> {
    if triangles > limit {
        return Err(Error::limit(format!(
            "shape exceeds budget of {MAX_TRIANGLES} triangles including repetitions"
        )));
    }
    Ok(Mesh {
        positions: Vec::with_capacity(vertices),
        indices: Vec::with_capacity(triangles),
    })
}

/// Join a pair of CCW rings. A radius-zero ring shares one pole vertex.
fn bridge(mesh: &mut Mesh, a: u32, b: u32, count: u32, a_pole: bool, b_pole: bool) {
    for i in 0..count {
        let j = (i + 1) % count;
        if !a_pole {
            mesh.indices
                .push([a + i, a + j, if b_pole { b } else { b + j }]);
        }
        if !b_pole {
            mesh.indices
                .push([if a_pole { a } else { a + i }, b + j, b + i]);
        }
    }
}

fn circle(mesh: &mut Mesh, segments: u32, radius: f32, z: f32, phase: f32) -> u32 {
    let start = mesh.positions.len() as u32;
    if radius == 0.0 {
        mesh.positions.push([0.0, 0.0, z]);
    } else {
        for i in 0..segments {
            let (s, c) = (TAU * (i as f32 + phase) / segments as f32).sin_cos();
            mesh.positions.push([radius * c, radius * s, z]);
        }
    }
    start
}

/// Two fans over one outline. Each triangle of either fan must face its own
/// side when projected on XY, which holds exactly when the outline runs
/// counterclockwise and is star-shaped around the point.
fn relief(outline: &[[f32; 3]], front: [f32; 3], back: [f32; 3], limit: usize) -> Result<Mesh> {
    let n = outline.len();
    if !(3..=256).contains(&n) {
        return Err(Error::range("a relief outline needs 3 to 256 points").with_target("outline"));
    }
    if front[2] <= back[2] {
        return Err(
            Error::invalid("a relief's front point must lie above its back point along Z")
                .with_target("front"),
        );
    }
    let projected = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        if projected(front, a, b) <= 0.0 || projected(back, a, b) <= 0.0 {
            return Err(Error::invalid(
                "a relief outline must run counterclockwise and be star-shaped around both points",
            )
            .with_target("outline")
            .with_details(serde_json::json!({"edge": i})));
        }
    }
    let mut mesh = reserve(n + 2, 2 * n, limit)?;
    mesh.positions.push(front);
    mesh.positions.push(back);
    mesh.positions.extend_from_slice(outline);
    for i in 0..n as u32 {
        let (a, b) = (2 + i, 2 + (i + 1) % n as u32);
        mesh.indices.push([0, a, b]);
        mesh.indices.push([1, b, a]);
    }
    Ok(mesh)
}

/// Build and validate local geometry before it can enter the scene.
pub fn build(shape: &Shape) -> Result<Mesh> {
    let mesh = generate(shape, MAX_TRIANGLES, 0)?;
    for &p in &mesh.positions {
        if p.iter().any(|x| !x.is_finite() || x.abs() > MAX_COORDINATE) {
            return Err("non-finite or out-of-range vertex".into());
        }
    }
    for &[a, b, c] in &mesh.indices {
        let [a, b, c] = [a, b, c].map(|i| Vec3::from_array(mesh.positions[i as usize]));
        let area = (b - a).cross(c - a).length_squared();
        if area == 0.0 || !area.is_finite() {
            return Err("degenerate triangle, check shape dimensions".into());
        }
    }
    Ok(mesh)
}

fn generate(shape: &Shape, limit: usize, nesting: usize) -> Result<Mesh> {
    match shape {
        Shape::Volume {
            resolution,
            strokes,
        } => volume::mesh(*resolution, strokes, limit),
        Shape::Surface { positions, indices } => {
            if positions.len() < 3
                || positions.len() > MAX_VERTICES
                || indices.is_empty()
                || indices.len() > limit
            {
                return Err(Error::limit(
                    "surface requires 3..=450000 vertices and 1..=150000 triangles within the repetition budget",
                ));
            }
            if indices
                .iter()
                .flatten()
                .any(|&i| i as usize >= positions.len())
            {
                return Err("surface triangle index out of bounds".into());
            }
            Ok(Mesh {
                positions: positions.clone(),
                indices: indices.clone(),
            })
        }
        Shape::BezierPatch {
            control_points,
            u_segments,
            v_segments,
        } => patch::tessellate(control_points, *u_segments, *v_segments, limit),
        Shape::Bevel {
            profile,
            depth,
            width,
        } => profile::bevel(profile, *depth, *width, limit),
        Shape::ProfileSweep {
            profile,
            path,
            up,
            subdivisions,
            closed,
        } => sweep::polygon(profile, path, *up, *subdivisions, *closed, limit),
        Shape::VectorRelief {
            d,
            scale,
            tolerance,
            depth,
            bevel,
        } => {
            let outline = vector::flatten(d, *scale, *tolerance, 256)?.outline()?;
            if *bevel == 0. {
                profile::extrude(&outline, *depth, limit)
            } else {
                profile::bevel(&outline, *depth, *bevel, limit)
            }
        }
        Shape::VectorWire {
            d,
            scale,
            tolerance,
            radius,
            end_radius,
            segments,
        } => {
            let path = vector::flatten(d, *scale, *tolerance, 2048)?;
            let points: Vec<_> = path.points.into_iter().map(|[x, y]| [x, y, 0.]).collect();
            sweep::tube(
                &points,
                *radius,
                *end_radius,
                *segments,
                1,
                path.closed,
                limit,
            )
        }
        Shape::Extrude { profile, depth } => profile::extrude(profile, *depth, limit),
        Shape::Lathe { profile, segments } => profile::lathe(profile, u32::from(*segments), limit),
        Shape::Sweep {
            path,
            radius,
            end_radius,
            segments,
            subdivisions,
            closed,
        } => sweep::tube(
            path,
            *radius,
            *end_radius,
            *segments,
            *subdivisions,
            *closed,
            limit,
        ),
        Shape::Gem {
            radius,
            depth,
            sides,
        } => {
            positive(*radius, "radius")?;
            positive(*depth, "depth")?;
            if !(3..=128).contains(sides) {
                return Err("gem sides must be in 3..=128".into());
            }
            let n = u32::from(*sides);
            let mut mesh = reserve(4 * n as usize + 2, 8 * n as usize, limit)?;
            let tip = circle(&mut mesh, n, 0.0, -0.55 * depth, 0.0);
            let rim = circle(&mut mesh, n, *radius, -0.05 * depth, 0.0);
            let belt = circle(&mut mesh, n, *radius, 0.05 * depth, 0.0);
            let crown = circle(&mut mesh, n, 0.72 * radius, 0.34 * depth, 0.5);
            let table = circle(&mut mesh, n, 0.42 * radius, 0.45 * depth, 0.0);
            let top = circle(&mut mesh, n, 0.0, 0.45 * depth, 0.0);
            bridge(&mut mesh, tip, rim, n, true, false);
            bridge(&mut mesh, rim, belt, n, false, false);
            // Join each crown vertex to its nearest two points on each
            // neighbouring ring, so even low-sided gems have crisp facets.
            for i in 0..n {
                let j = (i + 1) % n;
                mesh.indices.extend([
                    [belt + i, belt + j, crown + i],
                    [crown + i, belt + j, crown + j],
                ]);
            }
            bridge(&mut mesh, crown, table, n, false, false);
            bridge(&mut mesh, table, top, n, false, true);
            Ok(mesh)
        }
        Shape::Rosette {
            petals,
            radius,
            amplitude,
            wire_radius,
            lift,
        } => {
            positive(*radius, "radius")?;
            positive(*wire_radius, "wire_radius")?;
            if !(2..=64).contains(petals)
                || !amplitude.is_finite()
                || amplitude.abs() + wire_radius >= *radius
            {
                return Err(
                    "rosette requires 2..=64 petals and |amplitude| + wire_radius < radius".into(),
                );
            }
            let samples = 24 * usize::from(*petals);
            let mut path = Vec::with_capacity(samples);
            for i in 0..samples {
                let angle = TAU * i as f32 / samples as f32;
                let (s, c) = (angle * f32::from(*petals)).sin_cos();
                let r = radius + amplitude * c;
                path.push([r * angle.cos(), r * angle.sin(), lift * s]);
            }
            sweep::tube(&path, *wire_radius, None, 8, 1, true, limit)
        }
        Shape::Relief {
            outline,
            front,
            back,
        } => relief(outline, *front, *back, limit),
        Shape::PathArray {
            motif,
            count,
            path,
            up,
            subdivisions,
            closed,
        } => {
            if nesting >= 2 {
                return Err(
                    Error::limit("at most two nested repetitions").with_target("path_array")
                );
            }
            if !(1..=128).contains(count) {
                return Err(
                    Error::range("path_array count must be in 1..=128").with_target("count")
                );
            }
            let n = usize::from(*count);
            let source = generate(motif, limit / n, nesting + 1)?;
            if source.positions.len() * n > MAX_VERTICES {
                return Err(Error::limit("path array exceeds vertex budget").with_target("motif"));
            }
            let mut mesh = reserve(source.positions.len() * n, source.indices.len() * n, limit)?;
            let placements = sweep::placements(path, *up, *subdivisions, *closed, n)
                .map_err(|error| error.or_target("path"))?;
            for (position, rotation) in placements {
                let base = mesh.positions.len() as u32;
                mesh.positions.extend(
                    source
                        .positions
                        .iter()
                        .map(|&v| (position + rotation * Vec3::from(v)).to_array()),
                );
                mesh.indices
                    .extend(source.indices.iter().map(|tri| tri.map(|i| i + base)));
            }
            Ok(mesh)
        }
        Shape::Radial {
            motif,
            count,
            offset,
            phase_degrees,
        } => {
            if nesting >= 2 || !(1..=128).contains(count) {
                return Err("radial allows up to two nested levels with 1..=128 repeats".into());
            }
            let n = usize::from(*count);
            let source = generate(motif, limit / n, nesting + 1)?;
            if source.positions.len() * n > MAX_VERTICES {
                return Err(Error::limit("radial shape exceeds vertex budget"));
            }
            let mut mesh = reserve(source.positions.len() * n, source.indices.len() * n, limit)?;
            let offset = Vec3::from_array(*offset);
            for i in 0..n {
                let angle = phase_degrees.to_radians() + TAU * i as f32 / n as f32;
                let rotate = Quat::from_rotation_z(angle);
                let base = mesh.positions.len() as u32;
                mesh.positions.extend(
                    source
                        .positions
                        .iter()
                        .map(|p| (rotate * (Vec3::from_array(*p) + offset)).to_array()),
                );
                mesh.indices
                    .extend(source.indices.iter().map(|tri| tri.map(|i| i + base)));
            }
            Ok(mesh)
        }
    }
}
