use super::*;
use lines::Guides;
use std::collections::HashMap;
type Face = [usize; 3];

fn edge(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

// Split only the chosen edges, propagating each midpoint to both neighboring
// faces. Cyclic permutations preserve the winding of the input triangle.
fn children([a, b, c]: Face, mids: [Option<usize>; 3], mut emit: impl FnMut(Face)) {
    let [ab, bc, ca] = mids;
    match (ab, bc, ca) {
        (None, None, None) => emit([a, b, c]),
        (Some(i), Some(j), Some(k)) => {
            for t in [[a, i, k], [i, b, j], [k, j, c], [i, j, k]] {
                emit(t);
            }
        }
        (Some(i), None, None) => {
            emit([a, i, c]);
            emit([i, b, c]);
        }
        (Some(i), Some(j), None) => {
            emit([i, b, j]);
            emit([a, i, j]);
            emit([j, c, a]);
        }
        _ => children([b, c, a], [bc, ca, ab], emit),
    }
}

fn refine(
    m: &mut Mesh,
    labels: &mut Vec<Label>,
    active: &mut Vec<bool>,
    v: &View,
    cancel: &AtomicBool,
) -> Result<()> {
    let mut mids = HashMap::new();
    for (j, &[a, b, c]) in m.t.iter().enumerate() {
        if j % 32768 == 0 {
            checkpoint(cancel)?;
        }
        if !active[a] || !active[b] || !active[c] {
            continue;
        }
        for (u, w) in [(a, b), (b, c), (c, a)] {
            if v.cam
                .project(m.p[u])
                .distance_squared(v.cam.project(m.p[w]))
                < 1.15
            {
                continue;
            }
            require(mids.len() < 480000, "detail budget exceeded")?;
            if let std::collections::hash_map::Entry::Vacant(e) = mids.entry(edge(u, w)) {
                e.insert(m.p.len());
                m.p.push((m.p[u] + m.p[w]) * 0.5);
                active.push(true);
                m.matched.push(false);
            }
        }
    }
    if mids.is_empty() {
        return Ok(());
    }
    let mut faces = Vec::with_capacity(m.t.len() + 2 * mids.len());
    let mut tags = Vec::with_capacity(faces.capacity());
    for (&t, l) in m.t.iter().zip(labels.iter()) {
        let [a, b, c] = t;
        let cuts = [edge(a, b), edge(b, c), edge(c, a)].map(|k| mids.get(&k).copied());
        children(t, cuts, |f| {
            faces.push(f);
            tags.push(Label {
                part: l.part,
                view: l.view,
            });
        });
    }
    m.t = faces;
    *labels = tags;
    m.normals();
    Ok(())
}

pub(super) struct Brush<'a> {
    pub v: &'a View,
    pub study: &'a Study,
    pub front: &'a [f32],
    pub guides: &'a Guides,
    pub cancel: &'a AtomicBool,
}

// Move only along reference rays. Never accept a flipped or collapsed triangle.
pub(super) fn commit(m: &mut Mesh, delta: &mut [f32], v: &View) -> Result<()> {
    let original = &m.p;
    let mut next = original.clone();
    for (i, p) in next.iter_mut().enumerate() {
        *p += v.cam.eye * (delta[i] / v.cam.scale);
    }
    for _ in 0..16 {
        let mut ok = true;
        for &face in &m.t {
            if face.iter().all(|&k| delta[k] == 0.) {
                continue;
            }
            let n = |p: &[Vec3]| {
                let [a, b, c] = face.map(|k| p[k]);
                (b - a).cross(c - a)
            };
            let a = n(original);
            let b = n(&next);
            if b.dot(a) < 0.12 * a.length_squared() || b.length_squared() < 1e-22 {
                for k in face {
                    delta[k] = 0.;
                    next[k] = original[k];
                }
                ok = false;
            }
        }
        if ok {
            m.p = next;
            m.normals();
            return Ok(());
        }
    }
    Err(Error::Invalid("unstable displacement".into()))
}

// Keep cuts shallow relative to the first exit surface around the vertex.
// If any of the four neighbouring rays lacks a back face, abstain.
fn cut_limit(v: &View, exits: &[f32], p: Vec3) -> f32 {
    let q = v.cam.project(p) - rays::OFFSET;
    if q.x < 0. || q.y < 0. || q.x >= (v.w - 1) as f32 || q.y >= (v.h - 1) as f32 {
        return 0.;
    }
    let i = q.y as usize * v.w + q.x as usize;
    let mut limit = 0.6f32;
    for j in [i, i + 1, i + v.w, i + v.w + 1] {
        let width = (exits[j] - v.cam.depth(p)) * v.cam.scale;
        if !width.is_finite() || width < 0.5 {
            return 0.;
        }
        limit = limit.min(width * 0.2);
    }
    limit
}

