//! Bounded multiview matching and motif consistency for a layered assembly.
use super::*;
use patterns::Found;
use relief::Field;

const PLANES: usize = 9;
const MID: usize = PLANES / 2;
pub(super) fn xy(i: usize, w: usize) -> Vec2 {
    Vec2::new((i % w) as f32, (i / w) as f32)
}
pub(super) fn rgb(v: &View, i: usize) -> Vec3 {
    let b = &v.rgb[3 * i..3 * i + 3];
    Vec3::new(b[0] as f32, b[1] as f32, b[2] as f32)
}
pub(super) fn sample(v: &View, p: Vec2) -> Option<Vec3> {
    if p.x < 0. || p.y < 0. || p.x >= (v.w - 1) as f32 || p.y >= (v.h - 1) as f32 {
        return None;
    }
    let i = p.y as usize * v.w + p.x as usize;
    let f = p.fract();
    let row = |k| rgb(v, k).lerp(rgb(v, k + 1), f.x);
    Some(row(i).lerp(row(i + v.w), f.y))
}
pub(super) fn error(a: Vec3, b: Vec3) -> f32 {
    (a - b).abs().element_sum() / 3.
}
pub(super) fn visible(v: &View, p: Vec3) -> bool {
    v.index(v.cam.project(p))
        .is_some_and(|k| (v.cam.depth(p) - v.z[k]).abs() < 0.027)
}
#[derive(Clone, Copy, Default)]
struct Cost {
    scores: [f32; PLANES],
    votes: u8,
}
fn cost(views: &[View], i: usize, z: f32, step: f32) -> Cost {
    let v = &views[0];
    let color = rgb(v, i);
    let p = unproject(v.cam, xy(i, v.w), z);
    let mut c = Cost::default();
    for q in &views[1..] {
        let cosine = q.cam.eye.dot(v.cam.eye);
        if !(0.42..0.995).contains(&cosine) || !visible(q, p) {
            continue;
        }
        let uv = q.cam.project(p);
        let du =
            -Vec2::new(q.cam.right.dot(v.cam.eye), -q.cam.up.dot(v.cam.eye)) * q.cam.scale * step;
        let mut scores = [0.; PLANES];
        let base_depth = q.cam.depth(p);
        for (k, s) in scores.iter_mut().enumerate() {
            let at = uv + du * (k as f32 - MID as f32);
            let d = base_depth + cosine * step * (k as f32 - MID as f32);
            let residual = q.index(at).map_or(0.018, |j| (q.z[j] - d).abs().min(0.018));
            let color_loss = sample(q, at).map_or(55., |b| error(b, color).min(55.));
            // Keep the depth prior even if view-dependent reflections invalidate RGB.
            *s = 3200. * residual + 0.075 * color_loss;
        }
        let weight = cosine * cosine;
        c.votes += 1;
        for (total, s) in c.scores.iter_mut().zip(scores) {
            *total += weight * (s - scores[MID]);
        }
    }
    c
}

