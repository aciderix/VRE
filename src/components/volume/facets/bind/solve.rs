use super::*;
use std::collections::HashMap;

// A short path on the same sheet is required between consecutive samples.
fn connected(m: &Mesh, adj: &[Vec<usize>], a: &Anchor, b: &Anchor, scale: f32) -> bool {
    let start = m.t[a.triangle];
    let end = m.t[b.triangle];
    let p = Vec3::from(a.before);
    let q = Vec3::from(b.before);
    if p.distance(q) * scale > 10. {
        return false;
    }
    let mut ids = start.to_vec();
    let mut k = 0;
    while k < ids.len() && k < 96 {
        let v = ids[k];
        if end.contains(&v) {
            return true;
        }
        for &u in &adj[v] {
            if ids.len() >= 96 {
                break;
            }
            if !ids.contains(&u)
                && (m.p[u].distance(p) + m.p[u].distance(q) - p.distance(q)) * scale <= 6.
            {
                ids.push(u);
            }
        }
        k += 1;
    }
    false
}

#[derive(Clone, Copy)]
struct Bounds {
    lo: Vec3,
    hi: Vec3,
}
impl Bounds {
    fn new([a, b, c]: [Vec3; 3], pad: f32) -> Self {
        Self {
            lo: a.min(b).min(c) - Vec3::splat(pad),
            hi: a.max(b).max(c) + Vec3::splat(pad),
        }
    }
    fn overlaps(&self, b: &Self) -> bool {
        self.lo.cmple(b.hi).all() && b.lo.cmple(self.hi).all()
    }
    fn visit(
        &self,
        scale: f32,
        budget: &mut usize,
        mut hit: impl FnMut((i32, i32, i32)),
    ) -> Result<()> {
        let [a, b, c] = (self.lo * (scale / 8.)).floor().as_ivec3().to_array();
        let [d, e, f] = (self.hi * (scale / 8.)).floor().as_ivec3().to_array();
        let cost = (d - a + 1) as usize * (e - b + 1) as usize * (f - c + 1) as usize;
        require(cost <= *budget, "contact cell budget")?;
        *budget -= cost;
        for i in a..=d {
            for j in b..=e {
                for k in c..=f {
                    hit((i, j, k))
                }
            }
        }
        Ok(())
    }
}

// Freeze all vertices of triangles whose swept boxes may touch another part.
// Expand the other box too, as a second part may have its own independent morph.
fn protect(
    parts: &[Part],
    index: usize,
    delta: &mut [Vec3],
    scale: f32,
    pad: f32,
    cancel: &AtomicBool,
) -> Result<usize> {
    let m = &parts[index].mesh;
    let mut bins: HashMap<_, Vec<_>> = HashMap::new();
    let mut budget = 3_000_000;
    for &t in &m.t {
        if t.iter().any(|&v| delta[v] != Vec3::ZERO) {
            let bounds = Bounds::new(t.map(|j| m.p[j]), pad);
            bounds.visit(scale, &mut budget, |k| {
                bins.entry(k).or_default().push((t, bounds))
            })?;
        }
    }
    if bins.is_empty() {
        return Ok(0);
    }
    let mut budget = 32_000_000;
    let mut visits = 0usize;
    let mut count = 0;
    for (i, p) in parts.iter().enumerate() {
        if i == index {
            continue;
        }
        for (j, &tri) in p.mesh.t.iter().enumerate() {
            if j % 16384 == 0 {
                checkpoint(cancel)?
            }
            let b = Bounds::new(tri.map(|v| p.mesh.p[v]), pad);
            b.visit(scale, &mut budget, |k| {
                if let Some(list) = bins.get(&k) {
                    visits += list.len();
                    if visits > 50_000_000 {
                        return;
                    }
                    for &(t, other) in list {
                        if b.overlaps(&other) {
                            for v in t {
                                count += usize::from(delta[v] != Vec3::ZERO);
                                delta[v] = Vec3::ZERO;
                            }
                        }
                    }
                }
            })?;
            require(visits <= 50_000_000, "contact pair budget")?;
        }
    }
    Ok(count)
}

// The cross product of the interpolated edges is N + t U + t² V.
// A norm bound on U and V holds for every slider position, including between frames.
fn safe([a, b, c]: [Vec3; 3], [x, y, z]: [Vec3; 3]) -> bool {
    let (u, v, r, s) = (b - a, c - a, y - x, z - x);
    let n = u.cross(v).length();
    n > 1e-14
        && (r.cross(v) + u.cross(s)).length() + r.cross(s).length() <= 0.40 * n
        && r.length() <= 0.35 * u.length()
        && s.length() <= 0.35 * v.length()
        && (s - r).length() <= 0.35 * (v - u).length()
}

