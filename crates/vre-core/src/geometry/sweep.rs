use super::{MAX_COORDINATE, Mesh, bridge, positive, reserve};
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

fn unit(v: Vec3) -> Result<Vec3, String> {
    v.try_normalize()
        .ok_or_else(|| "sweep needs distinct points and a continuous path direction".into())
}

pub(super) fn tube(
    path: &[[f32; 3]],
    radius: f32,
    end_radius: Option<f32>,
    segments: u16,
    subdivisions: u16,
    closed: bool,
    limit: usize,
) -> Result<Mesh, String> {
    positive(radius, "radius")?;
    if closed && end_radius.is_some() {
        return Err("end_radius is only valid for open paths".into());
    }
    let end_radius = end_radius.unwrap_or(radius);
    positive(end_radius, "end_radius")?;
    let min = if closed { 3 } else { 2 };
    if !(min..=2048).contains(&path.len())
        || !(3..=128).contains(&segments)
        || !(1..=64).contains(&subdivisions)
    {
        return Err(format!(
            "sweep needs {min}..=2048 points, 3..=128 segments and 1..=64 subdivisions"
        ));
    }
    if path
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > MAX_COORDINATE)
    {
        return Err("non-finite or out-of-range sweep path".into());
    }
    let n = usize::from(segments);
    let subdivisions = usize::from(subdivisions);
    let open = usize::from(!closed);
    let count = (path.len() - open) * subdivisions + open;
    let mut mesh = reserve(n * count + 2 * open, 2 * n * count, limit)?;
    let pts = interpolate(path, subdivisions, closed);
    let mut tangents = Vec::with_capacity(count);
    let mut distances = Vec::with_capacity(count);
    let mut total = 0.0;
    for i in 0..count {
        let a = pts[i] - pts[(i + count - 1) % count];
        let b = pts[(i + 1) % count] - pts[i];
        let tangent = if !closed && i == 0 {
            unit(b)?
        } else if !closed && i == count - 1 {
            unit(a)?
        } else {
            unit(unit(a)? + unit(b)?)?
        };
        tangents.push(tangent);
        distances.push(total);
        if closed || i + 1 < count {
            total += b.length();
        }
    }

    // Parallel transport keeps a tube continuous through inflection points.
    // Spread any residual roll around a closed loop rather than twisting its seam.
    let mut u = tangents[0].any_orthonormal_vector();
    let mut axes = vec![u];
    for pair in tangents.windows(2) {
        u = Quat::from_rotation_arc(pair[0], pair[1]) * u;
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
        let r = radius + (end_radius - radius) * fraction;
        let u = axes[i];
        let v = tangents[i].cross(u);
        for j in 0..n {
            let (s, c) = (TAU * j as f32 / n as f32 + roll * fraction).sin_cos();
            mesh.positions
                .push((pts[i] + r * (u * c + v * s)).to_array());
        }
        if i + 1 < count || closed {
            bridge(
                &mut mesh,
                (i * n) as u32,
                (((i + 1) % count) * n) as u32,
                n as u32,
                false,
                false,
            );
        }
    }
    if !closed {
        let cap = mesh.positions.len() as u32;
        mesh.positions
            .extend([pts[0].to_array(), pts[count - 1].to_array()]);
        bridge(&mut mesh, cap, 0, n as u32, true, false);
        bridge(&mut mesh, cap - n as u32, cap + 1, n as u32, false, true);
    }
    Ok(mesh)
}
