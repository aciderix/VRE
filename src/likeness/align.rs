//! Align one part's rendered edges with a view's reference edges, then
//! combine the views into a move and a scale in metres.
use super::field::Oriented;
use crate::cameras::Fitted;
use crate::features::edges::Edge;
use glam::DVec2 as V;
use vre_core::{Control, Result};

/// One part aligned in one view, in render pixels.
#[derive(Clone, Debug)]
pub(crate) struct Fit2 {
    /// Shift that brings the part's edges onto the reference.
    pub offset: V,
    /// Size change about `centroid`, 1 where unmeasured.
    pub scale: V,
    /// Whether the edges constrain the shift along x and y.
    pub determined: [bool; 2],
    /// Whether the edges spread enough to measure size along x and y.
    pub scaled: [bool; 2],
    pub points: usize,
    pub inliers_before: f64,
    pub inliers_after: f64,
    /// Mean squared distance in place and after the shift and size.
    pub cost_before: f64,
    pub cost_after: f64,
    /// Another shift at least 3 pixels away fits almost as well.
    pub ambiguous: bool,
    /// The best shift or size lies on the edge of the search.
    pub at_limit: bool,
    pub centroid: V,
}

impl Fit2 {
    /// Usable for a correction: enough edges and agreement and a unique
    /// optimum. A thin sliver seen edge-on has two parallel edges a pixel
    /// or two apart, and too few points to tell them apart.
    pub fn reliable(&self) -> bool {
        self.points >= 24 && !self.ambiguous && !self.at_limit && self.inliers_after >= 0.5
    }

    /// The part fits clearly better shifted than in place, by the same
    /// margin that makes a second optimum ambiguous.
    pub fn significant(&self) -> bool {
        self.cost_before > self.cost_after + 0.5
    }
}

/// The reference edges of one view.
pub(crate) struct Target<'a> {
    pub map: &'a Oriented,
    pub points: &'a [Edge],
    /// Agreement tolerance in render pixels.
    pub tolerance: f64,
    /// Distances saturate here, so unrelated edges stop pulling.
    pub truncate: f64,
}

impl Target<'_> {
    /// Distance from `q` to the tangent line of the nearest compatible edge.
    fn distance(&self, q: V, normal: V) -> f64 {
        let Some(i) = self.map.nearest(q, normal) else {
            return self.truncate;
        };
        let r = self.points[i];
        let off = q - r.p;
        if off.length() > 2. * self.truncate + 1. {
            return self.truncate;
        }
        off.dot(r.normal).abs().min(self.truncate)
    }

    /// Mean squared truncated distance and the share within tolerance.
    fn cost(&self, points: &[Edge], c: V, t: V, s: V) -> (f64, f64) {
        let (mut sum, mut inside) = (0., 0usize);
        for e in points {
            let d = self.distance(c + (e.p - c) * s + t, e.normal);
            sum += d * d;
            inside += usize::from(d <= self.tolerance);
        }
        let n = points.len().max(1) as f64;
        (sum / n, inside as f64 / n)
    }
}

