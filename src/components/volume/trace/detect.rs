//! Trace bright and dark centrelines from local second derivatives. A step
//! edge alone is insufficient: both shoulders must contrast with the centre.
use super::*;

#[derive(Clone, Copy, Default)]
struct Ridge {
    n: Vec2,
    strength: f32,
    radius: f32,
    sign: f32,
    offset: f32,
}
pub(in crate::components::volume) struct Chain {
    pub points: Vec<Vec2>,
    pub sign: f32,
    pub radius: f32,
    pub strength: f32,
    pub length: f32,
    pub part: u8,
}

fn blur(input: &[f32], w: usize) -> Vec<f32> {
    let mut temp = input.to_vec();
    for stride in [1, w] {
        let src = temp.clone();
        for (i, p) in temp
            .iter_mut()
            .enumerate()
            .take(src.len() - 2 * stride)
            .skip(2 * stride)
        {
            if stride == 1 && (i % w < 2 || i % w + 2 >= w) {
                continue;
            }
            *p = (src[i - 2 * stride]
                + 4. * src[i - stride]
                + 6. * src[i]
                + 4. * src[i + stride]
                + src[i + 2 * stride])
                / 16.;
        }
    }
    temp
}

fn peaks(v: &View, parts: &[u8], cancel: &AtomicBool) -> Result<Vec<Ridge>> {
    let w = v.w;
    let mut map = vec![Ridge::default(); v.w * v.h];
    let mut grey: Vec<f32> = v.grey.iter().map(|&c| c as f32).collect();
    for (pass, radius) in [2.4, 4., 6.].into_iter().enumerate() {
        grey = blur(&grey, w);
        if pass == 2 {
            grey = blur(&grey, w);
        }
        for y in 9..v.h - 9 {
            if y % 64 == 0 {
                checkpoint(cancel)?;
            }
            for x in 9..w - 9 {
                let i = y * w + x;
                if parts[i] == 0 {
                    continue;
                }
                let c = grey[i];
                let xx = grey[i - 1] + grey[i + 1] - 2. * c;
                let yy = grey[i - w] + grey[i + w] - 2. * c;
                let xy =
                    0.25 * (grey[i + w + 1] + grey[i - w - 1] - grey[i + w - 1] - grey[i - w + 1]);
                let tr = xx + yy;
                let disc = ((xx - yy).powi(2) + 4. * xy * xy).sqrt();
                let lambda = 0.5 * (tr + disc.copysign(tr));
                if lambda.abs() < 1.25 || (tr - lambda).abs() > lambda.abs() * 0.72 {
                    continue;
                }
                let n = if (lambda - xx).abs() > (lambda - yy).abs() {
                    Vec2::new(xy, lambda - xx)
                } else {
                    Vec2::new(lambda - yy, xy)
                }
                .normalize_or_zero();
                let gradient =
                    0.5 * Vec2::new(grey[i + 1] - grey[i - 1], grey[i + w] - grey[i - w]);
                let shift = -gradient.dot(n) / lambda;
                if shift.abs() > 0.68 {
                    continue;
                }
                let p = Vec2::new(x as f32, y as f32) + n * shift;
                let side = |q: Vec2| -> Option<f32> {
                    if parts[v.index(q)?] != parts[i] {
                        return None;
                    }
                    sample(v, q, |k| grey[k])
                };
                let (Some(a), Some(b)) = (side(p - n * radius), side(p + n * radius)) else {
                    continue;
                };
                let sign = -lambda.signum();
                let strength = ((c - a) * sign).min((c - b) * sign);
                if strength >= 10. && strength > map[i].strength * 1.12 {
                    map[i] = Ridge {
                        n,
                        strength,
                        radius,
                        sign,
                        offset: shift,
                    };
                }
            }
        }
    }
    Ok(map)
}

pub(in crate::components::volume) fn chains(
    v: &View,
    parts: &[u8],
    cancel: &AtomicBool,
) -> Result<Vec<Chain>> {
    let map = peaks(v, parts, cancel)?;
    let mut seeds: Vec<_> = (0..map.len()).filter(|&i| map[i].strength >= 18.).collect();
    seeds.sort_by(|&a, &b| map[b].strength.total_cmp(&map[a].strength));
    let mut used = vec![false; map.len()];
    let mut lines = vec![];
    let pos = |i: usize| Vec2::new((i % v.w) as f32, (i / v.w) as f32) + map[i].n * map[i].offset;
    for (k, &seed) in seeds.iter().take(100_000).enumerate() {
        if k % 1024 == 0 {
            checkpoint(cancel)?;
        }
        if used[seed] {
            continue;
        }
        let s = map[seed];
        let mut ids = vec![seed];
        used[seed] = true;
        for dir in [-1., 1.] {
            let mut i = seed;
            let mut tangent = s.n.perp() * dir;
            for _ in 0..100 {
                let mut best = 0.;
                let mut next = None;
                for y in i / v.w - 3..=i / v.w + 3 {
                    for x in i % v.w - 3..=i % v.w + 3 {
                        let j = y * v.w + x;
                        let r = map[j];
                        if used[j] || r.sign != s.sign || parts[j] != parts[seed] {
                            continue;
                        }
                        let d = pos(j) - pos(i);
                        let len = d.length();
                        if !(0.58..=3.25).contains(&len) {
                            continue;
                        }
                        let t = r.n.perp() * r.n.perp().dot(tangent).signum();
                        let alignment = t.dot(tangent);
                        let forward = d.dot(tangent) / len;
                        if alignment < 0.7 || forward < 0.79 || d.dot(t) / len < 0.7 {
                            continue;
                        }
                        let score =
                            forward + alignment * 0.6 - 0.18 * len + 0.002 * r.strength.min(80.);
                        if score > best {
                            best = score;
                            next = Some((j, t));
                        }
                    }
                }
                let Some((j, t)) = next else {
                    break;
                };
                tangent = (t * 0.75 + tangent * 0.25).normalize_or_zero();
                used[j] = true;
                ids.push(j);
                i = j;
            }
            if dir < 0. {
                ids.reverse();
            }
        }
        if ids.len() < 9 {
            continue;
        }
        let mut points = vec![pos(ids[0])];
        for q in ids.windows(3) {
            let p = (pos(q[0]) + 2. * pos(q[1]) + pos(q[2])) * 0.25;
            if p.distance(*points.last().unwrap()) >= 2.1 {
                points.push(p);
            }
        }
        let end = pos(*ids.last().unwrap());
        if end.distance(*points.last().unwrap()) >= 1. {
            points.push(end);
        }
        let length = points.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
        if length < 16. || points.len() < 5 || points.len() > 128 {
            continue;
        }
        let avg =
            |f: fn(Ridge) -> f32| ids.iter().map(|&i| f(map[i])).sum::<f32>() / ids.len() as f32;
        let strength = avg(|r| r.strength);
        if strength < 16. {
            continue;
        }
        lines.push(Chain {
            points,
            sign: s.sign,
            radius: avg(|r| r.radius),
            strength,
            length,
            part: parts[seed],
        });
        if lines.len() >= 1600 {
            break;
        }
    }
    let merit = |l: &Chain| l.length.sqrt() * l.strength.min(65.);
    lines.sort_by(|a, b| merit(b).total_cmp(&merit(a)));
    lines.truncate(384);
    Ok(lines)
}
