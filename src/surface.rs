use super::*;
use video::View;

#[derive(Default)]
pub struct Mesh {
    pub p: Vec<Vec3>,
    pub n: Vec<Vec3>,
    pub t: Vec<[usize; 3]>,
    pub matched: Vec<bool>,
}
impl Mesh {
    pub fn normals(&mut self) {
        self.n = vec![Vec3::ZERO; self.p.len()];
        for &[a, b, c] in &self.t {
            let n = (self.p[b] - self.p[a]).cross(self.p[c] - self.p[a]);
            for i in [a, b, c] {
                self.n[i] += n;
            }
        }
        for n in &mut self.n {
            *n = n.try_normalize().unwrap_or(Vec3::Y);
        }
    }
    pub fn neighbors(&self) -> Vec<Vec<usize>> {
        let mut adj = vec![Vec::new(); self.p.len()];
        for tri in &self.t {
            for &i in tri {
                for &j in tri {
                    if i != j && !adj[i].contains(&j) {
                        adj[i].push(j)
                    }
                }
            }
        }
        adj
    }
    fn clean(&mut self) -> Result<()> {
        let adj = self.neighbors();
        let mut seen = vec![false; self.p.len()];
        let mut remap = vec![usize::MAX; self.p.len()];
        let mut points = vec![];
        for i in 0..self.p.len() {
            if seen[i] {
                continue;
            }
            let mut group = vec![i];
            seen[i] = true;
            let mut k = 0;
            while k < group.len() {
                for &j in &adj[group[k]] {
                    if !seen[j] {
                        seen[j] = true;
                        group.push(j)
                    }
                }
                k += 1;
            }
            if group.len() >= 32 {
                for j in group {
                    remap[j] = points.len();
                    points.push(self.p[j]);
                }
            }
        }
        self.t.retain_mut(|f| {
            *f = f.map(|i| remap[i]);
            f[0] != usize::MAX
        });
        require(
            !self.t.is_empty(),
            "no consistent volume, check poses or masks",
        )?;
        self.p = points;
        self.matched = vec![false; self.p.len()];
        Ok(())
    }
    pub(crate) fn relax(&mut self) {
        let adj = self.neighbors();
        for weight in [0.48, -0.23, 0.42, -0.21] {
            let mut updated = self.p.clone();
            for (i, a) in adj.iter().enumerate() {
                let avg = a.iter().map(|&j| self.p[j]).sum::<Vec3>() / a.len() as f32;
                updated[i] = self.p[i].lerp(avg, weight);
            }
            self.p = updated;
        }
        self.normals();
    }
}

pub const SIDE: f32 = 1.16;
pub fn carve(views: &[View], c: &Settings, cancel: &AtomicBool) -> Result<Mesh> {
    let n = c.grid;
    let step = SIDE / (n - 1) as f32;
    let band = 2. * step * views[0].h as f32;
    // Truncated lower order statistic of signed silhouette distances, in pixels.
    let mut field = vec![-band; n * n * n];
    field
        .par_chunks_mut(n * n)
        .enumerate()
        .try_for_each(|(z, slice)| -> Result<()> {
            checkpoint(cancel)?;
            if z == 0 || z == n - 1 {
                return Ok(());
            }
            for y in 1..n - 1 {
                for x in 1..n - 1 {
                    let p = Vec3::new(x as f32, y as f32, z as f32) * step - Vec3::splat(SIDE / 2.);
                    let mut smallest = [band; 9];
                    for v in views {
                        let mut d = v.distance(v.cam.project(p)).max(-band);
                        if d < smallest[c.trim] {
                            for val in &mut smallest[..=c.trim] {
                                if d < *val {
                                    std::mem::swap(&mut d, val)
                                }
                            }
                            if smallest[c.trim] <= -band {
                                break;
                            }
                        }
                    }
                    slice[y * n + x] = smallest[c.trim];
                }
            }
            Ok(())
        })?;
    // A one-cell low pass reduces disconnected slivers due to mask disagreement.
    let mut temp = field.clone();
    for stride in [1, n, n * n] {
        checkpoint(cancel)?;
        for z in 1..n - 1 {
            for y in 1..n - 1 {
                let start = z * n * n + y * n + 1;
                for i in start..start + n - 2 {
                    temp[i] = 0.5 * field[i] + 0.25 * (field[i - stride] + field[i + stride]);
                }
            }
        }
        std::mem::swap(&mut field, &mut temp);
    }
    disambiguate(&mut field, [n; 3], cancel)?;
    let mut m = nets(&field, [n; 3], step, cancel)?;
    m.clean()?;
    m.relax();
    Ok(m)
}

