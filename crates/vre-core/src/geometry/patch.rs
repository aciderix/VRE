use super::{MAX_COORDINATE, Mesh, reserve};
use crate::Result;
use glam::DVec3;

fn bernstein(i: usize, segments: usize) -> [f64; 4] {
    let t = i as f64 / segments as f64;
    let s = 1.0 - t;
    [s * s * s, 3.0 * t * s * s, 3.0 * t * t * s, t * t * t]
}

pub(super) fn tessellate(
    controls: &[[f32; 3]; 16],
    u_segments: u16,
    v_segments: u16,
    limit: usize,
) -> Result<Mesh> {
    if !(2..=128).contains(&u_segments) || !(2..=128).contains(&v_segments) {
        return Err("bezier_patch needs 2..=128 segments per axis".into());
    }
    if controls
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > MAX_COORDINATE)
    {
        return Err("non-finite or out-of-range bezier_patch control point".into());
    }
    let (u, v) = (usize::from(u_segments), usize::from(v_segments));
    let mut mesh = reserve((u + 1) * (v + 1), 2 * u * v, limit)?;
    // Evaluate four cubics along V once per row, then the remaining cubic along U.
    let points = controls.map(|p| glam::Vec3::from_array(p).as_dvec3());
    for row in 0..=v {
        let weights = bernstein(row, v);
        let mut columns = [DVec3::ZERO; 4];
        for (i, p) in points.iter().enumerate() {
            columns[i % 4] += *p * weights[i / 4];
        }
        for col in 0..=u {
            let weights = bernstein(col, u);
            let mut point = DVec3::ZERO;
            for k in 0..4 {
                point += columns[k] * weights[k];
            }
            mesh.positions.push(point.as_vec3().to_array());
            if row < v && col < u {
                let a = (row * (u + 1) + col) as u32;
                let b = a + (u + 1) as u32;
                mesh.indices.extend([[a, a + 1, b + 1], [a, b + 1, b]]);
            }
        }
    }
    Ok(mesh)
}
