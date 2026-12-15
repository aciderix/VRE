//! Estimate a monotone turn from horizontal feature displacements.
//! The angular span is a prior. A closed loop can also be a repeated side.
use super::*;
use video::View;

#[derive(Default, Serialize, Clone, Copy)]
struct Step {
    dx: f32,
    speed: f32,
    matches: usize,
    width: f32,
}
fn percentile(xs: &mut [f32], q: f32) -> f32 {
    if xs.is_empty() {
        return 0.;
    }
    xs.sort_unstable_by(f32::total_cmp);
    xs[((xs.len() - 1) as f32 * q).round() as usize]
}
// Horizontal block matching with a small allowance for camera tilt.
// Subpixel interpolation reduces bias near the start and end of motion.
fn flow(a: &View, b: &View) -> Step {
    let w = a.w;
    let mut offsets = Vec::new();
    let mut widths = Vec::new();
    const R: usize = 16;
    for y in (6..a.h - 6).step_by(5) {
        let row = &a.sdf[y * w..(y + 1) * w];
        if let (Some(l), Some(r)) = (
            row.iter().position(|&x| x > 0.),
            row.iter().rposition(|&x| x > 0.),
        ) {
            widths.push((r - l) as f32);
        }
        for x in (R + 3..w - R - 3).step_by(5) {
            let i = y * w + x;
            if a.sdf[i] < 2. {
                continue;
            }
            let mut energy = 0;
            for j in [i - w, i, i + w] {
                energy += a.grey[j - 2].abs_diff(a.grey[j + 2]) as u32
                    + a.grey[j - 1].abs_diff(a.grey[j + 1]) as u32;
            }
            if energy < 60 {
                continue;
            }
            let cost = |j: usize| -> i32 {
                let mut value = 0;
                for k in 0..5 {
                    let idx = k * w;
                    for t in 0..5 {
                        value += a.grey[i + idx + t - 2 * w - 2]
                            .abs_diff(b.grey[j + idx + t - 2 * w - 2])
                            as i32;
                    }
                }
                value
            };
            let mut best = (i32::MAX, 0, 0);
            let mut scores = [i32::MAX; 2 * R + 1];
            for (k, score) in scores.iter_mut().enumerate() {
                let j = i + k - R;
                if b.sdf[j] < -1. {
                    continue;
                }
                for t in 0..=4 {
                    let p = j + t * w - 2 * w;
                    let c = cost(p) + 3 * (t as i32 - 2).abs();
                    *score = (*score).min(c);
                    if c < best.0 {
                        best = (c, k, p)
                    }
                }
            }
            let (e, k, j) = best;
            if k == 0
                || k == 2 * R
                || e > 625
                || scores
                    .iter()
                    .enumerate()
                    .any(|(t, &s)| k.abs_diff(t) > 2 && s < e + 30)
            {
                continue;
            }
            let l = cost(j - 1) as f32;
            let r = cost(j + 1) as f32;
            let sub = (0.5 * (l - r) / (l + r - 2. * cost(j) as f32).max(1.)).clamp(-0.5, 0.5);
            offsets.push(k as f32 - R as f32 + sub);
        }
    }
    let dx = percentile(&mut offsets, 0.5);
    for x in &mut offsets {
        *x = x.abs();
    }
    let speed = percentile(&mut offsets, 0.65);
    Step {
        dx,
        speed,
        matches: offsets.len(),
        width: percentile(&mut widths, 0.8),
    }
}
fn estimate(steps: &[Step], frames: &[usize], degrees: f32) -> Result<(Vec<[f32; 2]>, Value)> {
    let widths: Vec<_> = steps.iter().map(|s| s.width).collect();
    let wide = percentile(&mut widths.clone(), 0.93);
    let thin = percentile(&mut widths.clone(), 0.05);
    let flat = thin < 0.42 * wide;
    let valid = steps.iter().filter(|s| s.matches >= 5).count();
    let dx = steps.iter().map(|s| s.dx).sum::<f32>();
    let travel = steps.iter().map(|s| s.speed).sum::<f32>();
    require(
        wide > 1. && valid * 2 >= steps.len() && travel > wide * 0.4 && dx.abs() > 0.05 * travel,
        "insufficient consistent rotation or texture, supply manual anchors",
    )?;
    let direction = dx.signum();
    let reverse = steps.iter().filter(|s| direction * s.dx < -0.5).count();
    let mut speeds = vec![];
    for s in steps {
        // A thin object has little horizontal flow when facing the camera.
        let amount = if s.matches < 5 {
            0.
        } else if flat {
            s.speed / (1.0 - (s.width / wide).powi(2)).max(0.13).sqrt()
        } else {
            s.speed
        };
        speeds.push(amount);
    }
    let mut curve = vec![0.];
    for i in 0..steps.len() {
        let neighborhood = &speeds[i.saturating_sub(1)..(i + 2).min(steps.len())];
        let speed = neighborhood.iter().sum::<f32>() / neighborhood.len() as f32;
        curve.push(curve[i] + speed.max(0.01));
    }
    let total = *curve.last().unwrap();
    let mut knots = vec![(0, 0.)];
    if flat && degrees == 360. {
        // Two profile minima fix the quarter turns on a front-facing thin object.
        for fraction in [0.25, 0.75] {
            if let Some((i, _)) = widths
                .iter()
                .enumerate()
                .filter(|(i, _)| (curve[*i] / total - fraction).abs() < 0.16)
                .min_by(|(_, a), (_, b)| a.total_cmp(b))
                && widths[i] < 0.45 * wide
            {
                knots.push((i, fraction));
            }
        }
    }
    knots.push((steps.len(), 1.));
    let mut anchors = vec![[frames[0] as f32, 0.]];
    for pair in knots.windows(2) {
        let [(a, l), (b, r)] = [pair[0], pair[1]];
        for i in a + 1..=b {
            let t = (curve[i] - curve[a]) / (curve[b] - curve[a]);
            anchors.push([frames[i] as f32, direction * degrees * (l + (r - l) * t)]);
        }
    }
    let mut warnings = vec!["span_assumed", "orthographic_turntable_only"];
    if reverse * 10 > steps.len() {
        warnings.push("inconsistent_direction")
    }
    if valid * 10 < steps.len() * 9 {
        warnings.push("weak_tracks")
    }
    if flat {
        warnings.push("thin_front_view_assumed")
    }
    Ok((
        anchors,
        json!({"direction":direction,"span_deg":degrees,"opposing_intervals":reverse,"valid_intervals":valid,"width_ratio":thin/wide,"warnings":warnings}),
    ))
}