/// Search shifts within `radius` render pixels, then refine shift and size.
pub(crate) fn align(
    points: &[Edge],
    target: &Target,
    radius: f64,
    control: &Control,
) -> Result<Option<Fit2>> {
    if points.len() < 12 {
        return Ok(None);
    }
    let n = points.len() as f64;
    let c = points.iter().fold(V::ZERO, |a, e| a + e.p) / n;
    let spread = |axis: usize| {
        let var = points
            .iter()
            .map(|e| (e.p[axis] - c[axis]).powi(2))
            .sum::<f64>()
            / n;
        let below = points.iter().filter(|e| e.p[axis] < c[axis] - 1.).count() as f64 / n;
        let above = points.iter().filter(|e| e.p[axis] > c[axis] + 1.).count() as f64 / n;
        var.sqrt() >= 3. && below >= 0.15 && above >= 0.15
    };
    let scaled = [spread(0), spread(1)];
    let step = points.len().div_ceil(160);
    let coarse: Vec<Edge> = points.iter().step_by(step).copied().collect();
    let r = radius.ceil() as i32;
    let mut grid = Vec::new();
    for dy in -r..=r {
        control.check()?;
        for dx in -r..=r {
            let t = V::new(f64::from(dx), f64::from(dy));
            if t.length() <= radius + 0.5 {
                grid.push((t, target.cost(&coarse, c, t, V::ONE).0));
            }
        }
    }
    let (t1, _) = grid
        .iter()
        .copied()
        .min_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then(a.0.length().total_cmp(&b.0.length()))
        })
        .expect("the search grid holds the origin");
    let (cost_before, inliers_before) = target.cost(points, c, V::ZERO, V::ONE);
    let (mut t, mut s) = (t1, V::ONE);
    let mut best = target.cost(points, c, t, s).0;
    let limit = radius + 1.;
    for size in [0.5, 0.25, 0.125, 0.0625] {
        control.check()?;
        for _ in 0..40 {
            let mut improved = false;
            let mut moves = vec![
                (V::new(size, 0.), V::ZERO),
                (V::new(-size, 0.), V::ZERO),
                (V::new(0., size), V::ZERO),
                (V::new(0., -size), V::ZERO),
            ];
            for (axis, unit) in [(0, V::X), (1, V::Y)] {
                if scaled[axis] {
                    moves.push((V::ZERO, unit * size * 0.04));
                    moves.push((V::ZERO, -unit * size * 0.04));
                }
            }
            for (dt, ds) in moves {
                let (nt, ns) = (t + dt, s + ds);
                if nt.length() > limit || ns.min_element() < 0.8 || ns.max_element() > 1.25 {
                    continue;
                }
                let cost = target.cost(points, c, nt, ns).0;
                if cost < best - 1e-9 {
                    (t, s, best) = (nt, ns, cost);
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
    }
    // How much a 2-pixel shift along each axis costs: flat means the edges
    // run along that axis and cannot place the part there.
    let rise = |unit: V| {
        let a = target.cost(points, c, t + unit * 2., s).0;
        let b = target.cost(points, c, t - unit * 2., s).0;
        a.min(b) - best
    };
    let determined = [rise(V::X) >= 0.5, rise(V::Y) >= 0.5];
    let ambiguous = grid.iter().any(|&(g, cost)| {
        let d = g - t;
        cost <= best + 0.5
            && ((determined[0] && d.x.abs() >= 3.) || (determined[1] && d.y.abs() >= 3.))
    });
    for axis in 0..2 {
        if !determined[axis] {
            t[axis] = 0.;
        }
    }
    let (cost_after, inliers_after) = target.cost(points, c, t, s);
    // A size at the end of its range means the search ran out, not a fit.
    let clamped = (0..2).any(|axis| s[axis] <= 0.81 || s[axis] >= 1.24);
    Ok(Some(Fit2 {
        offset: t,
        scale: s,
        determined,
        scaled,
        points: points.len(),
        inliers_before,
        inliers_after,
        cost_before,
        cost_after,
        ambiguous,
        at_limit: clamped || t.length() > radius - 0.5,
        centroid: c,
    }))
}

/// A part measured in one view.
pub(crate) struct Seen<'a> {
    pub camera: &'a Fitted,
    /// Render pixels per source pixel.
    pub render_scale: f64,
    pub fit: &'a Fit2,
}

/// The correction that best explains every view, in world metres.
#[derive(Debug, Default)]
pub(crate) struct Correction {
    /// Move along X, Y and Z; `None` where no view constrains the axis.
    pub move_m: [Option<f64>; 3],
    /// Size factor along X, Y and Z; `None` where unmeasured.
    pub scale_by: [Option<f64>; 3],
    /// Remaining disagreement per view in source pixels after the move.
    pub residual_px: Vec<f64>,
    /// Measured image axes beyond the unknowns they determine. Only a
    /// positive surplus lets views check each other.
    pub surplus: usize,
}

/// Least squares over all determined image axes. Axes no view constrains
/// stay unknown instead of reading as zero.
pub(crate) fn combine(seen: &[Seen], unit_m: f64) -> Correction {
    let mut a = [[0.; 3]; 3];
    let mut b = [0.; 3];
    let mut rows = Vec::new();
    for (k, s) in seen.iter().enumerate() {
        let px_per_m = s.camera.scale / unit_m;
        let (right, up) = s.camera.axes();
        let w = s.fit.inliers_after * (s.fit.points as f64).sqrt();
        let offset = s.fit.offset / s.render_scale;
        let mut add = |row: [f64; 3], value: f64| {
            for i in 0..3 {
                b[i] += w * row[i] * value;
                for j in 0..3 {
                    a[i][j] += w * row[i] * row[j];
                }
            }
            rows.push((k, row, value));
        };
        if s.fit.determined[0] {
            add(right.map(|v| v * px_per_m), offset.x);
        }
        if s.fit.determined[1] {
            add(up.map(|v| -v * px_per_m), offset.y);
        }
    }
    let (values, vectors) = eigen(a);
    let top = values.iter().copied().fold(0., f64::max);
    let mut x = [0.; 3];
    let mut observed = [0.; 3];
    let mut rank = 0;
    for i in 0..3 {
        if top <= 0. || values[i] < 1e-3 * top {
            continue;
        }
        rank += 1;
        let q = vectors[i];
        let coefficient = (q[0] * b[0] + q[1] * b[1] + q[2] * b[2]) / values[i];
        for j in 0..3 {
            x[j] += coefficient * q[j];
            observed[j] += q[j] * q[j];
        }
    }
    let surplus = rows.len().saturating_sub(rank);
    let mut residual = vec![0f64; seen.len()];
    for (k, row, value) in rows {
        let predicted = row[0] * x[0] + row[1] * x[1] + row[2] * x[2];
        residual[k] = residual[k].hypot(predicted - value);
    }
    // Size: each view measures the part along its right and up axes.
    let mut scale_by = [None; 3];
    let total: f64 = seen
        .iter()
        .map(|s| s.fit.inliers_after * (s.fit.points as f64).sqrt())
        .sum();
    for (axis, out) in scale_by.iter_mut().enumerate() {
        let (mut num, mut den) = (0., 0.);
        for s in seen {
            let w = s.fit.inliers_after * (s.fit.points as f64).sqrt();
            let (right, up) = s.camera.axes();
            for (k, dir) in [(0, right), (1, up)] {
                if s.fit.scaled[k] {
                    let weight = w * dir[axis] * dir[axis];
                    num += weight * s.fit.scale[k].ln();
                    den += weight;
                }
            }
        }
        if total > 0. && den >= 0.25 * total {
            *out = Some((num / den).exp());
        }
    }
    Correction {
        move_m: std::array::from_fn(|i| (observed[i] >= 0.9).then_some(x[i])),
        scale_by,
        residual_px: residual,
        surplus,
    }
}

/// Eigenvalues and unit eigenvectors of a symmetric 3 × 3 matrix by Jacobi
/// rotations.
fn eigen(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..32 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs() + 1e-300) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2. * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
            let c = 1. / (t * t + 1.).sqrt();
            let s = t * c;
            for row in &mut a {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let values = [a[0][0], a[1][1], a[2][2]];
    let vectors = std::array::from_fn(|i| [v[0][i], v[1][i], v[2][i]]);
    (values, vectors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eigen_decomposes_a_rank_two_matrix() {
        let a = [[2., 1., 0.], [1., 2., 0.], [0., 0., 0.]];
        let (values, vectors) = eigen(a);
        let mut sorted = values;
        sorted.sort_by(f64::total_cmp);
        assert!((sorted[0]).abs() < 1e-12 && (sorted[1] - 1.).abs() < 1e-12);
        assert!((sorted[2] - 3.).abs() < 1e-12);
        for i in 0..3 {
            // A v = λ v
            let v = vectors[i];
            for r in 0..3 {
                let av = a[r][0] * v[0] + a[r][1] * v[1] + a[r][2] * v[2];
                assert!((av - values[i] * v[r]).abs() < 1e-9);
            }
        }
    }
}
