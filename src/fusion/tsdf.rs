//! Projective TSDF on a narrow band around the shared surface. The lattice
//! follows the surface normals. Only zero crossings are retained.
use super::*;
use depth::HI;
use video::Camera;

fn pixel(map: &Map, i: usize) -> Vec2 {
    let ij = Vec2::new((i % map.side) as f32, (i / map.side) as f32);
    (ij + Vec2::splat(0.5)) / map.ratio - Vec2::splat(0.5) + Vec2::new(map.left, 0.)
}
// Normalized box convolutions avoid bleeding across the foreground mask.
fn blur_masked(data: &mut [Vec2], n: usize, r: usize) {
    let mut tmp = vec![Vec2::ZERO; data.len()];
    for _ in 0..3 {
        for _ in 0..2 {
            for y in 0..n {
                let row = &data[y * n..(y + 1) * n];
                let mut sum = row[..r].iter().copied().sum::<Vec2>();
                for i in 0..n {
                    if i + r < n {
                        sum += row[i + r];
                    }
                    if i > r {
                        sum -= row[i - r - 1];
                    }
                    tmp[i * n + y] = sum / (2 * r + 1) as f32;
                }
            }
            data.copy_from_slice(&tmp);
        }
    }
}

/// Keep the 518-pixel map as a low-frequency reference. Align the denser
/// inference and transfer its detail only within the foreground.
pub(super) fn combine(low: Map, raw: Vec<f32>, v: &View) -> Map {
    let mut hi = Map {
        raw,
        side: HI,
        ratio: low.ratio * 2.,
        left: low.left,
    };
    let mut pairs = vec![];
    let mut base = Vec::with_capacity(HI * HI);
    for (i, &value) in hi.raw.iter().enumerate() {
        let uv = pixel(&hi, i);
        let x = low.sample(uv).unwrap_or_default();
        let mask = v
            .index(uv)
            .map_or(0., |k| (v.sdf[k] * hi.ratio / 8.).clamp(0., 1.));
        if i % 7 == 0 && mask >= 0.95 {
            pairs.push((value, x));
        }
        base.push(Vec2::new(x, mask));
    }
    let fit = regress(&pairs);
    if !fit.usable || fit.correlation < 0.6 {
        return low;
    }
    let mut bias: Vec<_> = base
        .iter()
        .zip(&hi.raw)
        .map(|(b, &z)| Vec2::new(b.y * (fit.scale * z + fit.offset - b.x), b.y))
        .collect();
    blur_masked(&mut bias, HI, 22);
    for ((z, b), corr) in hi.raw.iter_mut().zip(base).zip(bias) {
        let diff = fit.scale * *z + fit.offset - b.x - corr.x / corr.y.max(0.05);
        *z = b.x + b.y * 0.91 * diff;
    }
    hi
}

fn pose_loss(cam: Camera, v: &View, map: &Map, pts: &[Vec3]) -> Option<(f32, Fit)> {
    let mut pairs = Vec::with_capacity(pts.len());
    for &p in pts {
        let uv = cam.project(p);
        if let Some(i) = v.index(uv)
            && v.sdf[i] >= 2.
            && let Some(s) = map.sample(uv)
        {
            pairs.push((s, p.dot(cam.eye)));
        }
    }
    let fit = regress(&pairs);
    if !fit.usable {
        return None;
    }
    let loss = pairs
        .iter()
        .map(|&(x, y)| (fit.scale * x + fit.offset - y).abs().min(0.05))
        .sum::<f32>();
    Some((
        (loss + (pts.len() - pairs.len()) as f32 * 0.05) / pts.len() as f32,
        fit,
    ))
}

