//! Approximate open contours and find regular parallel edge sequences.
use super::{Control, Result, V};

pub(super) struct Stroke {
    pub a: V,
    pub b: V,
    pub control: V,
    pub rms: f64,
}

impl Stroke {
    pub fn length(&self) -> f64 {
        self.a.distance(self.b)
    }
    pub fn mid(&self) -> V {
        (self.a + self.b) * 0.5
    }
    pub fn at(&self, t: f64) -> V {
        self.a
            .lerp(self.control, t)
            .lerp(self.control.lerp(self.b, t), t)
    }
    fn direction(&self) -> V {
        (self.b - self.a).normalize()
    }
}

fn split(points: &[V], min: f64, lines: &mut Vec<Stroke>, curves: &mut Vec<Stroke>, depth: u8) {
    if points.len() < 5 || depth > 24 {
        return;
    }
    let (a, b) = (points[0], points[points.len() - 1]);
    let chord = b - a;
    let length = chord.length();
    let dir = chord.normalize_or_zero();
    let mut max = 0.;
    let mut rms = 0.;
    let mut pivot = points.len() / 2;
    let mut arc = 0.;
    for i in 1..points.len() {
        arc += points[i].distance(points[i - 1]);
        let d = (points[i] - a).perp_dot(dir).abs();
        rms += d * d;
        if d > max {
            max = d;
            pivot = i;
        }
    }
    if arc < min {
        return;
    }
    let n = points.len() as f64;
    if length >= min && arc < length * 1.1 && max <= 1.1 {
        lines.push(Stroke {
            a,
            b,
            control: (a + b) * 0.5,
            rms: (rms / n).sqrt(),
        });
        return;
    }
    if length >= min && arc < length * 1.65 && max > 1.1 {
        // Fix both endpoints. Solve the single free Bézier control by
        // least squares with arc length as parameter.
        let mut num = V::ZERO;
        let mut den = 0.;
        let mut t = 0.;
        for pair in points.windows(2) {
            t += pair[1].distance(pair[0]) / arc;
            let u = 1. - t;
            num += (pair[1] - a * u * u - b * t * t) * (2. * t * u);
            den += (2. * t * u).powi(2);
        }
        let mut curve = Stroke {
            a,
            b,
            control: num / den,
            rms: 0.,
        };
        t = 0.;
        let mut worst = 0f64;
        for pair in points.windows(2) {
            t += pair[1].distance(pair[0]) / arc;
            let d = curve.at(t).distance(pair[1]);
            curve.rms += d * d;
            worst = worst.max(d);
        }
        curve.rms = (curve.rms / n).sqrt();
        if worst < 1.3 && curve.rms < 0.65 && (curve.control - a).perp_dot(dir).abs() > 3. {
            curves.push(curve);
            return;
        }
    }
    if pivot < 3 || pivot + 3 >= points.len() {
        pivot = points.len() / 2;
    }
    split(&points[..=pivot], min, lines, curves, depth + 1);
    split(&points[pivot..], min, lines, curves, depth + 1);
}

pub(super) fn fit(
    chains: &[Vec<V>],
    min: f64,
    control: &Control,
) -> Result<(Vec<Stroke>, Vec<Stroke>)> {
    let (mut lines, mut curves) = (vec![], vec![]);
    for chain in chains {
        control.check()?;
        split(chain, min, &mut lines, &mut curves, 0);
    }
    for group in [&mut lines, &mut curves] {
        group.sort_by(|a, b| b.length().total_cmp(&a.length()));
    }
    Ok((lines, curves))
}

pub(super) struct Repeat {
    pub members: Vec<usize>,
    pub pitch: f64,
}

pub(super) fn repeats(lines: &[Stroke], control: &Control) -> Result<Vec<Repeat>> {
    let mut runs = Vec::new();
    for (i, s) in lines.iter().take(256).enumerate() {
        control.check()?;
        let dir = s.direction();
        let normal = if dir.x.abs() > dir.y.abs() {
            dir.perp() * dir.x.signum()
        } else {
            -dir.perp() * dir.y.signum()
        };
        let mut offsets: Vec<_> = lines
            .iter()
            .take(256)
            .enumerate()
            .filter_map(|(j, o)| {
                let d = o.mid() - s.mid();
                let gap = d.dot(normal);
                (gap >= 3.
                    && gap <= s.length() * 2.
                    && d.dot(dir).abs() < s.length() * 0.13
                    && (o.length() / s.length() - 1.).abs() < 0.22
                    // Traces follow the oriented intensity gradient. Match
                    // like transitions to avoid half pitch on bar patterns.
                    && dir.dot(o.direction()) > 0.9985)
                    .then_some((gap, j))
            })
            .collect();
        offsets.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(pitch, j) in offsets.iter().take(16) {
            let mut ids = vec![i, j];
            let mut step = pitch;
            for k in 2..16 {
                let goal = k as f64 * step;
                let tolerance = (step * 0.08).clamp(0.9, 2.);
                let Some(&(gap, id)) = offsets
                    .iter()
                    .filter(|(d, _)| (d - goal).abs() < tolerance)
                    .min_by(|a, b| (a.0 - goal).abs().total_cmp(&(b.0 - goal).abs()))
                else {
                    break;
                };
                step = gap / k as f64;
                ids.push(id);
            }
            if ids.len() >= 3 {
                runs.push(Repeat {
                    members: ids,
                    pitch: step,
                });
            }
        }
    }
    let score = |r: &Repeat| lines[r.members[0]].length() * r.members.len() as f64;
    runs.sort_by(|a, b| score(b).total_cmp(&score(a)));
    let mut used = vec![false; lines.len()];
    runs.retain(|r| {
        if r.members.iter().any(|&i| used[i]) {
            return false;
        }
        for &i in &r.members {
            used[i] = true;
        }
        true
    });
    Ok(runs)
}
