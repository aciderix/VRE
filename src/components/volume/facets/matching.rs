//! Two independent epipolar searches with a veto camera and a reserved evaluation angle.
use super::*;
use art::lines::sample;
const RANGE: i32 = 14;
const LEN: usize = 2 * RANGE as usize + 1;
const SPACING: f32 = 1.5;

pub(super) struct Baseline {
    pub index: usize,
    pub angle: f32,
}

pub(super) fn select(cam: Camera, views: &[Camera]) -> Result<[Baseline; 4]> {
    let mut candidates = vec![];
    for (index, v) in views.iter().enumerate() {
        let angle = v.eye.dot(cam.right).atan2(v.eye.dot(cam.eye)).to_degrees();
        if (8.0..=45.).contains(&angle.abs()) {
            candidates.push(Baseline { index, angle });
        }
    }
    candidates.sort_by(|a, b| a.angle.abs().total_cmp(&b.angle.abs()));
    let mut different = vec![];
    for v in candidates {
        if different
            .iter()
            .all(|q: &Baseline| (v.angle - q.angle).abs() >= 6.)
        {
            different.push(v);
        }
    }
    require(
        different.len() >= 4,
        "need two matching angles, a veto angle and a separate check view",
    )?;
    let first = different.remove(0);
    let next = different
        .iter()
        .position(|v| first.angle * v.angle < 0.)
        .unwrap_or(0);
    let second = different.remove(next);
    require(
        first.angle.abs() <= 32. && second.angle.abs() <= 32.,
        "matching angle too wide",
    )?;
    Ok([first, second, different.remove(0), different.remove(0)])
}

struct Patch([f32; 25]);
impl Patch {
    fn new(v: &View, q: Vec2, dx: Vec2, dy: Vec2) -> Option<Self> {
        let mut data = [0.; 25];
        let mut sum = 0.;
        for (i, p) in data.iter_mut().enumerate() {
            let uv = q + dx * ((i % 5) as f32 - 2.) + dy * ((i / 5) as f32 - 2.);
            *p = sample(v, uv, |k| {
                if v.z[k].is_finite() {
                    v.grey[k] as f32
                } else {
                    f32::NAN
                }
            })?;
            sum += *p;
        }
        let mut norm = 0.;
        for p in &mut data {
            *p -= sum / 25.;
            norm += *p * *p;
        }
        if norm < 25. * 6. * 6. {
            return None;
        }
        let scale = norm.sqrt().recip();
        Some(Self(data.map(|x| x * scale)))
    }
    fn correlation(&self, other: &Self) -> f32 {
        self.0
            .iter()
            .zip(other.0)
            .map(|(x, y)| x * y)
            .sum::<f32>()
            .clamp(-1., 1.)
    }
}

// Coarse, smooth image registration around the original surface. Independent
// of the displacement search. Large regions of AI imagery can slide coherently.
const SPARSE: usize = 8;
const TILE: usize = 24;