fn limit(m: &Mesh, delta: &mut [Vec3], cancel: &AtomicBool) -> Result<usize> {
    let faces =
        m.t.iter()
            .copied()
            .filter(|t| t.iter().any(|&j| delta[j] != Vec3::ZERO))
            .collect::<Vec<_>>();
    let mut limited = HashSet::new();
    for pass in 0..=12 {
        checkpoint(cancel)?;
        let mut bad = HashSet::new();
        for &f in &faces {
            let d = f.map(|i| delta[i]);
            if d != [Vec3::ZERO; 3] && !safe(f.map(|i| m.p[i]), d) {
                bad.extend(f)
            }
        }
        if bad.is_empty() {
            return Ok(limited.len());
        }
        if pass == 12 {
            for d in delta.iter_mut() {
                *d = Vec3::ZERO
            }
            return Ok(delta.len());
        }
        for i in bad {
            limited.insert(i);
            delta[i] *= 0.5;
        }
    }
    unreachable!()
}

// A driver and its neighbors share vertices. Protect all anchors, even the ones
// that supplied no displacement. Freezing a vertex can affect a neighboring face.
fn guard(
    m: &Mesh,
    delta: &mut [Vec3],
    constraints: &[&Anchor],
    cancel: &AtomicBool,
) -> Result<(usize, usize)> {
    let mut frozen = 0;
    let mut limits = 0;
    for _ in 0..16 {
        limits += limit(m, delta, cancel)?;
        let mut bad = HashSet::new();
        for p in constraints {
            let f = m.t[p.triangle];
            let d = blend(f.map(|i| delta[i]), Vec3::from(p.bary));
            let e = Vec3::from(p.observed) - Vec3::from(p.before);
            if (e - d).length_squared() > e.length_squared() {
                bad.extend(f)
            }
        }
        if bad.is_empty() {
            return Ok((limits, frozen));
        }
        for i in bad {
            frozen += usize::from(delta[i] != Vec3::ZERO);
            delta[i] = Vec3::ZERO;
        }
    }
    Err(Error::Invalid(
        "anchor protection failed to converge".into(),
    ))
}

