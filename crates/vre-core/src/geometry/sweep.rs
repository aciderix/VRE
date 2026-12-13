use super::{MAX_COORDINATE, Mesh, bridge, positive, profile, reserve};
use crate::{Result, err};
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

fn interpolate(path: &[[f32; 3]], subdivisions: usize, closed: bool) -> Vec<Vec3> {
    let len = path.len();
    let spans = if closed { len } else { len - 1 };
    let mut points = Vec::with_capacity(spans * subdivisions + 1);
    for i in 0..spans {
        let a = Vec3::from_array(path[i]);
        let b = Vec3::from_array(path[(i + 1) % len]);
        points.push(a);
        let before = if !closed && i == 0 {
            a + (a - b)
        } else {
            Vec3::from_array(path[(i + len - 1) % len])
        };
        let after = if !closed && i + 2 == len {
            b + (b - a)
        } else {
            Vec3::from_array(path[(i + 2) % len])
        };
        for j in 1..subdivisions {
            // Uniform Catmull–Rom in the cubic Hermite basis.
            let t = j as f32 / subdivisions as f32;
            let u = 1.0 - t;
            points.push(
                a * (1.0 + 2.0 * t) * u * u
                    + b * (1.0 + 2.0 * u) * t * t
                    + 0.5 * t * u * ((b - before) * u - (after - a) * t),
            );
        }
    }
    if !closed {
        points.push(Vec3::from_array(path[len - 1]));
    }
    points
}

fn unit(v: Vec3) -> Result<Vec3> {
    v.try_normalize()
        .ok_or_else(|| "sweep needs distinct points and a continuous path direction".into())
}

fn sample_count(path: &[[f32; 3]], subdivisions: u16, closed: bool) -> Result<usize> {
    let min = if closed { 3 } else { 2 };
    if !(min..=2048).contains(&path.len()) || !(1..=64).contains(&subdivisions) {
        return Err(err!(
            "sweep needs {min}..=2048 points and 1..=64 subdivisions"
        ));
    }
    if path
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > MAX_COORDINATE)
    {
        return Err("non-finite or out-of-range sweep path".into());
    }
    // Cubic interpolation can hide a zero-length control span by drawing
    // a small loop. Reject it in the source, independently of tessellation.
    if path.windows(2).any(|p| p[0] == p[1]) || (closed && path.first() == path.last()) {
        return Err("sweep needs distinct consecutive controls and implicit closure".into());
    }
    let open = usize::from(!closed);
    Ok((path.len() - open) * usize::from(subdivisions) + open)
}

fn frames(
    pts: &[Vec3],
    closed: bool,
    section: Option<(Vec3, usize)>,
    mut emit: impl FnMut(usize, Vec3, Vec3, f32, f32),
) -> Result<()> {
    let count = pts.len();
    let mut tangents = Vec::with_capacity(count);
    let mut distances = Vec::with_capacity(count);
    let mut total = 0.0;
    let stride = section.map_or(1, |(_, subdivisions)| subdivisions);
    for i in 0..count {
        let a = pts[i] - pts[(i + count - 1) % count];
        let b = pts[(i + 1) % count] - pts[i];
        // The orientation at an anchored section comes from its original
        // controls. In particular, changing LOD must not rotate a rail off
        // its end plate or make a valid up vector parallel to its tangent.
        let (incoming, outgoing) = if stride > 1 && i.is_multiple_of(stride) {
            (
                pts[i] - pts[(i + count - stride) % count],
                pts[(i + stride) % count] - pts[i],
            )
        } else {
            (a, b)
        };
        let tangent = if !closed && i == 0 {
            unit(outgoing)?
        } else if !closed && i == count - 1 {
            unit(incoming)?
        } else {
            unit(unit(incoming)? + unit(outgoing)?)?
        };
        tangents.push(tangent);
        distances.push(total);
        if closed || i + 1 < count {
            total += b.length();
        }
    }

    // Parallel transport keeps a tube continuous through inflection points.
    // Spread any residual roll around a closed loop rather than twisting its seam.
    let mut u = match section {
        Some((axis, _)) => {
            let up = unit(axis).map_err(|_| "up must be a finite nonzero vector")?;
            let right = up.cross(tangents[0]);
            if right.length_squared() < 1e-12 {
                return Err("up must not be parallel to the initial path tangent".into());
            }
            unit(right)?
        }
        None => tangents[0].any_orthonormal_vector(),
    };
    let mut axes = vec![u];
    for pair in tangents.windows(2) {
        u = Quat::from_rotation_arc(pair[0], pair[1]) * u;
        if section.is_some() {
            // Preserve a unit frame for asymmetric profiles even along long rails.
            u = unit(u - pair[1] * u.dot(pair[1]))?;
        }
        axes.push(u);
    }
    let roll = if closed {
        let t = tangents[0];
        let last = Quat::from_rotation_arc(tangents[count - 1], t) * u;
        t.dot(last.cross(axes[0])).atan2(last.dot(axes[0]))
    } else {
        0.0
    };
    for i in 0..count {
        let fraction = distances[i] / total;
        let u = axes[i];
        emit(i, u, tangents[i].cross(u), fraction, roll * fraction);
    }
    Ok(())
}