#[derive(Default)]
pub(super) struct Field {
    offsets: Vec<Vec2>,
    width: usize,
}
impl Field {
    fn at(&self, p: Vec2) -> Vec2 {
        if self.offsets.is_empty() {
            return Vec2::ZERO;
        }
        let grid = p / (TILE as f32);
        let i = grid.y as usize * self.width + grid.x as usize;
        let f = grid.fract();
        let row = |i: usize| self.offsets[i].lerp(self.offsets[i + 1], f.x);
        row(i).lerp(row(i + self.width), f.y)
    }
    pub fn estimate(v: &View, target: &View, cancel: &AtomicBool) -> Result<Self> {
        let cols = v.w.div_ceil(SPARSE);
        let rows = v.h.div_ceil(SPARSE);
        let matches: Vec<_> = (0..cols * rows)
            .into_par_iter()
            .map(|i| -> Result<Option<Vec2>> {
                if i % 128 == 0 {
                    checkpoint(cancel)?
                }
                let x = (i % cols) * SPARSE;
                let y = (i / cols) * SPARSE;
                let z = v.z[y * v.w + x];
                if !z.is_finite() {
                    return Ok(None);
                }
                let uv = Vec2::new(x as f32, y as f32);
                let Some(probe) = Probe::new(v, uv, z) else {
                    return Ok(None);
                };
                let Some(pattern) = Patch::new(v, uv, Vec2::X * 2.5, Vec2::Y * 2.5) else {
                    return Ok(None);
                };
                let c = target.cam;
                let q = c.project(probe.origin);
                let axis = |p| (c.project(p) - c.center) * (2.5 / SPACING);
                let (dx, dy) = (axis(probe.dx), axis(probe.dy));
                let score = |d: Vec2| {
                    let p = q + d;
                    let visible = target.z[target.index(p)?];
                    if (visible - c.depth(probe.origin)).abs() * c.scale > 18. {
                        return None;
                    }
                    let value = pattern.correlation(&Patch::new(target, p, dx, dy)?);
                    Some(value - 0.0004 * d.length_squared())
                };
                let mut best = (0.61, Vec2::ZERO);
                for (stride, rx, ry) in [(2., 8, 4), (1., 1, 1), (0.5, 1, 1)] {
                    let center = best.1;
                    for y in -ry..=ry {
                        for x in -rx..=rx {
                            let d = center + Vec2::new(x as f32, y as f32) * stride;
                            if let Some(value) = score(d)
                                && value > best.0
                            {
                                best = (value, d);
                            }
                        }
                    }
                }
                Ok((best.0 > 0.71).then_some(best.1))
            })
            .collect::<Result<_>>()?;
        let width = v.w.div_ceil(TILE) + 1;
        let height = v.h.div_ceil(TILE) + 1;
        let mut offsets = vec![Vec2::ZERO; width * height];
        for (i, d) in offsets.iter_mut().enumerate() {
            let (x, y) = (i % width * (TILE / SPARSE), i / width * (TILE / SPARSE));
            let mut votes = vec![];
            for r in y.saturating_sub(4)..=(y + 4).min(rows - 1) {
                for k in x.saturating_sub(4)..=(x + 4).min(cols - 1) {
                    if let Some(p) = matches[r * cols + k] {
                        let dist = k.abs_diff(x).pow(2) + r.abs_diff(y).pow(2);
                        votes.push((p, 1. / (1. + dist as f32 * 0.1)));
                    }
                }
            }
            let mut best = 2.5;
            for &(p, _) in &votes {
                let (mut sum, mut score) = (Vec2::ZERO, 0.);
                for &(q, w) in &votes {
                    let weight = w * (1. - q.distance_squared(p) / 10.).max(0.);
                    sum += weight * q;
                    score += weight;
                }
                if score > best {
                    best = score;
                    *d = sum / score;
                }
            }
        }
        Ok(Self { offsets, width })
    }
}

struct Probe {
    reference: Patch,
    origin: Vec3,
    ray: Vec3,
    dx: Vec3,
    dy: Vec3,
}

impl Probe {
    fn new(v: &View, uv: Vec2, z: f32) -> Option<Self> {
        let x = Vec2::X * SPACING;
        let y = Vec2::Y * SPACING;
        let origin = unproject(v.cam, uv, z);
        let tangent = |d: Vec2| {
            let depth = |q| sample(v, q, |i| v.z[i]);
            let delta = (depth(uv + d)? - depth(uv - d)?) * 0.5;
            if delta.abs() * v.cam.scale > 3. {
                return None;
            }
            Some(unproject(v.cam, uv + d, z + delta) - origin)
        };
        Some(Self {
            reference: Patch::new(v, uv, x, y)?,
            origin,
            ray: v.cam.eye / v.cam.scale,
            dx: tangent(x)?,
            dy: tangent(y)?,
        })
    }