// Surface nets: one averaged edge crossing per active cell. Each sign-changing
// lattice edge connects its four incident cells in cyclic order.
pub(crate) fn nets(
    d: &[f32],
    [n, h, l]: [usize; 3],
    step: f32,
    cancel: &AtomicBool,
) -> Result<Mesh> {
    let mut mesh = Mesh::default();
    let mut ids = vec![usize::MAX; d.len()];
    let stride = [1, n, n * h];
    for z in 0..l - 1 {
        checkpoint(cancel)?;
        for y in 0..h - 1 {
            for x in 0..n - 1 {
                let base = (z * h + y) * n + x;
                let offset = |b: usize| (b & 1) + ((b >> 1) & 1) * n + (b >> 2) * n * h;
                let inside = d[base] > 0.;
                if (1..8).all(|b| (d[base + offset(b)] > 0.) == inside) {
                    continue;
                }
                let mut sum = Vec3::ZERO;
                let mut count = 0.;
                for b in 0..8 {
                    let i = base + offset(b);
                    for (axis, &stride) in stride.iter().enumerate() {
                        if b & (1 << axis) != 0 {
                            continue;
                        }
                        let (a, t) = (d[i], d[i + stride]);
                        if (a > 0.) != (t > 0.) {
                            let mut v =
                                Vec3::new((b & 1) as f32, ((b >> 1) & 1) as f32, (b >> 2) as f32);
                            v[axis] += a / (a - t);
                            sum += v;
                            count += 1.;
                        }
                    }
                }
                let v = Vec3::new(x as f32, y as f32, z as f32) + sum / count;
                let id = mesh.p.len();
                require(
                    id < 1_500_000,
                    "surface too complex, reduce grid or increase closing",
                )?;
                mesh.p.push(v * step - Vec3::splat(SIDE / 2.));
                ids[base] = id;
                for k in 0..3 {
                    if (d[base + stride[k]] > 0.) == inside {
                        continue;
                    }
                    let a = stride[(k + 1) % 3];
                    let b = stride[(k + 2) % 3];
                    let mut q = [id, ids[base - a], ids[base - a - b], ids[base - b]];
                    if !inside {
                        q.swap(1, 3)
                    }
                    if mesh.p[q[0]].distance_squared(mesh.p[q[2]])
                        > mesh.p[q[1]].distance_squared(mesh.p[q[3]])
                    {
                        q.rotate_left(1);
                    }
                    mesh.t.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
                }
            }
        }
    }
    Ok(mesh)
}

impl Mesh {
    // Count before GLB splits at material and part boundaries.
    pub fn topology(&self) -> Value {
        let mut edges = Vec::with_capacity(3 * self.t.len());
        let mut degenerate = 0;
        for &[a, b, c] in &self.t {
            if (self.p[b] - self.p[a])
                .cross(self.p[c] - self.p[a])
                .length_squared()
                < 1e-22
            {
                degenerate += 1;
            }
            for (i, j) in [(a, b), (b, c), (c, a)] {
                edges.push((i.min(j) as u64) << 32 | i.max(j) as u64);
            }
        }
        edges.sort_unstable();
        let irregular = edges
            .chunk_by(|a, b| a == b)
            .filter(|e| e.len() != 2)
            .count();
        json!({"irregular_edges":irregular,"degenerate":degenerate})
    }
}

// On a checkerboard face the four sign changes would create four polygons
// sharing one dual edge. Remove the weaker positive sample. Only positive to
// negative changes are allowed, so local repairs cannot cycle.
pub(crate) fn disambiguate(
    d: &mut [f32],
    [n, h, l]: [usize; 3],
    cancel: &AtomicBool,
) -> Result<()> {
    let offsets = [1, n, n * h];
    let mut dirty = vec![];
    for z in 1..l - 1 {
        checkpoint(cancel)?;
        for y in 1..h - 1 {
            for x in 1..n - 1 {
                let i = (z * h + y) * n + x;
                for k in 0..3 {
                    let a = offsets[k];
                    let b = offsets[(k + 1) % 3];
                    if (d[i] > 0.) != (d[i + a] > 0.)
                        && (d[i] > 0.) != (d[i + b] > 0.)
                        && (d[i] > 0.) == (d[i + a + b] > 0.)
                    {
                        dirty.push((i, k));
                    }
                }
            }
        }
    }
    while let Some((i, k)) = dirty.pop() {
        let a = offsets[k];
        let b = offsets[(k + 1) % 3];
        let (p, q, r, s) = if d[i] > 0. {
            (i, i + a + b, i + a, i + b)
        } else {
            (i + a, i + b, i, i + a + b)
        };
        if d[p] <= 0. || d[q] <= 0. || d[r] > 0. || d[s] > 0. {
            continue;
        }
        let victim = if d[p] <= d[q] { p } else { q };
        d[victim] = -d[victim];
        for k in 0..3 {
            let a = offsets[k];
            let b = offsets[(k + 1) % 3];
            for index in [victim, victim - a, victim - b, victim - a - b] {
                dirty.push((index, k));
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saddle_edges() {
        let mut d = vec![-1.; 125];
        d[31] = 1.;
        d[37] = 0.1;
        let cancel = AtomicBool::new(false);
        assert_eq!(
            nets(&d, [5; 3], 0.2, &cancel).unwrap().topology()["irregular_edges"],
            1
        );
        disambiguate(&mut d, [5; 3], &cancel).unwrap();
        assert_eq!(
            nets(&d, [5; 3], 0.2, &cancel).unwrap().topology()["irregular_edges"],
            0
        );
        assert!(d[31] > 0. && d[37] < 0.);
    }
}
