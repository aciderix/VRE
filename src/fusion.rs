//! Align each relative inverse-depth map to the pre-fusion surface, then
//! combine local relief estimates from separated, visible cameras.
pub(crate) mod tsdf;
use super::*;
use depth::{Bundle, N, Prediction};
use surface::Mesh;
use video::View;

#[derive(Clone, Copy, Serialize, Default)]
struct Fit {
    scale: f32,
    offset: f32,
    correlation: f32,
    samples: usize,
    usable: bool,
}
fn regress(samples: &[(f32, f32)]) -> Fit {
    let mut fit = Fit {
        samples: samples.len(),
        ..Fit::default()
    };
    if samples.len() < 100 {
        return fit;
    }
    for k in 0..4 {
        let (mut w, mut x, mut y, mut xx, mut xy, mut yy) = (0., 0., 0., 0., 0., 0.);
        for &(a, b) in samples {
            let residual = (fit.scale * a + fit.offset - b).abs();
            let wt = if k == 0 {
                1.
            } else {
                (0.025 / residual.max(0.025)) as f64
            };
            let (a, b) = (a as f64, b as f64);
            w += wt;
            x += wt * a;
            y += wt * b;
            xx += wt * a * a;
            xy += wt * a * b;
            yy += wt * b * b;
        }
        let (vx, vy, cov) = (xx - x * x / w, yy - y * y / w, xy - x * y / w);
        if vx < 1e-8 || vy < 1e-8 {
            return Fit {
                samples: samples.len(),
                ..Fit::default()
            };
        }
        let scale = cov / vx;
        fit.scale = scale as f32;
        fit.offset = ((y - scale * x) / w) as f32;
        fit.correlation = (cov / (vx * vy).sqrt()).clamp(-1., 1.) as f32;
    }
    fit.usable = fit.correlation >= 0.35 && fit.scale > 0.;
    fit
}
struct Map {
    side: usize,
    raw: Vec<f32>,
    left: f32,
    ratio: f32,
}
impl Map {
    fn sample(&self, uv: Vec2) -> Option<f32> {
        let u = (uv.x - self.left + 0.5) * self.ratio - 0.5;
        let v = (uv.y + 0.5) * self.ratio - 0.5;
        if u < -0.5 || v < -0.5 || u >= self.side as f32 - 0.5 || v >= self.side as f32 - 0.5 {
            return None;
        }
        let (u, v) = (
            u.clamp(0., (self.side - 1) as f32),
            v.clamp(0., (self.side - 1) as f32),
        );
        let x = (u as usize).min(self.side - 2);
        let y = (v as usize).min(self.side - 2);
        let row = |k: usize| {
            let i = k * self.side + x;
            self.raw[i] + (self.raw[i + 1] - self.raw[i]) * (u - x as f32)
        };
        Some(row(y) + (row(y + 1) - row(y)) * (v - y as f32))
    }
}
struct Aligned {
    map: Map,
    fit: Fit,
}
fn prepare(view: &View, prior: &Prediction, bundle: &Path, output: &Path) -> Result<Aligned> {
    let mut map = load_map(view, prior, bundle)?;
    if let Some(raw) = prior.detail(bundle)? {
        map = tsdf::combine(map, raw, view);
    }
    write_map(view, prior, map, output)
}
fn load_map(view: &View, prior: &Prediction, bundle: &Path) -> Result<Map> {
    let map = Map {
        side: N,
        raw: prior.values(bundle, view)?,
        left: prior.crop[2] as f32,
        ratio: N as f32 / prior.crop[4] as f32,
    };
    Ok(map)
}
fn write_map(view: &View, prior: &Prediction, map: Map, output: &Path) -> Result<Aligned> {
    let mut samples = vec![];
    for y in (0..view.h).step_by(4) {
        for x in (0..view.w).step_by(4) {
            let k = y * view.w + x;
            if view.sdf[k] > 3.
                && view.z[k].is_finite()
                && let Some(s) = map.sample(Vec2::new(x as f32, y as f32))
            {
                samples.push((s, 1.5 - view.z[k]));
            }
        }
    }
    let fit = regress(&samples);
    // Keep the relative inverse depth even if relative alignment was rejected.
    let lo = map.raw.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = map.raw.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut bytes = Vec::with_capacity(view.w * view.h * 2);
    for y in 0..view.h {
        for x in 0..view.w {
            let val = if view.sdf[y * view.w + x] > 0. {
                map.sample(Vec2::new(x as f32, y as f32)).map_or(0, |s| {
                    1 + (((s - lo) / (hi - lo).max(1e-8)).clamp(0., 1.) * 65534.).round() as u16
                })
            } else {
                0
            };
            bytes.extend(val.to_be_bytes());
        }
    }
    let folder = output.join(format!("frame-{:06}", view.frame));
    fs::create_dir(&folder)?;
    fs::write(
        folder.join("neural.png"),
        render::png_bytes(view.w, view.h, 2, &bytes)?,
    )?;
    fs::write(
        folder.join("alignment.json"),
        serde_json::to_vec_pretty(
            &json!({"frame":view.frame,"raw_min":lo,"raw_max":hi,"fit":fit,"prediction_sha256":prior.sha256,"detail_sha256":prior.detail_sha256,"map_size":map.side}),
        )?,
    )?;
    Ok(Aligned { map, fit })
}
impl Aligned {
    // Subtract a robust local bias. Silhouette fitting fixes the low frequencies.
    fn observation(&self, v: &View, p: Vec3, n: Vec3, tol: f32) -> Option<f32> {
        let cosine = v.cam.eye.dot(n);
        if !self.fit.usable || cosine < 0.58 {
            return None;
        }
        let idx = v.visible(p, tol)?;
        if v.sdf[idx] < 4. {
            return None;
        }
        let uv = v.cam.project(p);
        let predicted = |q| {
            self.map
                .sample(q)
                .map(|s| self.fit.scale * s + self.fit.offset)
        };
        let center = predicted(uv)? - p.dot(v.cam.eye);
        if center.abs() > 0.12 {
            return None;
        }
        let mut sum = 0.;
        let mut weight = 0.;
        for delta in RING {
            let q = uv + Vec2::from(delta) * (0.036 * v.cam.scale);
            if let Some(i) = v.index(q)
                && v.sdf[i] >= 3.
                && (v.z[i] - v.z[idx]).abs() < 0.065
                && let Some(near) = predicted(q)
            {
                let diff = near - (1.5 - v.z[i]);
                if diff.abs() < 0.12 {
                    sum += diff;
                    weight += 1.;
                }
            }
        }
        if weight < 6. {
            return None;
        }
        // At fixed image coordinates a normal displacement changes depth by d/cos.
        Some((center - 0.92 * sum / weight) * cosine)
    }
}
const RING: [[f32; 2]; 12] = [
    [1., 0.],
    [0.866, 0.5],
    [0.5, 0.866],
    [0., 1.],
    [-0.5, 0.866],
    [-0.866, 0.5],
    [-1., 0.],
    [-0.866, -0.5],
    [-0.5, -0.866],
    [0., -1.],
    [0.5, -0.866],
    [0.866, -0.5],
];
#[derive(Clone, Copy, Default)]
pub(crate) struct Evidence {
    pub shift: f32,
    pub votes: u8,
    pub conflict: bool,
}
fn consensus(samples: &mut [(f32, Vec3)], step: f32) -> Evidence {
    if samples.len() < 3 {
        return Evidence::default();
    }
    samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let median = samples[samples.len() / 2].0;
    let mut count = 0;
    let mut total = 0.;
    let mut first = None;
    let mut separated = false;
    for &(value, eye) in samples.iter() {
        if (value - median).abs() <= 0.006 {
            count += 1;
            total += value;
            if eye.dot(*first.get_or_insert(eye)) < 0.978 {
                separated = true
            }
        }
    }
    let conflict = count * 2 <= samples.len() || count < 3;
    if conflict || !separated {
        return Evidence {
            conflict,
            ..Evidence::default()
        };
    }
    Evidence {
        votes: count as u8,
        shift: (total / count as f32).clamp(-2. * step, 1.25 * step),
        conflict: false,
    }
}
pub(crate) struct Fusion {
    pub evidence: Vec<Evidence>,
    pub primary: Option<Vec<(u8, f32)>>,
    pub stats: Value,
    pub history: Value,
}
fn deform(m: &mut Mesh, ev: &mut [Evidence]) {
    let adj = m.neighbors();
    // Boundary taper. With a binary inlier mask even a smooth depth field
    // creates a step at the edge of a disagreement or an occlusion.
    let mut coverage: Vec<f32> = ev
        .iter()
        .map(|e| if e.votes > 0 { 1. } else { 0. })
        .collect();
    for _ in 0..6 {
        let last: Vec<_> = ev.iter().map(|e| e.shift).collect();
        let prior = coverage.clone();
        for (i, e) in ev.iter_mut().enumerate() {
            coverage[i] = adj[i].iter().map(|&j| prior[j]).sum::<f32>() / adj[i].len() as f32;
            if e.votes == 0 {
                continue;
            }
            let mut sum = 0.;
            let mut w = 0.;
            for &j in &adj[i] {
                if m.n[i].dot(m.n[j]) > 0.75 {
                    sum += last[j];
                    w += 1.;
                }
            }
            e.shift = (sum + 2. * last[i]) / (w + 2.);
        }
    }
    let before = m.p.clone();
    for (i, p) in m.p.iter_mut().enumerate() {
        let fade = ((coverage[i] - 0.26) / 0.74).clamp(0., 1.);
        ev[i].shift *= fade * fade * (3. - 2. * fade);
        if ev[i].shift.abs() < 1e-5 {
            ev[i].shift = 0.;
        }
        *p += m.n[i] * ev[i].shift;
    }
    // Roll back moves touching flipped or collapsed triangles until stable.
    loop {
        let mut changed = false;
        for &[a, b, c] in &m.t {
            let area = |p: &[Vec3]| (p[b] - p[a]).cross(p[c] - p[a]);
            let old = area(&before);
            if area(&m.p).dot(old) < 0.2 * old.length_squared() {
                for i in [a, b, c] {
                    if ev[i].shift != 0. {
                        ev[i].shift = 0.;
                        m.p[i] = before[i];
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    m.normals();
}
pub(crate) fn apply(
    m: &mut Mesh,
    views: &[View],
    b: &Bundle,
    dir: &Path,
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Fusion> {
    let maps = views
        .par_iter()
        .zip(&b.predictions)
        .map(|(v, pr)| {
            checkpoint(cancel)?;
            prepare(v, pr, dir, out)
        })
        .collect::<Result<Vec<_>>>()?;
    let references = references(views, &maps, out, cancel)?;
    let step = surface::SIDE / b.settings.grid as f32;
    let mut ev =
        m.p.par_iter()
            .zip(&m.n)
            .map(|(&p, &n)| {
                checkpoint(cancel)?;
                let mut obs = [(0., Vec3::ZERO); 48];
                let mut count = 0;
                for (i, (v, map)) in views.iter().zip(&maps).enumerate() {
                    if i % 5 != 4
                        && let Some(value) = map.observation(v, p, n, 1.5 * step)
                    {
                        obs[count] = (value, v.cam.eye);
                        count += 1;
                    }
                }
                Ok(consensus(&mut obs[..count], step))
            })
            .collect::<Result<Vec<_>>>()?;
    // A tangent sight line constrains silhouette motion, even if it is
    // unsuitable for estimating the displacement itself.
    for (j, e) in ev.iter_mut().enumerate() {
        if e.shift != 0.
            && views.iter().any(|v| {
                v.cam.eye.dot(m.n[j]).abs() < 0.25
                    && v.visible(m.p[j], step)
                        .is_some_and(|k| v.sdf[k] < step * v.cam.scale * 1.5)
            })
        {
            e.votes = 0;
            e.shift = 0.;
        }
    }
    let original = m.p.clone();
    let normals = m.n.clone();
    deform(m, &mut ev);
    let mut validation = vec![];
    for (i, (map, v)) in maps.iter().zip(views).enumerate() {
        if i % 5 != 4 {
            continue;
        }
        checkpoint(cancel)?;
        let (mut before, mut after, mut count) = (0f64, 0f64, 0usize);
        for (j, e) in ev.iter().enumerate() {
            if e.shift != 0.
                && let Some(held) = map.observation(v, original[j], normals[j], 1.5 * step)
            {
                before += held.abs() as f64;
                after += (held - e.shift).abs() as f64;
                count += 1;
            }
        }
        validation.push(json!({"frame":v.frame,"samples":count,"mae_before":(count>0).then(||before/count as f64),"mae_after":(count>0).then(||after/count as f64)}));
    }
    let moved = ev.iter().filter(|e| e.shift.abs() > 1e-6).count();
    let clashes = ev.iter().filter(|e| e.conflict).count();
    let stats = json!({"references":references,"aligned_maps":maps.iter().filter(|m|m.fit.usable).count(),"adjusted_vertices":moved,"conflicting_vertices":clashes,"held_out_relief":validation});
    let history = json!({"id":"op-2","operation":"fuse.v1","model":b.model,"model_sha256":b.model_sha256,"device":b.device,"runtime":b.runtime,"depth_manifest_sha256":digest(&dir.join("depth.json"))?,"holdout":"every fifth image, one-based"});
    Ok(Fusion {
        evidence: ev,
        primary: None,
        stats,
        history,
    })
}

fn references(
    views: &[View],
    maps: &[Aligned],
    out: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<Value>> {
    // Pick at most four source patches. Never treat a missing rear view
    // as a frontal observation, or duplicate the endpoint of a partial arc.
    let mut references = vec![];
    for quarter in 0..4 {
        checkpoint(cancel)?;
        let target = (quarter as f32 * 90.).to_radians();
        let delta = |v: &View| (v.yaw.to_radians() - target).cos();
        if let Some((v, map)) = views
            .iter()
            .zip(maps)
            .filter(|(v, m)| m.fit.usable && delta(v) > 0.88)
            .max_by(|(a, _), (b, _)| delta(a).total_cmp(&delta(b)))
        {
            let id = format!("frame-{:06}", v.frame);
            let folder = out.join(&id);
            patch(v, &map.map, map.fit, &folder)?;
            let file = folder.join("neural-reference.ply");
            if file.is_file() {
                references.push(json!({"view":id,"path":format!("{id}/neural-reference.ply"),"sha256":digest(&file)?,"geometry":"single_view_inferred"}));
            }
        }
    }
    Ok(references)
}

// An open, single-view reference, kept separate from multi-view geometry.
// It preserves the model's fine predictions even where other views disagree.
fn patch(view: &View, map: &Map, fit: Fit, folder: &Path) -> Result<()> {
    use std::io::Write;
    let mut ids = vec![None; map.side * map.side];
    let mut points = vec![];
    let mut triangles = Vec::new();
    for (i, id) in ids.iter_mut().enumerate() {
        let uv = (Vec2::new((i % map.side) as f32, (i / map.side) as f32) + Vec2::splat(0.5))
            / map.ratio
            - Vec2::splat(0.5)
            + Vec2::new(map.left, 0.);
        let Some(k) = view.index(uv) else { continue };
        if view.sdf[k] < 1.5 {
            continue;
        }
        let near = map.raw[i] * fit.scale + fit.offset;
        if near.abs() > 0.9 {
            continue;
        }
        let xy = (uv - view.cam.center) / view.cam.scale;
        let pos = view.cam.right * xy.x - view.cam.up * xy.y + view.cam.eye * near;
        *id = Some(points.len() as u32);
        points.push((pos, k));
    }
    for y in 0..map.side - 1 {
        for x in 0..map.side - 1 {
            let i = y * map.side + x;
            for tri in [
                [i, i + map.side, i + 1],
                [i + 1, i + map.side, i + map.side + 1],
            ] {
                if let [Some(a), Some(b), Some(c)] = tri.map(|k| ids[k]) {
                    let [p, q, r] = [a, b, c].map(|j| points[j as usize].0);
                    if p.distance(q).max(p.distance(r)).max(q.distance(r)) < 0.018 {
                        triangles.push([a, b, c]);
                    }
                }
            }
        }
    }
    if triangles.is_empty() {
        return Ok(());
    }
    let mut w = io::BufWriter::new(fs::File::create(folder.join("neural-reference.ply"))?);
    writeln!(
        w,
        "ply\nformat binary_little_endian 1.0\ncomment VRE single view inferred relative open surface\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face {}\nproperty list uchar int vertex_indices\nend_header",
        points.len(),
        triangles.len()
    )?;
    for (p, k) in points {
        for x in p.to_array() {
            w.write_all(&x.to_le_bytes())?;
        }
        w.write_all(&view.rgb[3 * k..3 * k + 3])?;
    }
    for tri in triangles {
        w.write_all(&[3])?;
        for idx in tri {
            w.write_all(&idx.to_le_bytes())?;
        }
    }
    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inverse_depth_affine_alignment() {
        let mut data: Vec<_> = (0..500)
            .map(|i| {
                let x = i as f32 / 250.;
                (x, 0.2 * x - 0.1)
            })
            .collect();
        for i in (0..500).step_by(20) {
            data[i].1 += 0.7;
        }
        let f = regress(&data);
        assert!(f.usable && (f.scale - 0.2).abs() < 0.005 && (f.offset + 0.1).abs() < 0.005);
        assert!(!regress(&[(1., 2.); 150]).usable);
        assert!(!regress(&data.iter().map(|(x, y)| (*x, -y)).collect::<Vec<_>>()).usable);
    }
    #[test]
    fn depth_consensus_requires_baseline_and_rejects_bad_views() {
        let mut values = [
            (0.004, Vec3::Z),
            (0.003, Vec3::X),
            (0.005, Vec3::Y),
            (0.2, Vec3::X),
        ];
        let e = consensus(&mut values, 0.01);
        assert_eq!(e.votes, 3);
        assert!((e.shift - 0.004).abs() < 0.00001);
        assert_eq!(consensus(&mut [(0.01, Vec3::Z); 5], 0.01).votes, 0);
        let mut bad = [(0.03, Vec3::Z), (-0.02, Vec3::X), (0., Vec3::Y)];
        assert!(consensus(&mut bad, 0.01).conflict);
    }
    #[test]
    fn synthetic_relief_moves_outward_without_flipping_faces() {
        let mut mesh = Mesh {
            p: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            t: vec![[0, 1, 2]],
            ..Mesh::default()
        };
        mesh.normals();
        let mut ev = [Evidence {
            votes: 3,
            shift: 0.007,
            conflict: false,
        }; 3];
        deform(&mut mesh, &mut ev);
        assert!((mesh.p[0].z - 0.007).abs() < 1e-6 && mesh.n[0].z > 0.999);
    }
}
