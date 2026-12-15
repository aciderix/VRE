//! Relieve local penetration after sculpting. Only the back vertices of
//! paired inserts may move. Positive displacement points towards the eye.
use super::*;

struct Sample {
    ids: [usize; 3],
    w: Vec3,
    penetration: f32,
}
impl Sample {
    fn residual(&self, x: &[f32], gain: f32) -> f32 {
        self.penetration - gain * self.w.dot(Vec3::from(self.ids.map(|i| x[i])))
    }
}

#[derive(Default, Clone, Copy, Serialize)]
struct Score {
    paired: usize,
    penetration_px: f64,
    gap_px: f64,
    absolute_px: f64,
}
fn score(data: &[Sample], x: &[f32], gain: f32) -> Score {
    let n = data.len().max(1) as f64;
    let mut result = Score {
        paired: data.len(),
        ..Score::default()
    };
    for s in data {
        let d = s.residual(x, gain) as f64;
        result.penetration_px += d.max(0.) / n;
        result.gap_px += (-d).max(0.) / n;
    }
    result.absolute_px = result.penetration_px + result.gap_px;
    result
}

fn scale(data: &[Sample], x: &[f32]) -> (f32, Score, Score) {
    let before = score(data, x, 0.);
    if before.paired >= 16 && before.penetration_px > 1e-5 {
        for gain in [1., 0.75, 0.5, 0.25, 0.125] {
            let next = score(data, x, gain);
            if next.penetration_px < before.penetration_px - 1e-6
                && next.absolute_px <= before.absolute_px + (before.absolute_px * 0.15).min(0.02)
            {
                return (gain, before, next);
            }
        }
    }
    (0., before, before)
}

fn solve(data: &[Sample], cap: &[f32], cancel: &AtomicBool) -> Result<Vec<f32>> {
    let mut x = vec![0.; cap.len()];
    let mut sums = vec![Vec2::ZERO; cap.len()];
    for _ in 0..10 {
        checkpoint(cancel)?;
        sums.fill(Vec2::ZERO);
        for s in data {
            let d = s.residual(&x, 1.).clamp(-2., 2.);
            // Lower weight on existing gaps. The acceptance test bounds the
            // combined error on a separate sampling lattice for each part.
            let k = if d > 0. { 1. } else { 0.14 };
            for (&i, w) in s.ids.iter().zip(s.w.to_array()) {
                sums[i] += Vec2::new(d * k * w, w);
            }
        }
        for (i, s) in sums.iter().enumerate() {
            if s.y > 0. {
                x[i] = (x[i] + 0.9 * (s.x - 0.02 * x[i]) / (s.y + 0.02)).clamp(0., cap[i]);
            }
        }
    }
    Ok(x)
}

pub(super) struct Seats<'a> {
    pub v: &'a View,
    pub original: &'a Mesh,
    pub owners: &'a [Option<usize>],
    pub fit: f32,
    pub limit: f32,
    pub cancel: &'a AtomicBool,
}