// Pool the local score profiles without crossing component boundaries.
// A narrow minimum supported by several cameras is preferable to a noisy shift.
fn offset(costs: &[Cost], ids: &[u8], w: usize, i: usize) -> f32 {
    if costs[i].votes < 2 {
        return 0.;
    }
    let mut sum = [0.; PLANES];
    let mut weight = 0.;
    let x = i % w;
    let y = i / w;
    for b in y.saturating_sub(2)..=(y + 2).min(ids.len() / w - 1) {
        for a in x.saturating_sub(2)..=(x + 2).min(w - 1) {
            let j = b * w + a;
            if ids[j] != ids[i] || costs[j].votes < 2 {
                continue;
            }
            let r = 1. / (1. + (a.abs_diff(x).pow(2) + b.abs_diff(y).pow(2)) as f32 * 0.4);
            weight += r;
            for (s, m) in sum.iter_mut().zip(costs[j].scores) {
                *s += r * m;
            }
        }
    }
    for (k, s) in sum.iter_mut().enumerate() {
        *s = *s / weight + 0.18 * (k as f32 - MID as f32).powi(2);
    }
    let best = (0..PLANES)
        .min_by(|&a, &b| sum[a].total_cmp(&sum[b]))
        .unwrap();
    let gain = -sum[best];
    let mut position = best as f32;
    if (1..PLANES - 1).contains(&best) {
        let curve = sum[best - 1] - 2. * sum[best] + sum[best + 1];
        position += (0.5 * (sum[best - 1] - sum[best + 1]) / curve.max(0.001)).clamp(-0.5, 0.5);
    }
    (position - MID as f32) * (gain / (gain + 2.))
}
fn local(v: &View, i: usize, ids: &[u8], z: &[f32]) -> f32 {
    let mut sum = 0.;
    let mut n = 0.;
    let x = i % v.w;
    let y = i / v.w;
    for b in (y.saturating_sub(6)..=(y + 6).min(v.h - 1)).step_by(2) {
        for a in (x.saturating_sub(6)..=(x + 6).min(v.w - 1)).step_by(2) {
            let j = b * v.w + a;
            if ids[i] == ids[j] {
                sum += z[j];
                n += 1.;
            }
        }
    }
    if n > 0. { z[i] - sum / n } else { 0. }
}
fn motif(v: &View, ids: &[u8], z: &[f32], found: &Found) -> (Vec<f32>, Vec<u8>) {
    let mut signals = vec![0.; z.len()];
    let mut peers = vec![0; z.len()];
    let mut high = vec![0.; z.len()];
    let mut lookup = [None; 26];
    for (a, group) in found.groups.iter().enumerate() {
        for (b, t) in group.iter().enumerate() {
            lookup[t.id] = Some((a, b));
        }
    }
    for (i, &id) in ids.iter().enumerate() {
        if lookup[id as usize].is_some() {
            high[i] = local(v, i, ids, z);
        }
    }
    for (i, &id) in ids.iter().enumerate() {
        let Some((a, b)) = lookup[id as usize] else {
            continue;
        };
        let group = &found.groups[a];
        let anchor = group[b].inverse(xy(i, v.w));
        let mut sum = 0.;
        let mut weight = 1.;
        for t in group {
            if t.id == id as usize {
                continue;
            }
            if let Some(j) = v.index(t.to(anchor))
                && ids[j] as usize == t.id
            {
                let dc = error(rgb(v, i), rgb(v, j));
                if dc >= 68. {
                    continue;
                }
                let r = 1. - dc / 75.;
                sum += r * (high[j] - high[i]).clamp(-0.003, 0.003);
                weight += r;
                peers[i] += 1;
            }
        }
        signals[i] = sum / weight;
    }
    (signals, peers)
}
fn evaluate(v: &View, q: &View, base: &[f32], after: &[f32], ids: &[u8]) -> Value {
    let mut samples = 0;
    let mut initial = 0f64;
    let mut final_err = 0f64;
    let mut depth0 = 0f64;
    let mut depth1 = 0f64;
    let mut improved = 0;
    for (i, &z) in base.iter().enumerate() {
        if ids[i] == 0 {
            continue;
        }
        let a = unproject(v.cam, xy(i, v.w), z);
        if !visible(q, a) {
            continue;
        }
        let b = unproject(v.cam, xy(i, v.w), after[i]);
        let (x, y) = (q.cam.project(a), q.cam.project(b));
        let (Some(c), Some(d)) = (sample(q, x), sample(q, y)) else {
            continue;
        };
        let (Some(u), Some(t)) = (q.index(x), q.index(y)) else {
            continue;
        };
        if !q.z[t].is_finite() {
            continue;
        }
        let color = rgb(v, i);
        let (e0, e1) = (error(color, c), error(color, d));
        initial += e0 as f64;
        final_err += e1 as f64;
        depth0 += (q.cam.depth(a) - q.z[u]).abs() as f64;
        depth1 += (q.cam.depth(b) - q.z[t]).abs() as f64;
        samples += 1;
        improved += usize::from(e1 < e0);
    }
    let mean = |s: f64| (samples > 0).then(|| s / samples as f64);
    json!({"frame":q.frame,"yaw_deg":q.yaw,"samples":samples,"rgb_before":mean(initial),"rgb_after":mean(final_err),"depth_before":mean(depth0),"depth_after":mean(depth1),"pixels_improved":improved})
}
// A positive displacement moves the front toward the back surface.
// Never allow a negative shift to make a through-piece exceed its design cap.
fn bounded(t: f32, h: usize, front: f32, seat: f32, rear: f32, cap: Option<f32>) -> f32 {
    let limit = 0.003f32.min(2.0 / h as f32);
    let room = (rear - seat - 0.002).max(0.);
    let lower = cap.map_or(-limit, |c| (rear - c - front).clamp(-limit, 0.));
    t.clamp(lower, room.min(limit))
}

