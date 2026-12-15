use super::*;
use detect::Chain;

pub(super) fn tangent(c: &Chain, i: usize) -> Vec2 {
    (c.points[(i + 1).min(c.points.len() - 1)] - c.points[i.saturating_sub(1)]).normalize_or_zero()
}

/// Estimate a single translation for the chain. Even samples choose it,
/// odd samples measure the same contrast polarity at the chosen location.
pub(super) fn check(v: &View, c: &Chain, ref_cam: Camera, xyz: &[Vec3]) -> Value {
    let mut best = f32::NEG_INFINITY;
    let mut chosen = Vec2::ZERO;
    let mut counts = [0usize; 2];
    let mut contrasts = 0.;
    let probes: Vec<_> = xyz
        .iter()
        .enumerate()
        .map(|(i, &point)| {
            let t = tangent(c, i);
            let direction = ref_cam.right * t.x - ref_cam.up * t.y;
            let normal = Vec2::new(direction.dot(v.cam.right), -direction.dot(v.cam.up))
                .normalize_or_zero()
                .perp()
                * c.radius;
            (v.cam.project(point), normal, v.cam.depth(point))
        })
        .collect();
    for y in -2..=2 {
        for x in -6..=6 {
            let d = Vec2::new(x as f32, y as f32);
            let mut measure = 0.;
            let mut observed = [0usize; 2];
            let mut contrast = 0.;
            for (i, &(p, n, z)) in probes.iter().enumerate() {
                let p = p + d;
                let Some(index) = v.index(p) else { continue };
                if (v.z[index] - z).abs() > 0.03 {
                    continue;
                }
                let pixel = |q| sample(v, q, |k| v.grey[k] as f32);
                let (Some(a), Some(b), Some(mid)) = (pixel(p - n), pixel(p + n), pixel(p)) else {
                    continue;
                };
                let value = ((mid - a) * c.sign).min((mid - b) * c.sign);
                if i % 2 == 0 {
                    measure += value.clamp(-28., 60.);
                } else {
                    observed[0] += 1;
                    observed[1] += usize::from(value >= 8.);
                    contrast += value;
                }
            }
            measure = measure / (probes.len().div_ceil(2) as f32) - 0.25 * d.length_squared();
            if measure > best {
                best = measure;
                counts = observed;
                chosen = d;
                contrasts = contrast;
            }
        }
    }
    let test = xyz.len() / 2;
    let mean = contrasts / counts[0].max(1) as f32;
    let matched = counts[1] * 2 >= test && counts[1] >= 3 && mean >= 8. && best >= 5.;
    json!({"frame":v.frame,"offset_px":chosen.to_array(),"observed":counts[0],"aligned":counts[1],
        "tested":test,"contrast":mean,"matched":matched})
}

pub(super) fn bump(v: &View, parts: &[u8], c: &Chain) -> (usize, usize, f32) {
    let mut values = vec![];
    for (i, &p) in c.points.iter().enumerate() {
        let n = tangent(c, i).perp() * c.radius;
        let depth = |q| -> Option<f32> {
            if parts[v.index(q)?] != c.part {
                return None;
            }
            sample(v, q, |k| v.z[k])
        };
        if let (Some(a), Some(b), Some(mid)) = (depth(p - n), depth(p + n), depth(p)) {
            let delta = (0.5 * (a + b) - mid) * v.cam.scale;
            if delta.abs() <= 4. {
                values.push(delta);
            }
        }
    }
    values.sort_by(f32::total_cmp);
    (
        values.len(),
        values.iter().filter(|&&d| d >= 0.05).count(),
        values.get(values.len() / 2).copied().unwrap_or_default(),
    )
}

/// Report geometric correspondences in the reference image. They do not
/// contribute to admission and never fabricate a missing counterpart.
pub(super) fn symmetries(lines: &[Chain], center: Vec2) -> Vec<Vec<Value>> {
    let mut hits = vec![vec![]; lines.len()];
    let means: Vec<_> = lines
        .iter()
        .map(|c| c.points.iter().sum::<Vec2>() / c.points.len() as f32)
        .collect();
    for (name, factor) in [
        ("mirror_x", Vec2::new(-1., 1.)),
        ("half_turn", Vec2::NEG_ONE),
    ] {
        let transform = |p: Vec2| center + (p - center) * factor;
        for (i, c) in lines.iter().enumerate() {
            let mut best = 0.6;
            let mut link = None;
            for (j, b) in lines.iter().enumerate() {
                if i == j
                    || c.sign != b.sign
                    || (c.length / b.length).max(b.length / c.length) > 1.55
                    || transform(means[i]).distance(means[j]) > 8. + 0.2 * c.length
                {
                    continue;
                }
                let fraction = |a: &Chain, b: &Chain| {
                    a.points
                        .iter()
                        .filter(|&&p| {
                            b.points
                                .iter()
                                .any(|&q| transform(p).distance_squared(q) <= 25.)
                        })
                        .count() as f32
                        / a.points.len() as f32
                };
                let score = fraction(c, b).min(fraction(b, c));
                if score > best {
                    best = score;
                    link = Some(j);
                }
            }
            if let Some(j) = link {
                hits[i].push(json!({"transform":name,"id":key(j),"coverage":best}));
            }
        }
    }
    hits
}
