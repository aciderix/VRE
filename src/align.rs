//! Refine small framing and yaw errors against a provisional visual hull.
//! Fit outer row spans robustly. Ignore interior gaps during camera fitting.
use super::*;
use video::{Camera, View};
const ROWS: usize = 96;
pub fn fit(views: &mut [View], c: &Settings, cancel: &AtomicBool) -> Result<()> {
    let coarse = Settings {
        grid: c.grid.min(104),
        ..c.clone()
    };
    let prior: Vec<_> = views.iter().map(|v| v.yaw).collect();
    for _ in 0..2 {
        let hull = surface::carve(views, &coarse, cancel)?;
        views
            .par_iter_mut()
            .zip(&prior)
            .try_for_each(|(v, &yaw)| -> Result<()> {
                checkpoint(cancel)?;
                let mut spans = [[f32::INFINITY, f32::NEG_INFINITY]; ROWS];
                for (row, span) in spans.iter_mut().enumerate() {
                    let y = (2 * row + 1) * v.h / (2 * ROWS);
                    let d = &v.sdf[y * v.w..(y + 1) * v.w];
                    if let (Some(a), Some(b)) = (
                        d.iter().position(|&x| x > 0.),
                        d.iter().rposition(|&x| x > 0.),
                    ) {
                        *span = [a as f32, b as f32];
                    }
                }
                let mut best = f32::INFINITY;
                let limit = (c
                    .anchors
                    .last()
                    .zip(c.anchors.first())
                    .map_or(360., |(a, b)| (a[1] - b[1]).abs())
                    / c.views as f32
                    * 0.36)
                    .min(5.);
                for k in -4..=4 {
                    let delta = k as f32 * limit / 4.;
                    let mut cam = Camera::new(v.w, v.h, yaw + delta, c);
                    let mut predicted = [[f32::INFINITY, f32::NEG_INFINITY]; ROWS];
                    for &p in &hull.p {
                        let uv = cam.project(p);
                        let y = uv.y * ROWS as f32 / cam.scale;
                        if y >= 0. && y < ROWS as f32 {
                            let s = &mut predicted[y as usize];
                            s[0] = s[0].min(uv.x);
                            s[1] = s[1].max(uv.x);
                        }
                    }
                    let mut differences = Vec::with_capacity(2 * ROWS);
                    for (a, b) in spans.iter().zip(predicted) {
                        if a[0].is_finite() && b[0].is_finite() {
                            differences
                                .extend([(a[0] - b[0]) / cam.scale, (a[1] - b[1]) / cam.scale]);
                        }
                    }
                    if differences.len() < 24 {
                        continue;
                    }
                    differences.sort_unstable_by(f32::total_cmp);
                    let mid = differences.len() / 2;
                    let shift =
                        (0.45 * (differences[mid - 1] + differences[mid])).clamp(-0.04, 0.04);
                    let cost = differences
                        .iter()
                        .map(|d| (d - shift).abs().min(0.06))
                        .sum::<f32>()
                        / differences.len() as f32
                        + 0.00006 * delta * delta
                        + 0.08 * shift.abs();
                    if cost < best {
                        best = cost;
                        cam.center.x += shift * cam.scale;
                        v.cam = cam;
                        v.yaw = yaw + delta;
                    }
                }
                Ok(())
            })?;
    }
    Ok(())
}