fn guard_cuts(m: &Mesh, delta: &mut [f32], v: &View) -> usize {
    if !delta.iter().any(|&d| d < 0.) {
        return 0;
    }
    let mut exits = vec![f32::INFINITY; v.w * v.h];
    render::raster_offset(v, m, rays::OFFSET, |i, z, f, _| {
        let [a, b, c] = m.t[f].map(|j| m.p[j]);
        if (b - a).cross(c - a).dot(v.cam.eye) < 0. {
            exits[i] = exits[i].min(z);
        }
    });
    let mut limited = 0;
    for (d, &p) in delta.iter_mut().zip(&m.p) {
        if *d < 0. {
            let bound = cut_limit(v, &exits, p);
            if *d < -bound {
                *d = -bound;
                limited += 1;
            }
        }
    }
    limited
}

impl Brush<'_> {
    pub fn apply(
        &self,
        m: &mut Mesh,
        labels: &mut Vec<Label>,
        lock: Vec<bool>,
        body: bool,
    ) -> Result<Value> {
        let v = self.v;
        let adj = m.neighbors();
        let base = m.p.len();
        let mut active = vec![false; base];
        let mut sharp = 0;
        let mut smoothed = 0;
        let mut allowed = vec![0.; base];
        for (i, &p) in m.p.iter().enumerate() {
            if i % 16384 == 0 {
                checkpoint(self.cancel)?;
            }
            let uv = v.cam.project(p);
            let Some(k) = v.index(uv) else {
                continue;
            };
            if lock[i]
                || m.n[i].dot(v.cam.eye) < 0.47
                || (v.cam.depth(p) - self.front[k]).abs() > 2. / v.cam.scale
            {
                continue;
            }
            let cosine = adj[i]
                .iter()
                .map(|&j| m.n[i].dot(m.n[j]))
                .fold(1f32, f32::min);
            let photo =
                if k > v.w && k + v.w < self.front.len() && k % v.w != 0 && k % v.w != v.w - 1 {
                    let diff = |a: usize, b: usize| {
                        (0..3)
                            .map(|c| v.rgb[3 * a + c].abs_diff(v.rgb[3 * b + c]) as f32)
                            .sum::<f32>()
                            / 3.
                    };
                    diff(k - 1, k + 1).max(diff(k - v.w, k + v.w))
                } else {
                    255.
                };
            if cosine < 0.90 || photo > 48. {
                sharp += 1;
            }
            if self.guides.near[k] && cosine > 0.72 {
                active[i] = true;
            }
            if self.guides.ids[k] == 0 && cosine > 0.9 && photo < 48. {
                allowed[i] = (1. - photo / 48.) * ((cosine - 0.9) * 10.).min(1.);
            }
        }
        let mut delta = vec![0.; base];
        let roughness = |pos: &[Vec3]| {
            let mut sum = 0f64;
            let mut num = 0;
            for (i, ns) in adj.iter().enumerate() {
                if allowed[i] <= 0. || ns.is_empty() {
                    continue;
                }
                let lap = ns.iter().map(|&j| pos[j] - pos[i]).sum::<Vec3>() / ns.len() as f32;
                sum += (lap.dot(m.n[i]) * v.cam.scale).abs() as f64;
                num += 1;
            }
            sum / (num.max(1) as f64)
        };
        let before = roughness(&m.p);
        let mut positions = m.p.clone();
        for _ in 0..self.study.passes {
            checkpoint(self.cancel)?;
            for (i, ns) in adj.iter().enumerate() {
                if allowed[i] <= 0. || ns.is_empty() {
                    continue;
                }
                let n = m.n[i];
                let lap = ns
                    .iter()
                    .map(|&j| positions[j] - positions[i])
                    .sum::<Vec3>()
                    / ns.len() as f32;
                let update = lap.dot(n) * v.cam.scale / n.dot(v.cam.eye);
                delta[i] = (delta[i] + allowed[i] * 0.55 * update).clamp(-0.65, 0.65);
                if !body {
                    delta[i] = delta[i].clamp(-0.18, 0.35);
                }
            }
            for (i, p) in positions.iter_mut().enumerate() {
                *p = m.p[i] + v.cam.eye * (delta[i] / v.cam.scale);
            }
        }
        let proposed = roughness(&positions);
        drop(positions);
        if proposed >= before {
            delta.fill(0.);
        }
        commit(m, &mut delta, v)?;
        for d in &delta {
            smoothed += usize::from(d.abs() > 0.001);
        }
        let mut after = 0f64;
        let mut num = 0;
        for (i, ns) in adj.iter().enumerate() {
            if allowed[i] <= 0. || ns.is_empty() {
                continue;
            }
            let lap = ns.iter().map(|&j| m.p[j] - m.p[i]).sum::<Vec3>() / ns.len() as f32;
            after += (lap.dot(m.n[i]) * v.cam.scale).abs() as f64;
            num += 1;
        }
        after /= num.max(1) as f64;
        drop(adj);
        drop(lock);
        if body {
            refine(m, labels, &mut active, v, self.cancel)?;
        }
        refine(m, labels, &mut active, v, self.cancel)?;
        delta.resize(m.p.len(), 0.);
        delta.fill(0.);
        for (i, &p) in m.p.iter().enumerate() {
            if active[i] {
                let uv = v.cam.project(p);
                delta[i] = lines::sample(v, uv, |k| self.guides.lift[k]).unwrap_or_default();
            }
        }
        // Taper strokes across the last few edges before a protected boundary.
        let adj = m.neighbors();
        let mut fade: Vec<_> = active.iter().map(|&a| if a { 1f32 } else { 0. }).collect();
        for _ in 0..3 {
            let prev = fade.clone();
            for (i, ns) in adj.iter().enumerate() {
                if active[i] && !ns.is_empty() {
                    let avg = ns.iter().map(|&j| prev[j]).sum::<f32>() / ns.len() as f32;
                    fade[i] = if ns.iter().any(|&j| !active[j]) {
                        avg * 0.52
                    } else {
                        avg
                    };
                }
            }
        }
        for (d, a) in delta.iter_mut().zip(fade) {
            *d *= a;
        }
        let limited = guard_cuts(m, &mut delta, v);
        commit(m, &mut delta, v)?;
        let engraved = delta.iter().filter(|&&d| d < -0.05).count();
        let raised = delta.iter().filter(|&&d| d > 0.05).count();
        let topo = m.topology();
        require(
            topo["degenerate"] == 0 && topo["irregular_edges"] == 0,
            "invalid sculpt topology",
        )?;
        Ok(
            json!({"sharp_locked_for_smoothing":sharp,"smoothed":smoothed,"smooth_samples":num,"roughness_px_before":before,"roughness_px_after":after,"new_vertices":m.p.len()-base,"raised":raised,"engraved":engraved,"cut_limited":limited,"topology":topo}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shallow_cuts_require_four_valid_exits() {
        let cam = Camera::new(32, 32, 0., &Settings::default());
        let v = View {
            frame: 0,
            time: 0.,
            yaw: 0.,
            w: 32,
            h: 32,
            cam,
            rgb: vec![],
            grey: vec![],
            sdf: vec![],
            z: vec![],
        };
        let p = Vec3::ZERO;
        let mut exits = vec![cam.depth(p) + 1. / 32.; 1024];
        assert!((cut_limit(&v, &exits, p) - 0.2).abs() < 1e-5);
        let q = v.cam.project(p) - rays::OFFSET;
        exits[q.y as usize * 32 + q.x as usize] = f32::INFINITY;
        assert_eq!(cut_limit(&v, &exits, p), 0.);
        exits.fill(cam.depth(p) - 0.01);
        assert_eq!(cut_limit(&v, &exits, p), 0.);
    }
    #[test]
    fn all_edge_splits_preserve_area_and_winding() {
        let p = [
            Vec2::ZERO,
            Vec2::X,
            Vec2::Y,
            Vec2::X * 0.5,
            Vec2::splat(0.5),
            Vec2::Y * 0.5,
        ];
        for mask in 0..8 {
            let mut area = 0.;
            children(
                [0, 1, 2],
                [0, 1, 2].map(|i| (mask & (1 << i) != 0).then_some(i + 3)),
                |f| {
                    let [a, b, c] = f.map(|j| p[j]);
                    let q = (b - a).perp_dot(c - a);
                    assert!(q > 0.);
                    area += q;
                },
            );
            assert_eq!(area, 1.);
        }
    }
}
