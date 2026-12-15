use super::*;

struct Constraint {
    ids: [usize; 3],
    weight: Vec3,
    target: f32,
}
impl Constraint {
    fn residual(&self, x: &[f32]) -> f32 {
        self.target - self.weight.dot(Vec3::from(self.ids.map(|i| x[i])))
    }
}
fn equations(
    v: &View,
    shell: &Mesh,
    tags: &[[u8; 2]],
    offset: Vec2,
    body: &[f32],
) -> (Vec<Constraint>, usize) {
    let mut out = vec![];
    let mut missing = 0;
    render::raster_offset(v, shell, offset, |i, z, f, weight| {
        if tags[f][0] != 1 {
            return;
        }
        if !body[i].is_finite() {
            missing += 1;
            return;
        }
        out.push(Constraint {
            ids: shell.t[f],
            weight,
            target: (body[i] - z) * v.cam.scale,
        });
    });
    (out, missing)
}

fn solve(c: &[Constraint], bounds: &[Vec2]) -> Vec<f32> {
    let mut x = vec![0.; bounds.len()];
    let mut updates = vec![Vec2::ZERO; x.len()];
    for _ in 0..7 {
        updates.fill(Vec2::ZERO);
        for eq in c {
            let d = eq.residual(&x).clamp(-4., 4.);
            for (&i, w) in eq.ids.iter().zip(eq.weight.to_array()) {
                updates[i] += Vec2::new(w * d, w);
            }
        }
        for (i, u) in updates.iter().enumerate() {
            if u.y > 0. {
                x[i] = (x[i] + 0.85 * (u.x - 0.045 * x[i]) / (u.y + 0.045))
                    .clamp(bounds[i].x, bounds[i].y);
            }
        }
    }
    x
}

pub(super) const CHECK: Vec2 = Vec2::new(0.27, 0.31);

pub(super) fn fit(
    v: &View,
    m: &mut Mesh,
    tags: &[[u8; 2]],
    body: &[f32],
    test: &[f32],
    limit: f32,
) -> Result<Value> {
    let (train, _) = equations(v, m, tags, Vec2::ZERO, body);
    let (hold, missing) = equations(v, m, tags, CHECK, test);
    let mut bounds = vec![Vec2::ZERO; m.p.len()];
    require(
        m.p.len().is_multiple_of(2),
        "missing paired insert vertices",
    )?;
    for (j, pair) in m.p.as_chunks::<2>().0.iter().enumerate() {
        let thick = (pair[0] - pair[1]).dot(v.cam.eye) * v.cam.scale;
        require(
            thick > 0. && v.cam.project(pair[0]).distance(v.cam.project(pair[1])) < 0.005,
            "invalid insert pair",
        )?;
        let cap = limit.min(thick * 0.52);
        bounds[2 * j + 1] = Vec2::new(-cap, cap);
    }
    let x = solve(&train, &bounds);
    let before = hold.iter().map(|e| e.target.abs() as f64).sum::<f64>();
    let proposed = hold
        .iter()
        .map(|e| e.residual(&x).abs() as f64)
        .sum::<f64>();
    let accepted = proposed < before && !hold.is_empty();
    if accepted {
        for (p, d) in m.p.iter_mut().zip(x) {
            *p -= v.cam.eye * (d / v.cam.scale);
        }
    }
    let scale = hold.len().max(1) as f64;
    let after = if accepted { proposed } else { before };
    Ok(
        json!({"applied":accepted,"paired":hold.len(),"missing":missing,"before_px":before/scale,"after_px":after/scale}),
    )
}
// Relax the front rim independently of the fitted back. Move only along
// the image plane, never past the local displacement budget. Validate every
// changed triangle before adopting the new loop positions.
pub(super) fn rim(v: &View, m: &mut Mesh, tags: &[[u8; 2]], budget: f32) -> Result<usize> {
    if budget == 0. {
        return Ok(0);
    }
    let mut links = vec![vec![]; m.p.len()];
    for (f, t) in m.t.iter().zip(tags) {
        if t[0] != 3 {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            if a % 2 == 0 && b % 2 == 0 {
                links[a].push(b);
                links[b].push(a);
            }
        }
    }
    let ring = links
        .iter()
        .enumerate()
        .filter(|(_, l)| l.len() == 2)
        .map(|(i, l)| (i, l[0], l[1]))
        .collect::<Vec<_>>();
    let mut pos = m.p.clone();
    for _ in 0..5 {
        let last = pos.clone();
        for &(i, a, b) in &ring {
            let center = last[i] * 0.5 + (last[a] + last[b]) * 0.25;
            let d = center - m.p[i];
            pos[i] =
                m.p[i] + (d - v.cam.eye * v.cam.eye.dot(d)).clamp_length_max(budget / v.cam.scale);
        }
    }
    for _ in 0..16 {
        let mut ok = true;
        for (f, t) in m.t.iter().zip(tags) {
            if t[0] == 1 {
                continue;
            }
            let n = |p: &[Vec3]| {
                let [a, b, c] = f.map(|j| p[j]);
                (b - a).cross(c - a)
            };
            let (a, b) = (n(&m.p), n(&pos));
            if b.dot(a) < 0.30 * a.length_squared()
                || (t[0] == 0 && b.dot(v.cam.eye) < 0.28 * a.dot(v.cam.eye))
            {
                for &k in f {
                    pos[k] = m.p[k];
                }
                ok = false;
            }
        }
        if ok {
            let count = ring
                .iter()
                .filter(|&&(i, _, _)| m.p[i].distance(pos[i]) * v.cam.scale > 0.01)
                .count();
            m.p = pos;
            return Ok(count);
        }
    }
    Err(Error::Invalid("invalid rim projection".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_is_bounded_and_keeps_fixed_vertices() {
        let eq = Constraint {
            ids: [0, 1, 2],
            weight: Vec3::splat(1. / 3.),
            target: -4.,
        };
        let x = solve(&[eq], &[Vec2::ZERO, Vec2::new(-1., 1.), Vec2::new(-2., 2.)]);
        assert_eq!(x, [0., -1., -2.]);
    }
}
