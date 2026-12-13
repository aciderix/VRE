//! Shared vertical support tests in world metres, with Y up.
use glam::{DVec2, DVec3};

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
pub(crate) fn gaps(moving: &[DVec3; 3], fixed: &[DVec3; 3]) -> Option<(f64, DVec3, f64)> {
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