// Coordinate descent, refitting affine depth at every candidate camera.
// The nominal turntable remains the gauge for all corrections.
fn refine_camera(v: &mut View, map: &Map, c: &Settings) -> Option<Value> {
    let mut points = vec![];
    let origin = v.cam;
    let yaw = v.yaw;
    let stride = (v.h / 65).max(2);
    for y in (0..v.h).step_by(stride) {
        for x in (0..v.w).step_by(stride) {
            let i = y * v.w + x;
            if v.sdf[i] > 5. && v.z[i].is_finite() {
                let uv = (Vec2::new(x as f32, y as f32) - origin.center) / origin.scale;
                points.push(uv.x * origin.right - uv.y * origin.up + (1.5 - v.z[i]) * origin.eye);
            }
        }
    }
    let (initial, mut fit) = pose_loss(origin, v, map, &points)?;
    let mut cost = initial;
    let mut delta = Vec3::ZERO;
    for step in [1., 0.5, 0.25] {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let start = delta;
            for direction in [-1., 1.] {
                let t = start + axis * step * direction;
                let mut cam = Camera::new(v.w, v.h, yaw + t.z, c);
                cam.center = origin.center + t.truncate() * origin.scale * 0.003;
                if let Some((loss, coeff)) = pose_loss(cam, v, map, &points) {
                    let score = loss + 0.00052 * t.length_squared();
                    if score < cost {
                        cost = score;
                        delta = t;
                        v.cam = cam;
                        v.yaw = yaw + t.z;
                        fit = coeff;
                    }
                }
            }
        }
    }
    Some(
        json!({"frame":v.frame,"yaw_delta_deg":delta.z,"center_delta_px":(v.cam.center-origin.center).to_array(),"initial_loss":initial,"regularized_loss":cost,"fit":fit}),
    )
}

struct Target {
    // Proximity in relative scene units after removing slow depth drift.
    depth: Map,
    trust: Map,
    key: bool,
}
impl Target {
    fn new(map: &Aligned, v: &View, key: bool) -> Self {
        let side = map.map.side;
        let mut bias = Vec::with_capacity(side * side);
        let mut trust = vec![0.; side * side];
        let mut depth = Vec::with_capacity(side * side);
        for (i, &a) in map.map.raw.iter().enumerate() {
            let near = map.fit.scale * a + map.fit.offset;
            depth.push(near);
            let mut s = Vec2::ZERO;
            if map.fit.usable
                && let Some(j) = v.index(pixel(&map.map, i))
                && v.sdf[j] > 0.
                && v.z[j].is_finite()
            {
                let diff = near - (1.5 - v.z[j]);
                let edge = (v.sdf[j] / (0.03 * v.cam.scale)).clamp(0., 1.);
                let robust = (1. - (diff.abs() - 0.05).max(0.) / 0.115).clamp(0., 1.);
                let w = edge * robust;
                s = Vec2::new(diff * w, w);
                trust[i] = w;
            }
            bias.push(s);
        }
        let radius = (0.055 * map.map.ratio * v.cam.scale).round() as usize;
        blur_masked(&mut bias, side, radius.clamp(2, side / 4));
        for ((z, w), b) in depth.iter_mut().zip(&mut trust).zip(bias) {
            *z -= 0.93 * b.x / b.y.max(0.06);
            *w *= (b.y * 3.).clamp(0., 1.);
        }
        // Smooth changes of support so the strongest view can fade near edges.
        let mut mask: Vec<_> = trust.iter().map(|&w| Vec2::splat(w)).collect();
        blur_masked(&mut mask, side, side / 96);
        for (w, b) in trust.iter_mut().zip(mask) {
            *w = (*w * b.x).clamp(0., 1.);
        }
        let as_map = |raw| Map {
            raw,
            side,
            left: map.map.left,
            ratio: map.map.ratio,
        };
        Self {
            depth: as_map(depth),
            trust: as_map(trust),
            key,
        }
    }
}