/// Sample the sweep frame by distance, keeping the motif rigid even at joints.
/// Distances use f64 so short segments survive long paths. Include the
/// closing segment once, with the original frame at its far end.
pub(super) fn placements(
    path: &[[f32; 3]],
    up: [f32; 3],
    subdivisions: u16,
    closed: bool,
    copies: usize,
) -> Result<Vec<(Vec3, Quat)>> {
    let count = sample_count(path, subdivisions, closed)?;
    let stride = usize::from(subdivisions);
    let mut pts = interpolate(path, stride, closed);
    let mut rotations = Vec::with_capacity(count + 1);
    frames(
        &pts,
        closed,
        Some((Vec3::from_array(up), stride)),
        |_, u, v, _, twist| {
            let (s, c) = twist.sin_cos();
            // Sweep section axes Y and Z have the path tangent as their cross product.
            let basis = glam::Mat3::from_cols(u.cross(v), u * c + v * s, v * c - u * s);
            rotations.push(Quat::from_mat3(&basis).normalize());
        },
    )?;
    if closed {
        pts.push(pts[0]);
        rotations.push(rotations[0]);
    }
    let mut distances = vec![0.0f64];
    for pair in pts.windows(2) {
        let start = distances[distances.len() - 1];
        let end = start + pair[0].as_dvec3().distance(pair[1].as_dvec3());
        if !end.is_finite() || end <= start {
            return Err(crate::Error::invalid(
                "path_array needs distinct samples at the working scale",
            ));
        }
        distances.push(end);
    }
    let step = distances[distances.len() - 1] / copies as f64;
    let mut segment = 0;
    let mut out = Vec::with_capacity(copies);
    for i in 0..copies {
        let at = (i as f64 + 0.5) * step;
        while distances[segment + 1] < at {
            segment += 1;
        }
        let (a, b) = (segment, segment + 1);
        let fraction = ((at - distances[a]) / (distances[b] - distances[a])) as f32;
        out.push((
            pts[a].lerp(pts[b], fraction),
            rotations[a].slerp(rotations[b], fraction),
        ));
    }
    Ok(out)
}

pub(super) fn polygon(
    profile: &[[f32; 2]],
    path: &[[f32; 3]],
    up: [f32; 3],
    subdivisions: u16,
    closed: bool,
    limit: usize,
) -> Result<Mesh> {
    let count = sample_count(path, subdivisions, closed)?;
    let outline = profile::contour(profile)?;
    let n = outline.len();
    let mut mesh = reserve(n * count, 2 * n * count - if closed { 0 } else { 4 }, limit)?;
    let pts = interpolate(path, usize::from(subdivisions), closed);
    frames(
        &pts,
        closed,
        Some((Vec3::from_array(up), usize::from(subdivisions))),
        |i, u, v, _, twist| {
            let (s, c) = twist.sin_cos();
            let (x, y) = (u * c + v * s, v * c - u * s);
            for p in &outline {
                mesh.positions
                    .push((pts[i] + x * p.x as f32 + y * p.y as f32).to_array());
            }
        },
    )?;
    connect(&mut mesh, count, n, closed);
    if !closed {
        profile::cap(&mut mesh, &outline, ((count - 1) * n) as u32)?;
    }
    Ok(mesh)
}

fn connect(mesh: &mut Mesh, count: usize, n: usize, closed: bool) {
    for i in 0..count - usize::from(!closed) {
        bridge(
            mesh,
            (i * n) as u32,
            (((i + 1) % count) * n) as u32,
            n as u32,
            false,
            false,
        );
    }
}

pub(super) fn tube(
    path: &[[f32; 3]],
    radius: f32,
    end_radius: Option<f32>,
    segments: u16,
    subdivisions: u16,
    closed: bool,
    limit: usize,
) -> Result<Mesh> {
    positive(radius, "radius")?;
    if closed && end_radius.is_some() {
        return Err("end_radius is only valid for open paths".into());
    }
    let end_radius = end_radius.unwrap_or(radius);
    positive(end_radius, "end_radius")?;
    if !(3..=128).contains(&segments) {
        return Err("sweep needs 3..=128 segments".into());
    }
    let count = sample_count(path, subdivisions, closed)?;
    let n = usize::from(segments);
    let mut mesh = reserve(n * count + 2 * usize::from(!closed), 2 * n * count, limit)?;
    let pts = interpolate(path, usize::from(subdivisions), closed);
    frames(&pts, closed, None, |i, u, v, fraction, twist| {
        let r = radius + (end_radius - radius) * fraction;
        for j in 0..n {
            let (s, c) = (TAU * j as f32 / n as f32 + twist).sin_cos();
            mesh.positions
                .push((pts[i] + r * (u * c + v * s)).to_array());
        }
    })?;
    connect(&mut mesh, count, n, closed);
    if !closed {
        let cap = mesh.positions.len() as u32;
        mesh.positions
            .extend([pts[0].to_array(), pts[count - 1].to_array()]);
        bridge(&mut mesh, cap, 0, n as u32, true, false);
        bridge(&mut mesh, cap - n as u32, cap + 1, n as u32, false, true);
    }
    Ok(mesh)
}