pub(super) fn transfer(
    parts: &[Part],
    index: usize,
    guides: &mut [Guide],
    scale: f32,
    cfg: &Binding,
    cancel: &AtomicBool,
) -> Result<(Vec<export::Change>, Value)> {
    let Part { id, mesh: m } = &parts[index];
    let adj = m.neighbors();
    let mut weight = vec![0f32; m.p.len()];
    let mut pull = weight.clone();
    let mut drive = vec![];
    let cap = cfg.max_move_px / scale;
    for q in guides.iter_mut().filter(|q| q.owner == *id) {
        checkpoint(cancel)?;
        if q.decision == "eligible"
            && !q
                .points
                .windows(2)
                .all(|p| connected(m, &adj, &p[0], &p[1], scale))
        {
            q.decision = "disconnected";
        }
        for p in &mut q.points {
            p.driver &= q.decision == "eligible";
            if !p.driver {
                continue;
            }
            let error = Vec3::from(p.observed) - Vec3::from(p.before);
            let f = m.t[p.triangle];
            drive.push((f, Vec3::from(p.bary), error));
            for (v, w) in f.into_iter().zip(p.bary) {
                let d = m.n[v].dot(error).clamp(-cap, cap);
                pull[v] += w * d;
                weight[v] += w;
            }
        }
    }
    // One-ring falloff stays on the mesh, including at a thin double wall.
    let mut delta = vec![Vec3::ZERO; m.p.len()];
    for (i, ring) in adj.iter().enumerate() {
        let mut total = 2. * pull[i];
        let mut w = 2. * weight[i] + 0.12;
        for &j in ring {
            total += 0.35 * pull[j];
            w += 0.35 * weight[j];
        }
        delta[i] = m.n[i] * (total / w).clamp(-cap, cap);
    }
    let frozen = protect(parts, index, &mut delta, scale, cap + 1e-6, cancel)?;
    let constraints = guides
        .iter()
        .filter(|q| q.owner == *id)
        .flat_map(|q| &q.points)
        .collect::<Vec<_>>();
    let (limited, conflicts) = guard(m, &mut delta, &constraints, cancel)?;
    // Only keep an update if its least-squares fit to the driving samples improves.
    let mut dot = 0f64;
    let mut norm = 0f64;
    for &(f, w, e) in &drive {
        let d = blend(f.map(|i| delta[i]), w);
        dot += e.dot(d) as f64;
        norm += d.length_squared() as f64;
    }
    let gain = if norm > 1e-20 {
        (dot / norm).clamp(0., 1.) as f32
    } else {
        0.
    };
    for d in &mut delta {
        *d *= gain;
    }
    let mut peak = 0f32;
    let mut moved = 0usize;
    let mut normals = vec![Vec3::ZERO; m.p.len()];
    for &t in &m.t {
        let [a, b, c] = t.map(|v| m.p[v] + delta[v]);
        let n = (b - a).cross(c - a);
        for v in t {
            normals[v] += n
        }
    }
    let mut changes = vec![];
    for (i, n) in normals.into_iter().enumerate() {
        let d = delta[i];
        let dn = n.try_normalize().unwrap_or(Vec3::Y) - m.n[i];
        if d != Vec3::ZERO || dn != Vec3::ZERO {
            moved += usize::from(d != Vec3::ZERO);
            peak = peak.max(d.length() * scale);
            changes.push(export::Change {
                vertex: i,
                position: m.p[i].to_array(),
                delta: d.to_array(),
                normal_delta: dn.to_array(),
            });
        }
    }
    let (mut old, mut new, mut better, mut worse) = (0f64, 0f64, 0, 0);
    for q in guides.iter_mut().filter(|q| q.owner == *id) {
        let mut active = false;
        for p in &mut q.points {
            let d = blend(m.t[p.triangle].map(|i| delta[i]), Vec3::from(p.bary));
            p.after = (Vec3::from(p.before) + d).to_array();
            p.final_gap_px = Vec3::from(p.after).distance(Vec3::from(p.observed)) * scale;
            require(p.final_gap_px <= p.gap_px + 0.001, "regressing anchor")?;
            if p.driver {
                active |= d.length() * scale > 0.0001;
                old += (p.gap_px as f64).powi(2);
                new += (p.final_gap_px as f64).powi(2);
                better += usize::from(p.gap_px - p.final_gap_px > 0.001);
                worse += usize::from(p.final_gap_px - p.gap_px > 0.001);
            }
        }
        if q.decision == "eligible" {
            q.decision = if active { "contributing" } else { "held" }
        }
    }
    require(
        new <= old + 0.001 * drive.len() as f64,
        "binding residual increased",
    )?;
    let rms = |s: f64| (!drive.is_empty()).then(|| (s / drive.len() as f64).sqrt());
    Ok((
        changes,
        json!({"id":id,"drivers":drive.len(),"before_rms_px":rms(old),"after_rms_px":rms(new),
        "improved":better,"worse":worse,"peak_px":peak,"vertices_moved":moved,"shape_limited":limited,
        "contact_frozen":frozen,"conflict_frozen":conflicts,"weight":gain}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn patch() -> Mesh {
        Mesh {
            p: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            t: vec![[0, 1, 2]],
            ..Mesh::default()
        }
    }
    fn sample() -> Anchor {
        Anchor {
            pixel: [0.; 2],
            triangle: 0,
            bary: [1., 0., 0.],
            observed: [0.; 3],
            before: [0.; 3],
            after: [0.; 3],
            check: None,
            gap_px: 0.,
            final_gap_px: 0.,
            driver: false,
        }
    }
    #[test]
    fn exact_projection_and_degenerate_face() {
        let cam = Camera::new(100, 100, 0., &Settings::default());
        let tri = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let q = Vec3::new(0.35, 0.2, 0.);
        let w = bary(cam, cam.project(q), tri).unwrap();
        assert!(blend(tri, w).distance(q) < 1e-6);
        assert!(bary(cam, cam.project(-q), tri).is_err());
        assert!(bary(cam, cam.project(q), [Vec3::ZERO; 3]).is_err());
    }
    #[test]
    fn conflicting_passive_anchor_freezes_triangle() {
        let m = patch();
        let mut d = [Vec3::Z * 0.1; 3];
        let p = sample();
        assert_eq!(
            guard(&m, &mut d, &[&p], &AtomicBool::new(false)).unwrap().1,
            3
        );
        assert_eq!(d, [Vec3::ZERO; 3]);
    }
    #[test]
    fn prevent_flips_and_bound_intermediate_shapes() {
        let m = patch();
        let mut d = [Vec3::ZERO, -Vec3::X * 2., Vec3::ZERO];
        let p = [Vec3::ZERO, Vec3::X, Vec3::Y];
        assert!(!safe(p, d));
        assert!(limit(&m, &mut d, &AtomicBool::new(false)).unwrap() > 0);
        assert!(safe(p, d));
        for k in 0..=100 {
            let t = k as f32 / 100.;
            assert!((Vec3::X + t * d[1]).cross(Vec3::Y).z > 0.6)
        }
    }
    #[test]
    fn freeze_at_other_parts_even_if_both_move() {
        let mut near = patch();
        for p in &mut near.p {
            p.z = 0.15
        }
        let parts = [
            Part {
                id: "a".into(),
                mesh: patch(),
            },
            Part {
                id: "b".into(),
                mesh: near,
            },
        ];
        let mut d = [Vec3::Z * 0.1; 3];
        assert_eq!(
            protect(&parts, 0, &mut d, 10., 0.1, &AtomicBool::new(false)).unwrap(),
            3
        );
        assert_eq!(d, [Vec3::ZERO; 3]);
    }
    #[test]
    fn adjacent_images_cannot_bridge_separate_sheets() {
        let mut m = patch();
        m.p.extend(m.p.clone());
        m.t.push([3, 4, 5]);
        let mut other = sample();
        other.triangle = 1;
        assert!(!connected(&m, &m.neighbors(), &sample(), &other, 1.));
    }
}