    fn scores<'a>(&'a self, v: &'a View, registration: Vec2) -> impl Fn(f32) -> Option<f32> + 'a {
        let project = |p| v.cam.project(p) - v.cam.center;
        let (dx, dy) = (project(self.dx), project(self.dy));
        let base = v.cam.project(self.origin) + registration;
        let step = project(self.ray);
        move |d| {
            let q = base + step * d;
            let dist = v.cam.depth(self.origin + self.ray * d);
            let visible = v.z[v.index(q)?];
            if (dist - visible).abs() * v.cam.scale > 12. {
                return None;
            }
            Some(self.reference.correlation(&Patch::new(v, q, dx, dy)?))
        }
    }
    fn find(&self, v: &View, registration: Vec2) -> Option<[f32; 2]> {
        let scores = self.scores(v, registration);
        let values: [f32; LEN] =
            std::array::from_fn(|i| scores(i as f32 - RANGE as f32).unwrap_or(-2.));
        let i = (0..LEN).max_by(|&a, &b| values[a].total_cmp(&values[b]))?;
        let peak = values[i];
        if i == 0 || i + 1 == LEN || peak < 0.76 || values[i - 1] < -1. || values[i + 1] < -1. {
            return None;
        }
        // A repeated pattern or a line parallel to the sweep is ambiguous.
        if (0..LEN).any(|j| j.abs_diff(i) >= 5 && values[j] > peak - 0.045) {
            return None;
        }
        let curvature = 2. * peak - values[i - 1] - values[i + 1];
        if curvature < 0.001 {
            return None;
        }
        let offset = 0.5 * (values[i + 1] - values[i - 1]) / curvature;
        Some([i as f32 - RANGE as f32 + offset, peak])
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Cell {
    pub state: u8,
    pub registration: [Vec2; 4],
    pub veto: Option<[f32; 2]>,
    pub raw: f32,
    pub delta: f32,
    pub pairs: [[f32; 2]; 2],
    pub check: Option<[f32; 2]>,
    pub part: u8,
    pub tri: u32,
}

impl Cell {
    pub fn applied(self) -> f32 {
        if self.state == 4 { self.delta } else { 0. }
    }
    pub fn z(self, h: f32) -> f32 {
        self.raw - self.applied() / h
    }
}
pub(super) fn grid(
    v: &View,
    neighbors: &[View],
    fields: &[Field],
    step: usize,
    cancel: &AtomicBool,
) -> Result<Vec<Cell>> {
    let (w, h) = (v.w.div_ceil(step), v.h.div_ceil(step));
    let uv = |i: usize| Vec2::new(((i % w) * step) as f32, ((i / w) * step) as f32);
    let raw: Vec<Cell> = (0..w * h)
        .into_par_iter()
        .map(|i| -> Result<Cell> {
            if i % 1024 == 0 {
                checkpoint(cancel)?;
            }
            let z = v.z[i / w * step * v.w + i % w * step];
            let mut cell = Cell::default();
            if !z.is_finite() {
                return Ok(cell);
            }
            cell.raw = z;
            cell.state = 1;
            let Some(probe) = Probe::new(v, uv(i), z) else {
                return Ok(cell);
            };
            let shifts = std::array::from_fn(|j| fields[j].at(uv(i)));
            let Some(a) = probe.find(&neighbors[0], shifts[0]) else {
                return Ok(cell);
            };
            let Some(b) = probe.find(&neighbors[1], shifts[1]) else {
                return Ok(cell);
            };
            cell.registration = shifts;
            cell.pairs = [a, b];
            cell.state = if (a[0] - b[0]).abs() <= 2.5 { 3 } else { 2 };
            Ok(cell)
        })
        .collect::<Result<_>>()?;
    let mut refined = raw.clone();
    for (i, c) in refined.iter_mut().enumerate() {
        if i % 16384 == 0 {
            checkpoint(cancel)?
        }
        if c.state != 3 {
            continue;
        }
        let x = i % w;
        let y = i / w;
        let offset = |q: &Cell| (q.pairs[0][0] + q.pairs[1][0]) * 0.5;
        let mut local = [0.; 9];
        let mut n = 0;
        for j in y.saturating_sub(1)..=(y + 1).min(h - 1) {
            for k in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                let q = &raw[j * w + k];
                if q.state == 3
                    && (q.raw - c.raw).abs() * v.cam.scale <= 6.
                    && (offset(q) - offset(c)).abs() <= 2.5
                {
                    local[n] = offset(q);
                    n += 1;
                }
            }
        }
        if n < 4 {
            continue;
        }
        local[..n].sort_unstable_by(f32::total_cmp);
        let median = (local[n / 2] + local[(n - 1) / 2]) * 0.5;
        c.delta = (0.5 * median + 0.5 * offset(c)).clamp(-4., 4.);
        c.state = 4;
    }
    // Fade at evidence boundaries. Never move a point with no match of its own.
    let prior = refined.clone();
    for (i, c) in refined.iter_mut().enumerate() {
        if i % 16384 == 0 {
            checkpoint(cancel)?
        }
        if c.state != 4 {
            continue;
        }
        let mut sum = 0.;
        let mut weight = 0.;
        for y in (i / w).saturating_sub(1)..=(i / w + 1).min(h - 1) {
            for x in (i % w).saturating_sub(1)..=(i % w + 1).min(w - 1) {
                let q = prior[y * w + x];
                if q.state != 0 && (q.raw - c.raw).abs() * v.cam.scale <= 6. {
                    let a = if i == y * w + x { 4. } else { 1. };
                    sum += q.delta * a;
                    weight += a;
                }
            }
        }
        c.delta = sum / weight;
        if let Some(probe) = Probe::new(v, uv(i), c.raw) {
            let scores = probe.scores(&neighbors[2], c.registration[2]);
            c.veto = scores(0.).zip(scores(c.delta)).map(|(a, b)| [a, b]);
            if !c.veto.is_some_and(|[a, b]| b >= 0.58 && b >= a - 0.01) {
                c.state = 5;
                continue;
            }
            // Only score the proposed depth here. The final view never sets a displacement.
            let evaluate = probe.scores(&neighbors[3], c.registration[3]);
            c.check = evaluate(0.).zip(evaluate(c.delta)).map(|(a, b)| [a, b]);
        }
    }
    Ok(refined)
}

/// A low or declining score sends the entire facet back to its TSDF
/// prior. Retain all hypotheses for inspection, including the failures.
pub(super) fn review(cells: &mut [Cell]) -> &'static str {
    let mut n = 0;
    let (mut before, mut after) = (0f64, 0f64);
    for [a, b] in cells.iter().filter_map(|c| c.check) {
        n += 1;
        before += a as f64;
        after += b as f64;
    }
    let reason = if n < 64 {
        "insufficient_check"
    } else if after <= before + 0.01 * n as f64 {
        "no_gain"
    } else if after < 0.35 * n as f64 {
        "weak_check"
    } else {
        return "accepted";
    };
    for c in cells {
        if c.state == 4 {
            c.state = 6;
        }
    }
    reason
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plane(yaw: f32, height: f32) -> View {
        let n = 129;
        let cam = Camera::new(n, n, yaw, &Settings::default());
        let grey = (0..n * n)
            .map(|i| {
                let x = (i % n) as f32 - cam.center.x;
                let y = (i / n) as f32 - cam.center.y;
                let u = (x - height * cam.right.z) / cam.right.x;
                (127.
                    + 50. * (0.62 * u + 0.27 * y).sin()
                    + 38. * (0.83 * u - 0.65 * y).cos()
                    + 22. * (0.25 * u + 0.51 * y).cos()) as u8
            })
            .collect();
        View {
            frame: 0,
            time: 0.,
            yaw,
            w: n,
            h: n,
            cam,
            grey,
            rgb: vec![],
            z: (0..n * n)
                .map(|i| {
                    let x = (i % n) as f32 - cam.center.x;
                    1.5 - (x * cam.eye.x / cam.right.x) / cam.scale
                })
                .collect(),
            sdf: vec![],
        }
    }
    #[test]
    fn recovers_subpixel_surface_and_never_uses_check_for_the_fit() {
        let v = plane(0., 2.3);
        let mut sides = [
            plane(-16., 2.3),
            plane(17., 2.3),
            plane(-24., 2.3),
            plane(28., 2.3),
        ];
        let cancel = AtomicBool::new(false);
        let a = grid(
            &v,
            &sides,
            &std::array::from_fn::<_, 4, _>(|_| Field::default()),
            2,
            &cancel,
        )
        .unwrap();
        let matched: Vec<_> = a.iter().filter(|c| c.state == 4).collect();
        assert!(matched.len() > 2000, "count {}", matched.len());
        let error =
            matched.iter().map(|c| (c.delta - 2.3).abs()).sum::<f32>() / matched.len() as f32;
        assert!(error < 0.25, "mean absolute error {error}");
        let check: Vec<_> = matched.iter().filter_map(|c| c.check).collect();
        assert!(check.len() > 1500);
        assert!(check.iter().map(|[a, b]| b - a).sum::<f32>() > 100.);
        sides[3].grey.fill(100);
        let b = grid(
            &v,
            &sides,
            &std::array::from_fn::<_, 4, _>(|_| Field::default()),
            2,
            &cancel,
        )
        .unwrap();
        assert!(
            a.iter()
                .zip(b)
                .all(|(p, q)| p.delta == q.delta && q.check.is_none())
        );
    }
    #[test]
    fn missing_contradictory_and_flat_observations_do_not_displace() {
        let v = plane(0., 0.);
        let cancel = AtomicBool::new(false);
        let mut sides = [
            plane(-16., -4.),
            plane(17., 4.),
            plane(-24., 0.),
            plane(30., 0.),
        ];
        let conflict = grid(
            &v,
            &sides,
            &std::array::from_fn::<_, 4, _>(|_| Field::default()),
            2,
            &cancel,
        )
        .unwrap();
        assert!(conflict.iter().filter(|c| c.state == 2).count() > 1500);
        assert!(
            conflict
                .iter()
                .filter(|c| c.state == 2)
                .all(|c| c.delta == 0.)
        );
        sides[0].z.fill(f32::INFINITY);
        assert!(
            grid(
                &v,
                &sides,
                &std::array::from_fn::<_, 4, _>(|_| Field::default()),
                2,
                &cancel
            )
            .unwrap()
            .iter()
            .all(|c| c.delta == 0.)
        );
        sides[0].z.fill(1.5);
        sides[0].grey.fill(110);
        assert!(
            grid(
                &v,
                &sides,
                &std::array::from_fn::<_, 4, _>(|_| Field::default()),
                2,
                &cancel
            )
            .unwrap()
            .iter()
            .all(|c| c.delta == 0.)
        );
        assert!(
            grid(
                &v,
                &sides,
                &std::array::from_fn::<_, 4, _>(|_| Field::default()),
                2,
                &AtomicBool::new(true)
            )
            .is_err()
        );
    }
    #[test]
    fn requires_distinct_views_and_prefers_bracketing() {
        let camera = |yaw| Camera::new(129, 129, yaw, &Settings::default());
        let c = camera(0.);
        assert!(select(c, &[10., 11., -12.].map(camera)).is_err());
        let chosen = select(c, &[10., 17., -21., 29.].map(camera)).unwrap();
        assert_eq!(chosen.map(|v| v.index), [0, 2, 1, 3]);
        let chosen = select(c, &[10., 17., 29., 40.].map(camera)).unwrap();
        assert_eq!(chosen.map(|v| v.index), [0, 1, 2, 3]);
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;
    #[test]
    fn declining_view_restores_prior_without_losing_hypothesis() {
        let mut cells = vec![
            Cell {
                state: 4,
                raw: 1.52,
                delta: 2.,
                check: Some([0.8, 0.7]),
                ..Cell::default()
            };
            100
        ];
        assert_eq!(review(&mut cells), "no_gain");
        assert!(
            cells
                .iter()
                .all(|c| c.state == 6 && c.z(720.) == c.raw && c.delta == 2.)
        );
        for c in &mut cells {
            c.state = 4;
            c.check = Some([0.1, 0.2]);
        }
        assert_eq!(review(&mut cells), "weak_check");
        assert_eq!(review(&mut cells[..10]), "insufficient_check");
    }
}