fn subdivide(m: &mut Mesh) -> Result<()> {
    use std::collections::HashMap;
    require(
        m.t.len() <= 650000,
        "HQ subdivision budget exceeded, reduce base grid or mask noise",
    )?;
    let mut mid = HashMap::<(usize, usize), usize>::with_capacity(m.t.len() * 3 / 2);
    let mut tris = Vec::with_capacity(m.t.len() * 4);
    for &[a, b, c] in &m.t {
        let mut edge = |i: usize, j: usize| {
            *mid.entry((i.min(j), i.max(j))).or_insert_with(|| {
                let k = m.p.len();
                m.p.push((m.p[i] + m.p[j]) * 0.5);
                // Neither endpoint establishes a direct stereo match here.
                m.matched.push(false);
                k
            })
        };
        let (u, v, w) = (edge(a, b), edge(b, c), edge(c, a));
        tris.extend([[a, u, w], [b, v, u], [c, w, v], [u, v, w]]);
    }
    m.t = tris;
    m.normals();
    Ok(())
}

#[derive(Clone, Copy)]
struct Sample<'a> {
    depth: &'a Map,
    uv: Vec2,
    du: Vec2,
    near: f32,
    cosine: f32,
    weight: f32,
    index: usize,
}
impl Sample<'_> {
    fn distance(&self, t: f32) -> f32 {
        let value = self
            .depth
            .sample(self.uv + t * self.du)
            .unwrap_or(self.near);
        self.near + t * self.cosine - value
    }
}
// Fused truncated signed distance along a normal column. Positive points
// lie toward the camera. The hull prior decays as evidence increases.
fn zero(samples: &[Sample<'_>], band: f32, trunc: f32, prior: f32) -> f32 {
    let sdf = |t: f32| {
        let mut sum = t * prior;
        for s in samples {
            sum += s.weight * s.distance(t).clamp(-trunc, trunc);
        }
        sum
    };
    let (mut lo, mut hi) = (-band, band);
    for _ in 0..10 {
        let t = (lo + hi) * 0.5;
        let f = sdf(t);
        if f.abs() < 1e-8 {
            return t;
        }
        if f > 0. { hi = t } else { lo = t }
    }
    (lo + hi) * 0.5
}

#[derive(Clone, Copy, Default)]
struct Proposal {
    amount: f32,
    votes: u8,
    conflict: bool,
    primary: u8,
    dominance: f32,
}
// Attenuate proposals that would extend the surface beyond a silhouette,
// while allowing inward carving. Fade out pre-existing mask discrepancies.
fn protect_contours(p: Vec3, n: Vec3, t: f32, views: &[View], step: f32) -> f32 {
    let q = p + n * t;
    let mut excess = 0f32;
    for v in views {
        let scale = v.cam.scale;
        let uv = v.cam.project(p);
        let before = v.distance(uv) / scale;
        if before > t.abs() + step || before < -3. * step {
            continue;
        }
        let after = v.distance(v.cam.project(q)) / scale;
        let outside = before.min(0.) - after.min(0.);
        let confidence = (1. + before.min(0.) / (step * 3.)).clamp(0., 1.);
        excess = excess.max(confidence * outside);
    }
    t / (1. + (excess / (1.05 * step)).powi(2)).sqrt()
}
fn propose(p: Vec3, n: Vec3, views: &[View], targets: &[Target], step: f32) -> Proposal {
    let mut samples = Vec::with_capacity(12);
    let mut max_weight = 0.;
    let mut total = 0.;
    let mut best = 0;
    let mut thickness = 0.25f32;
    for (i, (v, target)) in views.iter().zip(targets).enumerate() {
        let cam = v.cam;
        let cosine = n.dot(cam.eye);
        if cosine < -0.965 {
            if let Some(k) = v.index(cam.project(p))
                && v.z[k].is_finite()
            {
                thickness = thickness.min((cam.depth(p) - v.z[k]).abs());
            }
            continue;
        }
        if cosine < 0.38 || i % 5 == 4 {
            continue;
        }
        let uv = cam.project(p);
        let Some(k) = v.index(uv) else { continue };
        if !v.z[k].is_finite() {
            continue;
        }
        let visibility = (1. - (cam.depth(p) - v.z[k]).abs() / (step * 3.)).clamp(0., 1.);
        let Some(trust) = target.trust.sample(uv) else {
            continue;
        };
        if trust * visibility < 0.001 {
            continue;
        }
        let near = p.dot(cam.eye);
        let du = Vec2::new(n.dot(cam.right), -n.dot(cam.up)) * cam.scale;
        let priority = if target.key { 18. } else { 1. };
        let weight = priority * cosine.powi(10) * trust * visibility;
        if weight < 1e-4 {
            continue;
        }
        let s = Sample {
            depth: &target.depth,
            uv,
            du,
            near,
            cosine,
            weight,
            index: i,
        };
        if weight > max_weight {
            best = samples.len();
            max_weight = weight;
        }
        total += weight;
        samples.push(s);
    }
    if samples.is_empty() {
        return Proposal::default();
    }
    let band = (thickness * 0.23).clamp(step, 0.041);
    let trunc = (band * 0.65).clamp(0.006, 0.022);
    let t = zero(&samples, band, trunc, 0.12 + 0.048 * total);
    let votes = samples
        .iter()
        .filter(|s| s.distance(t).abs() < 0.009 && s.weight > 0.015)
        .count();
    let conflict = samples
        .iter()
        .filter(|s| s.weight > 0.04 && s.distance(t).abs() > 0.017)
        .count()
        >= 2;
    Proposal {
        amount: protect_contours(p, n, t, views, step),
        votes: votes as u8,
        conflict,
        primary: (samples[best].index + 1) as u8,
        dominance: max_weight / total,
    }
}
fn smooth(v: &mut Vec<Vec3>, adj: &[Vec<usize>], iters: usize) {
    let mut tmp = v.clone();
    for _ in 0..iters {
        for (i, nn) in adj.iter().enumerate() {
            let mean = nn.iter().map(|&j| v[j]).sum::<Vec3>() / nn.len() as f32;
            tmp[i] = v[i].lerp(mean, 0.72);
        }
        std::mem::swap(v, &mut tmp);
    }
}
fn apply_offsets(
    m: &mut Mesh,
    normals: &[Vec3],
    proposed: &mut [Proposal],
    adj: &[Vec<usize>],
    cancel: &AtomicBool,
) -> Result<()> {
    let original = m.p.clone();
    for _ in 0..2 {
        let old = proposed.to_vec();
        for (i, s) in proposed.iter_mut().enumerate() {
            let mean = adj[i].iter().map(|&j| old[j].amount).sum::<f32>() / adj[i].len() as f32;
            s.amount += 0.36 * (mean - s.amount);
        }
    }
    // Backtrack locally, retaining smaller valid shifts on steep triangles.
    let mut reduce = vec![false; m.p.len()];
    for pass in 0..=m.p.len() + 6 {
        checkpoint(cancel)?;
        for (i, p) in m.p.iter_mut().enumerate() {
            *p = original[i] + normals[i] * proposed[i].amount;
        }
        reduce.fill(false);
        for &[a, b, c] in &m.t {
            let area = |p: &[Vec3]| (p[b] - p[a]).cross(p[c] - p[a]);
            let old = area(&original);
            if old.dot(area(&m.p)) < old.length_squared() * 0.1 {
                for i in [a, b, c] {
                    reduce[i] = true;
                }
            }
        }
        if !reduce.contains(&true) {
            return Ok(());
        }
        for (i, &bad) in reduce.iter().enumerate() {
            if bad {
                proposed[i].amount *= if pass >= 6 { 0. } else { 0.55 };
                for &j in &adj[i] {
                    if !reduce[j] {
                        proposed[j].amount *= 0.86;
                    }
                }
            }
        }
    }
    Err(Error::Invalid("could not stabilize folded faces".into()))
}

pub(crate) fn apply(
    m: &mut Mesh,
    views: &mut [View],
    b: &Bundle,
    dir: &Path,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Fusion> {
    let registration = views
        .par_iter_mut()
        .zip(&b.predictions)
        .enumerate()
        .map(|(i, (v, pr))| {
            checkpoint(cancel)?;
            if i % 5 == 4 || !b.settings.align {
                return Ok(None);
            }
            let map = load_map(v, pr, dir)?;
            Ok(refine_camera(v, &map, &b.settings))
        })
        .collect::<Result<Vec<_>>>()?;
    render::depths(views, m, cancel)?;
    let maps = views
        .par_iter()
        .zip(&b.predictions)
        .map(|(v, pr)| {
            checkpoint(cancel)?;
            prepare(v, pr, dir, out)
        })
        .collect::<Result<Vec<_>>>()?;
    let refs = references(views, &maps, out, cancel)?;
    let targets = maps
        .par_iter()
        .zip(views.par_iter())
        .map(|(map, v)| {
            checkpoint(cancel)?;
            let key = map.map.side == HI || (2. * v.yaw.to_radians()).cos().abs() > 0.986;
            Ok(Target::new(map, v, key))
        })
        .collect::<Result<Vec<_>>>()?;
    let base = m.p.len();
    let mut axes = m.n.clone();
    smooth(&mut axes, &m.neighbors(), 18);
    subdivide(m)?;
    let adj = m.neighbors();
    for nn in adj.iter().skip(base) {
        let n = nn
            .iter()
            .filter(|&&j| j < base)
            .map(|&j| axes[j])
            .sum::<Vec3>();
        axes.push(n * 0.5);
    }
    smooth(&mut axes, &adj, 6);
    for (i, axis) in axes.iter_mut().enumerate() {
        *axis = axis.try_normalize().unwrap_or(m.n[i]);
    }
    let step = surface::SIDE / b.settings.grid as f32;
    let mut changes =
        m.p.par_iter()
            .zip(&axes)
            .map(|(&p, &n)| {
                checkpoint(cancel)?;
                Ok(propose(p, n, views, &targets, step))
            })
            .collect::<Result<Vec<_>>>()?;
    let original = m.p.clone();
    apply_offsets(m, &axes, &mut changes, &adj, cancel)?;
    m.normals();
    let mut held = vec![];
    for (i, v) in views.iter().enumerate().filter(|(i, _)| i % 5 == 4) {
        checkpoint(cancel)?;
        let mut before = 0f64;
        let mut after = 0f64;
        let mut samples = 0;
        for j in 0..base {
            let p = original[j];
            let q = m.p[j];
            let uv = v.cam.project(p);
            if v.cam.eye.dot(axes[j]) < 0.6
                || v.visible(p, step * 1.5).is_none()
                || targets[i].trust.sample(uv).unwrap_or(0.) < 0.35
            {
                continue;
            }
            if let (Some(a), Some(b)) = (
                targets[i].depth.sample(uv),
                targets[i].depth.sample(v.cam.project(q)),
            ) {
                before += (p.dot(v.cam.eye) - a).abs() as f64;
                after += (q.dot(v.cam.eye) - b).abs() as f64;
                samples += 1;
            }
        }
        held.push(json!({"frame":v.frame,"samples":samples,"mae_before":(samples>0).then(||before/samples as f64),"mae_after":(samples>0).then(||after/samples as f64)}));
    }
    let moved = changes.iter().filter(|s| s.amount.abs() > 1.0e-5).count();
    let conflicts = changes.iter().filter(|s| s.conflict).count();
    let dominated = changes
        .iter()
        .filter(|s| s.amount.abs() > 1.0e-5 && s.dominance > 0.75)
        .count();
    let stats = json!({"base_vertices":base,"references":refs,"aligned_maps":maps.iter().filter(|m|m.fit.usable).count(),"adjusted_vertices":moved,"conflicting_vertices":conflicts,"dominant_view_vertices":dominated,"held_out_relief":held,"camera_updates":registration.iter().flatten().collect::<Vec<_>>()});
    let history = json!({"id":"op-2","operation":"tsdf.v1","model":b.model,"model_sha256":b.model_sha256,"device":b.device,"runtime":b.runtime,"detail_run":b.detail_run,"depth_manifest_sha256":digest(&dir.join("depth.json"))?,"holdout":"every fifth neural map, one-based"});
    let evidence = changes
        .iter()
        .map(|s| Evidence {
            shift: s.amount,
            votes: s.votes,
            conflict: s.conflict,
        })
        .collect();
    let primary = Some(changes.iter().map(|s| (s.primary, s.dominance)).collect());
    Ok(Fusion {
        evidence,
        primary,
        stats,
        history,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn map(raw: Vec<f32>, side: usize) -> Map {
        Map {
            side,
            raw,
            left: 0.,
            ratio: 1.,
        }
    }
    #[test]
    fn silhouette_preserves_interior_and_bounds_edge_move() {
        let v = View {
            frame: 0,
            time: 0.,
            yaw: 0.,
            w: 100,
            h: 100,
            cam: Camera::new(100, 100, 0., &Settings::default()),
            sdf: (0..10000).map(|i| 49.5 - (i % 100) as f32).collect(),
            z: vec![1.5; 10000],
            rgb: vec![],
            grey: vec![],
        };
        let eval = |p, t| protect_contours(p, Vec3::X, t, std::slice::from_ref(&v), 0.01);
        assert!(eval(Vec3::ZERO, 0.04).abs() < 0.011);
        assert_eq!(eval(Vec3::ZERO, -0.04), -0.04);
        assert_eq!(eval(-0.2 * Vec3::X, 0.04), 0.04);
    }

    #[test]
    fn oblique_ray_tracks_a_sloped_depth_map() {
        let depth = map((0..256).map(|i| 0.001 * (i % 16) as f32).collect(), 16);
        let s = Sample {
            depth: &depth,
            uv: Vec2::splat(7.),
            du: Vec2::new(100., 0.),
            near: 0.,
            cosine: 0.8,
            weight: 1.,
            index: 0,
        };
        // 0.8 t = 0.007 + 0.1 t
        assert!((zero(&[s], 0.04, 0.02, 0.) - 0.01).abs() < 0.00005);
    }
    #[test]
    fn zero_crossing_rejects_distant_depth() {
        let a = map(vec![0.012; 16], 4);
        let b = map(vec![0.9; 16], 4);
        let s = Sample {
            depth: &a,
            uv: Vec2::ONE,
            du: Vec2::ZERO,
            near: 0.,
            cosine: 1.,
            weight: 1.,
            index: 0,
        };
        let bad = Sample {
            depth: &b,
            weight: 0.1,
            ..s
        };
        let t = zero(&[s, s, s, bad], 0.04, 0.008, 0.);
        assert!((t - 0.012).abs() < 0.0004, "{t}");
        assert_eq!(zero(&[], 0.04, 0.01, 0.2), 0.);
    }
    #[test]
    fn subdivision_keeps_shared_edges() {
        let mut m = Mesh {
            p: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
            t: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
            matched: vec![true; 4],
            ..Mesh::default()
        };
        subdivide(&mut m).unwrap();
        assert_eq!(m.p.len(), 10);
        assert_eq!(m.t.len(), 16);
        assert_eq!(m.topology()["irregular_edges"], 0);
        assert_eq!(m.matched.iter().filter(|x| **x).count(), 4);
    }
    #[test]
    fn prevent_flipped_faces() {
        let mut m = Mesh {
            p: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            t: vec![[0, 1, 2]],
            ..Mesh::default()
        };
        let mut ev = [Proposal::default(); 3];
        ev[2].amount = -8.;
        let adj = m.neighbors();
        apply_offsets(
            &mut m,
            &[Vec3::Z, Vec3::Z, Vec3::Y],
            &mut ev,
            &adj,
            &AtomicBool::new(false),
        )
        .unwrap();
        let oriented = (m.p[1] - m.p[0]).cross(m.p[2] - m.p[0]);
        assert!(oriented.z >= 0.1);
    }
}
