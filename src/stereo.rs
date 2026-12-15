//! Local multi-view plane sweep around the silhouette surface.
use super::*;
use surface::Mesh;
use video::View;
const PATCH: usize = 25;

fn patch(v: &View, p: Vec3, x: Vec3, y: Vec3) -> Option<[f32; PATCH]> {
    let mut a = [0.; PATCH];
    let uv = v.cam.project(p);
    let du = v.cam.project(x) - v.cam.center;
    let dv = v.cam.project(y) - v.cam.center;
    let mut sum = 0.;
    for (i, val) in a.iter_mut().enumerate() {
        let loc = uv + du * ((i % 5) as f32 - 2.) + dv * ((i / 5) as f32 - 2.);
        let k = v.index(loc)?;
        if v.sdf[k] <= 0. {
            return None;
        }
        *val = v.grey[k] as f32;
        sum += *val;
    }
    let mut len = 0.;
    for val in &mut a {
        *val -= sum / PATCH as f32;
        len += *val * *val;
    }
    if len < 36. * PATCH as f32 {
        return None;
    }
    let inv = len.sqrt().recip();
    Some(a.map(|s| s * inv))
}
fn sweep(p: Vec3, n: Vec3, views: &[View], tol: f32) -> Option<f32> {
    let score = |v: &View| n.dot(v.cam.eye);
    let v = views
        .iter()
        .filter(|v| score(v) > 0.68 && v.visible(p, tol).is_some_and(|k| v.sdf[k] > 6.))
        .max_by(|a, b| score(a).total_cmp(&score(b)))?;
    let h = v.h as f32;
    let ray = v.cam.eye;
    let tangent = |dir: Vec3| (dir - ray * (dir.dot(n) / ray.dot(n))) * (1.7 / h);
    let (x, y) = (tangent(v.cam.right), tangent(v.cam.up));
    let reference = patch(v, p, x, y)?;
    let mut estimates = [0.; 2];
    for (side, d) in [-1., 1.].into_iter().enumerate() {
        let other = views
            .iter()
            .filter(|b| {
                let dot = b.cam.eye.dot(ray);
                b.cam.eye.dot(v.cam.right) * d > 0.
                    && (0.82..0.992).contains(&dot)
                    && score(b) > 0.5
                    && b.visible(p, tol).is_some()
            })
            .min_by(|a, b| {
                (a.cam.eye.dot(ray) - 0.95)
                    .abs()
                    .total_cmp(&(b.cam.eye.dot(ray) - 0.95).abs())
            })?;
        let mut best = (-1., 0.);
        let mut base = -1f32;
        // Search up to 2.4% of image height inside, 0.6% outside the hull.
        for k in -12..=3 {
            let z = k as f32 * 0.002;
            if let Some(q) = patch(other, p + ray * z, x, y) {
                let corr = reference.iter().zip(q).map(|(a, b)| a * b).sum::<f32>();
                if k == 0 {
                    base = corr
                }
                if corr > best.0 {
                    best = (corr, z)
                }
            }
        }
        if best.0 < 0.76 || best.0 - base < 0.06 || base < -0.5 {
            return None;
        }
        estimates[side] = best.1;
    }
    if (estimates[0] - estimates[1]).abs() > 0.005 {
        return None;
    }
    Some(0.5 * (estimates[0] + estimates[1]) * ray.dot(n))
}
pub fn refine(m: &mut Mesh, views: &[View], grid: usize, cancel: &AtomicBool) -> Result<usize> {
    let step = surface::SIDE / grid as f32;
    let matches: Vec<_> =
        m.p.par_iter()
            .zip(&m.n)
            .map(|(&p, &n)| {
                checkpoint(cancel)?;
                Ok(sweep(p, n, views, step * 1.5))
            })
            .collect::<Result<_>>()?;
    m.matched = matches.iter().map(Option::is_some).collect();
    let count = m.matched.iter().filter(|&&b| b).count();
    let adj = m.neighbors();
    let mut shifts: Vec<f32> = matches
        .iter()
        .map(|d| d.unwrap_or(0.).clamp(-1.5 * step, step))
        .collect();
    // Dampen isolated matches and avoid propagating offsets over sharp creases.
    for _ in 0..4 {
        let prior = shifts.clone();
        for (i, a) in adj.iter().enumerate() {
            let mut value = 0.;
            let mut weight = 0.;
            for &j in a {
                if m.n[i].dot(m.n[j]) > 0.7 {
                    value += prior[j];
                    weight += 1.;
                }
            }
            let w = if m.matched[i] { 2. } else { 0.5 };
            shifts[i] =
                (value + w * matches[i].unwrap_or(0.).clamp(-1.5 * step, step)) / (weight + w);
        }
    }
    for (i, p) in m.p.iter_mut().enumerate() {
        *p += m.n[i] * shifts[i];
    }
    m.normals();
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovers_textured_plane_and_rejects_flat_patch() {
        let h = 501;
        let z = -0.012;
        let mut views = vec![];
        for yaw in [-19., 0., 19.] {
            let cam = video::Camera::new(h, h, yaw, &Settings::default());
            let grey = (0..h * h)
                .map(|k| {
                    let u = ((k % h) as f32 - 250. - cam.right.z * z * h as f32) / cam.right.x;
                    let v = (k / h) as f32 - 250.;
                    (128. + 68. * (0.42 * u + 0.27 * v).sin() + 38. * (0.36 * v - 0.18 * u).cos())
                        as u8
                })
                .collect();
            views.push(View {
                cam,
                frame: 0,
                time: 0.,
                yaw,
                w: h,
                h,
                grey,
                rgb: vec![],
                z: vec![1.5; h * h],
                sdf: vec![100.; h * h],
            });
        }
        let estimate = sweep(Vec3::ZERO, Vec3::Z, &views, 0.01).expect("correspondence");
        assert!((estimate - z).abs() <= 0.003, "{estimate}");
        views[1].grey.fill(120);
        assert!(sweep(Vec3::ZERO, Vec3::Z, &views, 0.01).is_none());
    }
}