/// Read-only. Produce a settings candidate with measured timing and direction.
pub fn calibrate(input: &Path, c: &Settings, degrees: f32, cancel: &AtomicBool) -> Result<Value> {
    c.validate()?;
    require(c.anchors.is_empty(), "calibration requires empty anchors")?;
    require(
        (150.0..=360.0).contains(&degrees),
        "expected total degrees in 150..360",
    )?;
    let m = video::probe(input)?;
    let count = m.frames.min(121);
    let reduced = Settings {
        height: 196,
        closing: 1,
        ..c.clone()
    };
    let frames: Vec<_> = (0..count)
        .map(|i| (i * (m.frames - 1) + (count - 1) / 2) / (count - 1))
        .collect();
    let poses: Vec<_> = frames.iter().map(|&i| (i, 0.)).collect();
    let views = video::decode(input, &m, &reduced, &poses, cancel)?;
    let steps = views
        .par_windows(2)
        .map(|v| {
            checkpoint(cancel)?;
            Ok(flow(&v[0], &v[1]))
        })
        .collect::<Result<Vec<_>>>()?;
    let (anchors, diagnostics) = estimate(&steps, &frames, degrees)?;
    let settings = Settings {
        anchors,
        ..c.clone()
    };
    settings.validate()?;
    let initial = video::sample(&m, &settings)?;
    Ok(
        json!({"operation":"calibrate.v1","source_sha256":digest(input)?,"settings":settings,"diagnostics":diagnostics,"frame_yaw":initial,"intervals":steps}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translation_and_direction() {
        fn frame(offset: usize) -> View {
            let (w, h) = (144, 144);
            // Deterministic high-contrast feature field.
            let grey = (0..w * h)
                .map(|k| {
                    let mut n = (k + offset) as u32;
                    n = (n ^ (n >> 8)).wrapping_mul(0x9e3779b9);
                    (n >> 24) as u8
                })
                .collect();
            View {
                w,
                h,
                frame: 0,
                time: 0.,
                yaw: 0.,
                cam: video::Camera::new(w, h, 0., &Settings::default()),
                rgb: vec![],
                grey,
                sdf: vec![10.; w * h],
                z: vec![],
            }
        }
        let a = frame(0);
        let b = frame(4);
        let s = flow(&a, &b);
        assert!((s.dx + 4.).abs() < 0.1);
        assert!(flow(&b, &a).dx > 3.9);
        let frames: Vec<_> = (0..41).collect();
        let mut steps = vec![s; 40];
        steps[..10].fill(flow(&a, &a));
        let (curve, _) = estimate(&steps, &frames, 180.).unwrap();
        assert_eq!(curve[40][1], -180.);
        assert!(curve[10][1].abs() < 5.);
        assert!(estimate(&[Step::default(); 40], &frames, 360.).is_err());
    }
}
