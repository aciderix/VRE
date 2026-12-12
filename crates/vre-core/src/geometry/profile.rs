use super::{MAX_COORDINATE, Mesh, bridge, circle, positive, reserve};
use glam::DVec2;

fn orientation(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    (b - a).perp_dot(p - a)
}

fn intersects(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    a.max(b).cmpge(c.min(d)).all()
        && c.max(d).cmpge(a.min(b)).all()
        && orientation(a, b, c) * orientation(a, b, d) <= 0.0
        && orientation(c, d, a) * orientation(c, d, b) <= 0.0
}

/// Work in f64 for predicates on supplied f32 vertices. A repeated closing
/// point would introduce a zero-length edge, so closure is always implicit.
pub(super) fn contour(input: &[[f32; 2]]) -> Result<Vec<DVec2>, String> {
    let n = input.len();
    if !(3..=256).contains(&n) {
        return Err("profile requires 3..=256 points".into());
    }
    let mut pts: Vec<_> = input
        .iter()
        .map(|&[x, y]| DVec2::new(f64::from(x), f64::from(y)))
        .collect();
    if pts
        .iter()
        .any(|p| !p.is_finite() || p.abs().max_element() > f64::from(MAX_COORDINATE))
    {
        return Err("non-finite or out-of-range profile".into());
    }
    let mut area = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        if orientation(a, b, pts[(i + 2) % n]) == 0.0 {
            return Err("remove duplicate or collinear adjacent profile points".into());
        }
        area += a.perp_dot(b);
        for j in i + 2..n {
            if (j + 1) % n != i && intersects(a, b, pts[j], pts[(j + 1) % n]) {
                return Err("profile must not intersect itself".into());
            }
        }
    }
    if area < 0.0 {
        pts.reverse();
    }
    Ok(pts)
}

pub(super) fn extrude(profile: &[[f32; 2]], depth: f32, limit: usize) -> Result<Mesh, String> {
    positive(depth, "depth")?;
    let pts = contour(profile)?;
    let n = pts.len();
    let mut mesh = reserve(2 * n, 4 * n - 4, limit)?;
    for z in [0.0, depth] {
        mesh.positions
            .extend(pts.iter().map(|p| [p.x as f32, p.y as f32, z]));
    }
    let top = n as u32;
    bridge(&mut mesh, 0, top, top, false, false);

    cap(&mut mesh, &pts, top)?;
    Ok(mesh)
}

pub(super) fn cap(mesh: &mut Mesh, pts: &[DVec2], top: u32) -> Result<(), String> {
    let n = pts.len();
    // Clip ears of the polygon. An ear whose diagonal passes through
    // another vertex must be skipped to keep both caps fully triangulated.
    let mut ring: Vec<usize> = (0..n).collect();
    while ring.len() >= 3 {
        let len = ring.len();
        let mut ear = None;
        for i in 0..len {
            let ids = [ring[(i + len - 1) % len], ring[i], ring[(i + 1) % len]];
            let [a, b, c] = ids.map(|id| pts[id]);
            if orientation(a, b, c) <= 0.0
                || ring.iter().any(|j| {
                    let p = pts[*j];
                    !ids.contains(j)
                        && orientation(a, b, p) >= 0.0
                        && orientation(b, c, p) >= 0.0
                        && orientation(c, a, p) >= 0.0
                })
            {
                continue;
            }
            let [a, b, c] = ids.map(|id| id as u32);
            mesh.indices
                .extend([[c, b, a], [a + top, b + top, c + top]]);
            ear = Some(i);
            break;
        }
        ring.remove(ear.ok_or("cannot triangulate profile")?);
    }
    Ok(())
}

pub(super) fn bevel(
    profile: &[[f32; 2]],
    depth: f32,
    width: f32,
    limit: usize,
) -> Result<Mesh, String> {
    positive(depth, "depth")?;
    positive(width, "width")?;
    if width > depth * 0.5 {
        return Err("bevel width exceeds half the depth".into());
    }
    let pts = contour(profile)?;
    let n = pts.len();
    let mut inner = Vec::with_capacity(n);
    for i in 0..n {
        let p = pts[i];
        let a = (p - pts[(i + n - 1) % n]).normalize();
        let b = (pts[(i + 1) % n] - p).normalize();
        if a.perp_dot(b) <= 0.0 {
            return Err("bevel needs a strictly convex profile".into());
        }
        // Intersect the inward-shifted edges on the angle bisector.
        let offset = (a + b).perp() * (f64::from(width) / (1.0 + a.dot(b)));
        inner.push((p + offset).as_vec2().as_dvec2());
    }
    for i in 0..n {
        let j = (i + 1) % n;
        if !inner[i].is_finite() || (inner[j] - inner[i]).dot(pts[j] - pts[i]) <= 0.0 {
            return Err("bevel width collapses a profile edge".into());
        }
    }
    let mut rings = vec![(&inner, 0.0), (&pts, width)];
    if depth - width > width {
        rings.push((&pts, depth - width));
    }
    rings.push((&inner, depth));
    let vertices = n * rings.len();
    let mut mesh = reserve(vertices, 2 * vertices - 4, limit)?;
    let stride = n as u32;
    for (points, z) in rings {
        let start = mesh.positions.len() as u32;
        mesh.positions
            .extend(points.iter().map(|p| [p.x as f32, p.y as f32, z]));
        if start > 0 {
            bridge(&mut mesh, start - stride, start, stride, false, false);
        }
    }
    cap(&mut mesh, &inner, vertices as u32 - stride)?;
    Ok(mesh)
}

pub(super) fn lathe(profile: &[[f32; 2]], n: u32, limit: usize) -> Result<Mesh, String> {
    if !(3..=1024).contains(&n) {
        return Err("lathe segments must be in 3..=1024".into());
    }
    let pts = contour(profile)?;
    if pts.iter().any(|p| p.x < 0.0) {
        return Err("lathe profile radius must be non-negative".into());
    }
    // A single point touching the axis makes a pinched, non-manifold
    // surface. A contiguous edge on the axis gives two regular poles.
    let poles = pts.iter().filter(|p| p.x == 0.0).count();
    let len = pts.len();
    if poles != 0
        && (poles != 2 || !(0..len).any(|i| pts[i].x == 0.0 && pts[(i + 1) % len].x == 0.0))
    {
        return Err("lathe profile must avoid the axis or include one full axis edge".into());
    }
    let count = (len - poles) * n as usize;
    let mut mesh = reserve(count + poles, 2 * count, limit)?;
    let rings: Vec<_> = pts
        .iter()
        .map(|p| circle(&mut mesh, n, p.x as f32, p.y as f32, 0.0))
        .collect();
    for i in 0..len {
        let j = (i + 1) % len;
        bridge(
            &mut mesh,
            rings[i],
            rings[j],
            n,
            pts[i].x == 0.0,
            pts[j].x == 0.0,
        );
    }
    Ok(mesh)
}