pub(super) fn apply(
    views: &[View],
    ids: &[u8],
    field: &mut Field,
    found: &Found,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<Value> {
    let v = &views[0];
    let (w, h) = (v.w, v.h);
    let z = &field.front;
    let step = 1.5 / h as f32;
    let costs: Vec<Cost> = z
        .par_iter()
        .enumerate()
        .map(|(i, &d)| {
            checkpoint(cancel)?;
            Ok(if d > 0. {
                cost(views, i, d, step)
            } else {
                Cost::default()
            })
        })
        .collect::<Result<_>>()?;
    let (motifs, peers) = motif(v, ids, z, found);
    let mut offsets: Vec<f32> = ids
        .par_iter()
        .enumerate()
        .map(|(i, &id)| {
            if id == 0 {
                return 0.;
            }
            let mut reg = 0.;
            let mut weights = 0.;
            for j in [i.wrapping_sub(w), i + w, i.wrapping_sub(1), i + 1] {
                if j < ids.len() && ids[j] == id && (j % w).abs_diff(i % w) <= 1 {
                    let weight = 1. / (1. + (error(rgb(v, i), rgb(v, j)) / 22.).powi(2));
                    reg += (z[j] - z[i]).clamp(-0.0025, 0.0025) * weight;
                    weights += weight;
                }
            }
            0.45 * step * offset(&costs, ids, w, i) + 0.6 * motifs[i] + 0.45 * reg / (1. + weights)
        })
        .collect();
    // Regularize the low-frequency correction separately from existing relief.
    for _ in 0..19 {
        checkpoint(cancel)?;
        let old = offsets.clone();
        for (i, d) in offsets.iter_mut().enumerate() {
            if ids[i] == 0 {
                continue;
            }
            let mut s = 0.;
            let mut n = 0.;
            for j in [i.wrapping_sub(w), i + w, i.wrapping_sub(1), i + 1] {
                if j < ids.len() && ids[j] == ids[i] && (i % w).abs_diff(j % w) <= 1 {
                    s += old[j];
                    n += 1.;
                }
            }
            *d = (*d + 0.56 * s) / (1. + 0.56 * n);
        }
    }
    let mut evidence = vec![0; w * h * 3];
    let mut delta = vec![0; w * h * 2];
    let mut hits = vec![[0usize; 3]; found.job.pieces.len() + 1];
    let mut after = z.clone();
    for (i, &id) in ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let cap = found
            .job
            .pieces
            .get(id as usize - 1)
            .and_then(|p| p.max_thickness);
        let t = bounded(offsets[i], h, z[i], field.seat[i], field.rear[i], cap);
        after[i] += t;
        field.seat[i] += t;
        let k = id as usize - 1;
        hits[k][0] += usize::from(costs[i].votes >= 2);
        hits[k][1] += usize::from(peers[i] > 0);
        hits[k][2] += usize::from(t.abs() > 0.00005);
        evidence[3 * i..3 * i + 3].copy_from_slice(&[costs[i].votes, peers[i], 255]);
        let code = (32768. + t * 4_000_000.).round() as u16;
        delta[2 * i..2 * i + 2].copy_from_slice(&code.to_be_bytes());
    }
    let training: Vec<_> = views
        .iter()
        .skip(1)
        .filter(|q| (0.42..0.995).contains(&q.cam.eye.dot(v.cam.eye)))
        .map(|q| evaluate(v, q, z, &after, ids))
        .collect();
    fs::write(dir.join("before.png"), relief::encode(z, w, h)?)?;
    fs::write(dir.join("depth.png"), relief::encode(&after, w, h)?)?;
    fs::write(dir.join("changes.png"), render::png_bytes(w, h, 2, &delta)?)?;
    fs::write(
        dir.join("evidence.png"),
        render::png_bytes(w, h, 3, &evidence)?,
    )?;
    let stats:Vec<_>=hits.into_iter().enumerate().map(|(i,[two,sym,changed])|json!({"part":found.job.pieces.get(i).map_or("body",|p|&p.id),"multi_view":two,"motif_pixels":sym,"changed":changed})).collect();
    field.front = after;
    Ok(
        json!({"training":training,"regions":stats,"before":"same segmentation and predictions before local refinement","support_maps":"prior to local refinement"}),
    )
}
pub(super) fn holdouts(
    parent: &Path,
    reports: &[Report],
    views: &[View],
    ids: &[u8],
    before: &[f32],
    after: &[f32],
    cancel: &AtomicBool,
) -> Result<Vec<Value>> {
    let mut results = vec![];
    let v = &views[0];
    for r in reports {
        checkpoint(cancel)?;
        if views.iter().any(|q| q.frame == r.frame)
            || !(0.43..0.98).contains(&r.camera()?.eye.dot(v.cam.eye))
        {
            continue;
        }
        require(r.size == [v.w, v.h], "mismatched validation view")?;
        let q = load(parent, r)?;
        results.push(evaluate(v, &q, before, after, ids));
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn through_piece_keeps_its_cap_and_socket_keeps_clearance() {
        let change = bounded(-0.02, 720, 1.4, 1.4, 1.493, Some(0.093));
        assert!(1.493 - (1.4 + change) <= 0.093001);
        assert!(bounded(0.04, 720, 1.34, 1.39, 1.393, None) <= 0.001001);
    }
    #[test]
    fn regularized_minimum_does_not_bleed_into_neighbor() {
        let mut costs = vec![
            Cost {
                scores: [0.; 9],
                votes: 3
            };
            25
        ];
        let mut ids = vec![1; 25];
        for s in &mut costs {
            s.scores[1] = -35.;
        }
        ids[12] = 2;
        costs[12].scores[1] = 0.;
        costs[12].scores[6] = -18.;
        let shift = offset(&costs, &ids, 5, 12);
        assert!(shift > 1.5 && shift < 2.1);
        costs[12].votes = 1;
        assert_eq!(offset(&costs, &ids, 5, 12), 0.);
    }
    #[test]
    fn calibrated_planes_recover_offset() {
        let h = 128;
        let cfg = Settings::default();
        let true_z = 1.38;
        let mut views = vec![];
        for yaw in [0., -33., 36.] {
            let cam = Camera::new(h, h, yaw, &cfg);
            let mut rgb = vec![];
            let mut z = vec![];
            for k in 0..h * h {
                let p = unproject(cam, xy(k, h), 1.5);
                let world = p + cam.eye * ((1.5 - true_z - p.z) / cam.eye.z);
                let l = (126. + 96. * (world.x * 91. + world.y * 42.).sin()) as u8;
                rgb.extend([l; 3]);
                z.push(cam.depth(world));
            }
            views.push(View {
                frame: 0,
                time: 0.,
                yaw,
                w: h,
                h,
                cam,
                rgb,
                z,
                grey: vec![],
                sdf: vec![],
            });
        }
        let step = 0.005;
        let c = cost(&views, 64 * h + 63, true_z - 2. * step, step);
        assert_eq!(c.votes, 2);
        let best = (0..PLANES)
            .min_by(|&a, &b| c.scores[a].total_cmp(&c.scores[b]))
            .unwrap();
        assert_eq!(best, MID + 2);
    }
}
