//! Fit round and projected circular edges, then check support around the
//! perimeter independently of the particular chain that proposed the fit.
use super::{Control, Result, V, edges::Field};
use std::f64::consts::TAU;

pub(crate) struct Oval {
    pub center: V,
    pub axes: V,
    pub angle: f64,
    pub coverage: f64,
    pub rms: f64,
}

// Least squares in local, mean-centred coordinates. Reject singular chains.
fn solve<const N: usize>(samples: impl Iterator<Item = ([f64; N], f64)>) -> Option<[f64; N]> {
    let mut a = [[0.; N]; N];
    let mut b = [0.; N];
    for (x, y) in samples {
        for i in 0..N {
            b[i] += x[i] * y;
            for j in 0..N {
                a[i][j] += x[i] * x[j];
            }
        }
    }
    for i in 0..N {
        let k = (i..N).max_by(|&j, &k| a[j][i].abs().total_cmp(&a[k][i].abs()))?;
        a.swap(k, i);
        b.swap(k, i);
        let pivot = a[i][i];
        if pivot.abs() < 1e-8 {
            return None;
        }
        for value in &mut a[i][i..] {
            *value /= pivot;
        }
        b[i] /= pivot;
        for k in 0..N {
            if k == i {
                continue;
            }
            let m = a[k][i];
            for j in i..N {
                a[k][j] -= m * a[i][j];
            }
            b[k] -= m * b[i];
        }
    }
    Some(b)
}

impl Oval {
    pub(crate) fn fit(chain: &[V], circle: bool) -> Option<Self> {
        let mean = chain.iter().sum::<V>() / chain.len() as f64;
        let size = chain.iter().map(|p| p.distance(mean)).fold(0., f64::max);
        if size < 2. {
            return None;
        }
        let local = chain.iter().map(|p| (*p - mean) / size);
        let (offset, axes, angle) = if circle {
            let [x, y, c] = solve(local.map(|v| ([2. * v.x, 2. * v.y, 1.], v.length_squared())))?;
            let o = V::new(x, y);
            (o, V::splat((o.length_squared() + c).sqrt()), 0.)
        } else {
            // xᵀQx + 2dᵀx = 1. Complete the square, then diagonalise Q.
            let [a, b, c, d, e] = solve(local.map(|v| {
                (
                    [v.x * v.x, 2. * v.x * v.y, v.y * v.y, 2. * v.x, 2. * v.y],
                    1.,
                )
            }))?;
            let det = a * c - b * b;
            if a <= 0. || det <= 1e-6 {
                return None;
            }
            let o = V::new(b * e - c * d, b * d - a * e) / det;
            let r = 1. - o.dot(V::new(d, e));
            let delta = (a - c).hypot(2. * b);
            let axes = V::new(
                (2. * r / (a + c - delta)).sqrt(),
                (2. * r / (a + c + delta)).sqrt(),
            );
            if axes.y / axes.x < 0.24 || axes.y / axes.x > 0.975 {
                return None;
            }
            (o, axes, 0.5 * (-2. * b).atan2(c - a))
        };
        Some(Self {
            center: mean + size * offset,
            axes: size * axes,
            angle,
            coverage: 0.,
            rms: 0.,
        })
    }

    pub fn at(&self, t: f64) -> V {
        self.center + V::from_angle(self.angle).rotate(self.axes * V::from_angle(t * TAU))
    }

    /// Half the axis-aligned bounding span of the rotated ellipse.
    pub(crate) fn extent(&self) -> V {
        let r = V::from_angle(self.angle);
        V::new(
            (r.x * self.axes.x).hypot(r.y * self.axes.y),
            (r.y * self.axes.x).hypot(r.x * self.axes.y),
        )
    }

    fn verify(&mut self, field: &Field, min: f64) -> bool {
        if self.axes.x * 2. < min
            || self.axes.y < 3.
            || self.axes.x > field.w.max(field.h) as f64
            || !self.axes.is_finite()
            || !self.center.is_finite()
        {
            return false;
        }
        let extent = self.extent();
        let rotation = V::from_angle(self.angle);
        if (self.center - extent).min_element() < 0.
            || (self.center + extent)
                .cmpgt(V::new(field.w as f64, field.h as f64))
                .any()
        {
            return false;
        }
        let samples = ((self.axes.x * 4.) as usize).clamp(32, 256);
        let mut hits = [0; 2];
        let mut error = [0.; 2];
        for i in 0..samples {
            let unit = V::from_angle(TAU * i as f64 / samples as f64);
            let p = self.center + rotation.rotate(self.axes * unit);
            let n = rotation.rotate((unit / self.axes).normalize());
            let mut best = [f64::INFINITY; 2];
            field.near(p, |_, e| {
                let dot = n.dot(e.normal);
                let d = e.p - p;
                if dot.abs() > 0.92 && d.length_squared() < 3.24 && d.perp_dot(n).abs() < 0.9 {
                    let k = usize::from(dot > 0.);
                    best[k] = best[k].min(d.dot(n).abs());
                }
            });
            for k in 0..2 {
                if best[k] <= 1.25 {
                    hits[k] += 1;
                    error[k] += best[k] * best[k];
                }
            }
        }
        let k = usize::from(hits[1] > hits[0]);
        self.coverage = hits[k] as f64 / samples as f64;
        self.rms = (error[k] / hits[k].max(1) as f64).sqrt();
        self.coverage >= 0.62 && self.rms < 0.78
    }

    fn similar(&self, other: &Self) -> bool {
        if self.center.distance(other.center) > 2. || self.axes.distance(other.axes) > 3. {
            return false;
        }
        (self.angle - other.angle).sin().abs() * (self.axes.x - self.axes.y) < 2.
    }
}

pub(super) fn detect(
    field: &Field,
    chains: &[Vec<V>],
    min: f64,
    control: &Control,
) -> Result<Vec<Oval>> {
    let mut proposals = Vec::new();
    for chain in chains.iter().take(1024) {
        control.check()?;
        if chain.len() < 12 {
            break;
        }
        for circle in [true, false] {
            if let Some(mut oval) = Oval::fit(chain, circle)
                && chain.len() as f64 >= oval.axes.x * if circle { 0.7 } else { 2. }
                && oval.verify(field, min)
            {
                proposals.push(oval);
            }
        }
    }
    let score = |o: &Oval| (o.coverage - 0.25 * o.rms) * o.axes.y.sqrt();
    proposals.sort_by(|a, b| score(b).total_cmp(&score(a)));
    let mut rings: Vec<Oval> = Vec::new();
    for proposal in proposals {
        if !rings.iter().any(|o| o.similar(&proposal)) {
            rings.push(proposal);
        }
    }
    Ok(rings)
}