impl Seats<'_> {
    pub fn adjust(&self, body: &Mesh, rest: &mut Mesh, contacts: &mut [Value]) -> Result<()> {
        if contacts.is_empty() {
            return Ok(());
        }
        let cam = self.v.cam;
        let mut cap = vec![0.; rest.p.len()];
        let mut owners = vec![None; rest.p.len()];
        for (face, &owner) in self.original.t.iter().zip(self.owners) {
            if owner.is_none() {
                continue;
            }
            for &i in face {
                // In the original assembly each rear vertex follows its front.
                let front = self.original.p[i - 1];
                let back = self.original.p[i];
                let thick = (front - back).dot(cam.eye) * cam.scale;
                let used = (rest.p[i] - back).dot(cam.eye) * cam.scale;
                let available = (rest.p[i - 1] - rest.p[i]).dot(cam.eye) * cam.scale - 0.48 * thick;
                cap[i] = (self.fit.min(0.52 * thick) - used)
                    .min(available)
                    .clamp(0., self.limit);
                owners[i] = owner;
            }
        }

        let mut training = vec![];
        let mut hold: Vec<Vec<Sample>> = (0..contacts.len()).map(|_| vec![]).collect();
        let mut missing = vec![0usize; contacts.len()];
        let offsets = [
            (-0.30, -0.22),
            (0.22, -0.30),
            (-0.22, 0.30),
            (0.30, 0.22),
            (0.13, -0.07),
        ];
        let mut count = 0usize;
        for (pass, (x, y)) in offsets.into_iter().enumerate() {
            checkpoint(self.cancel)?;
            let offset = Vec2::new(x, y);
            let z = depth(self.v, body, offset);
            let validating = pass + 1 == offsets.len();
            render::raster_offset(self.v, self.original, offset, |i, _, f, w| {
                let Some(part) = self.owners[f] else {
                    return;
                };
                if !z[i].is_finite() {
                    if validating {
                        missing[part] += 1;
                    }
                    return;
                }
                count += 1;
                if count > 6_000_000 {
                    return;
                }
                let ids = self.original.t[f];
                let d = w.dot(Vec3::from(ids.map(|k| cam.depth(rest.p[k]))));
                let sample = Sample {
                    ids,
                    w,
                    penetration: (d - z[i]) * cam.scale,
                };
                if validating {
                    hold[part].push(sample);
                } else {
                    training.push(sample);
                }
            });
            require(count <= 6_000_000, "seat sample budget exceeded")?;
        }

        let mut delta = solve(&training, &cap, self.cancel)?;
        drop(training);
        let mut gains = vec![];
        for data in &hold {
            gains.push(scale(data, &delta).0);
        }
        for (&owner, d) in owners.iter().zip(&mut delta) {
            if let Some(j) = owner {
                *d *= gains[j];
            }
        }
        let base = rest.p.clone();
        shape::commit(rest, &mut delta, self.v)?;
        // Re-evaluate the displacements actually retained after the face
        // orientation guard. An insert is a separate connected component.
        for (i, d) in delta.iter_mut().enumerate() {
            *d = (rest.p[i] - base[i]).dot(cam.eye) * cam.scale;
        }
        let mut undo = vec![false; contacts.len()];
        for (j, data) in hold.iter().enumerate() {
            let (gain, before, after) = scale(data, &delta);
            undo[j] = gain != 1.;
            contacts[j]["seat"] = json!({"applied":!undo[j],"gain":if undo[j]{0.}else{gains[j]},
                "missing":missing[j],"before":before,"after":if undo[j]{before}else{after}});
        }
        let mut moved = vec![0usize; contacts.len()];
        let mut max = vec![0f32; contacts.len()];
        for (i, owner) in owners.iter().enumerate() {
            if let Some(&j) = owner.as_ref() {
                if undo[j] {
                    rest.p[i] = base[i];
                } else if delta[i] > 0. {
                    moved[j] += 1;
                    max[j] = max[j].max(delta[i]);
                }
            }
        }
        for (j, p) in contacts.iter_mut().enumerate() {
            p["seat"]["vertices"] = json!(moved[j]);
            p["seat"]["max_px"] = json!(max[j]);
        }
        rest.normals();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(d: f32) -> Sample {
        Sample {
            ids: [0, 1, 2],
            w: Vec3::splat(1. / 3.),
            penetration: d,
        }
    }
    #[test]
    fn relief_keeps_existing_gaps_and_thickness_limits() {
        let cancel = AtomicBool::new(false);
        let cap = [0., 0.1, 0.5];
        assert_eq!(solve(&[sample(-1.)], &cap, &cancel).unwrap(), [0.; 3]);
        assert_eq!(solve(&[sample(2.)], &cap, &cancel).unwrap(), cap);
        assert!(solve(&[], &cap, &AtomicBool::new(true)).is_err());
    }
    #[test]
    fn reject_unsupported_or_excessive_opening() {
        let x = [1.; 3];
        assert_eq!(scale(&[sample(1.)], &x).0, 0.);
        let set = |d| (0..24).map(|_| sample(d)).collect::<Vec<_>>();
        assert_eq!(scale(&set(0.01), &x).0, 0.);
        assert_eq!(scale(&set(0.25), &x).0, 0.5);
        let (g, a, b) = scale(&set(1.), &x);
        assert_eq!(g, 1.);
        assert!(b.penetration_px < a.penetration_px && b.absolute_px < 1e-6);
    }
}
