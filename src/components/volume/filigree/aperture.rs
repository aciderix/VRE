use super::*;
use std::collections::BTreeMap;

pub(super) struct Hole {
    pub id: String,
    pub cells: Vec<usize>,
    depth: Option<f32>,
    scores: Vec<(usize, f32, f32)>,
}

// Eight-connected background. Even a diagonal path to the exterior vetoes a hole.
// Label with the first pixel plus one, independently of other components.
fn enclosed(mask: &[u8], w: usize) -> Vec<u32> {
    let mut labels = vec![0; mask.len()];
    let mut queue = vec![];
    for seed in 0..mask.len() {
        if mask[seed] != 0 || labels[seed] != 0 {
            continue;
        }
        let mut exterior = false;
        queue.clear();
        queue.push(seed);
        labels[seed] = seed as u32 + 1;
        let mut head = 0;
        while head < queue.len() {
            let i = queue[head];
            head += 1;
            let x = i % w;
            let y = i / w;
            exterior |= x == 0 || x + 1 == w || y == 0 || y + 1 == mask.len() / w;
            for r in y.saturating_sub(1)..=(y + 1).min(mask.len() / w - 1) {
                for c in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = r * w + c;
                    if mask[j] == 0 && labels[j] == 0 {
                        labels[j] = seed as u32 + 1;
                        queue.push(j);
                    }
                }
            }
        }
        if exterior {
            for &i in &queue {
                labels[i] = u32::MAX;
            }
        }
    }
    for i in &mut labels {
        if *i == u32::MAX {
            *i = 0;
        }
    }
    labels
}
fn uv(i: usize, w: usize) -> Vec2 {
    Vec2::new((i % w) as f32, (i / w) as f32)
}

fn candidates(v: &View, mask: &[u8]) -> Result<Vec<Hole>> {
    let labels = enclosed(mask, v.w);
    let mut groups = BTreeMap::new();
    for (i, &id) in labels.iter().enumerate() {
        if id > 0 {
            groups.entry(id).or_insert_with(Vec::new).push(i);
        }
    }
    let mut holes = vec![];
    for (id, cells) in groups {
        if cells.len() < 32 {
            continue;
        }
        require(holes.len() < 512, "too many aperture candidates")?;
        let seed = id as usize - 1;
        let mut border = vec![];
        for &i in &cells {
            for j in [i - 1, i + 1, i - v.w, i + v.w] {
                if mask[j] != 0 && v.z[j].is_finite() {
                    border.push(j);
                }
            }
        }
        border.sort_unstable();
        border.dedup();
        let mut z: Vec<_> = border.iter().map(|&i| v.z[i]).collect();
        z.sort_unstable_by(f32::total_cmp);
        let depth = (z.len() >= 8).then(|| z[z.len() / 2]);
        holes.push(Hole {
            id: format!("gap-{}-{}", seed % v.w, seed / v.w),
            cells,
            depth,
            scores: vec![],
        });
    }
    Ok(holes)
}

impl Hole {
    // All three depths must map to the SAME enclosed background component.
    // Other holes, cropped pixels and exterior background cannot add votes.
    fn score(&self, v: &View, cam: Camera, labels: &[u32]) -> f32 {
        let Some(z) = self.depth else { return 0. };
        let mut bins = BTreeMap::new();
        let mut total = 0;
        for &i in self.cells.iter().step_by(self.cells.len().div_ceil(2048)) {
            total += 1;
            let p = unproject(v.cam, uv(i, v.w), z);
            let votes = [-3., 0., 3.].map(|d| {
                v.index(cam.project(p + v.cam.eye * (d / v.cam.scale)))
                    .map_or(0, |j| labels[j])
            });
            if votes[0] != 0 && votes == [votes[0]; 3] {
                *bins.entry(votes[0]).or_insert(0) += 1;
            }
        }
        bins.values().copied().max().unwrap_or(0) as f32 / total as f32
    }
    pub fn supported(&self) -> bool {
        [-1., 1.].iter().all(|s| {
            self.scores
                .iter()
                .any(|&(_, a, f)| a * s >= 8. && f >= 0.60)
        })
    }
    pub fn class(&self) -> &'static str {
        if self.supported() {
            "supported_opening"
        } else if self.depth.is_none() {
            "missing_depth"
        } else {
            "unconfirmed"
        }
    }
    pub fn record(&self, w: usize) -> Value {
        let scores = self
            .scores
            .iter()
            .map(|&(frame, angle, ratio)| json!({"frame":frame,"angle_deg":angle,"fraction":ratio}))
            .collect::<Vec<_>>();
        let runs: Vec<_> = self
            .cells
            .chunk_by(|a, b| *a + 1 == *b && a / w == b / w)
            .map(|r| [r[0] % w, r[0] / w, r.len()])
            .collect();
        json!({"id":self.id,"class":self.class(),"area_px2":self.cells.len(),
            "runs_xy_length":runs,"border_z":self.depth,"views":scores})
    }
}

pub(super) fn analyze(
    parent: &Path,
    doc: &Value,
    v: &View,
    mask: &[u8],
    cancel: &AtomicBool,
) -> Result<Vec<Hole>> {
    let mut holes = candidates(v, mask)?;
    for item in doc["inputs"].as_array().unwrap() {
        checkpoint(cancel)?;
        let r: Report = serde_json::from_value(item["camera"].clone())?;
        let cam = r.camera()?;
        require(
            r.size == [v.w, v.h] && item["frame"] == r.frame,
            "inconsistent aperture view",
        )?;
        let path = parent.join(&r.id).join("mask.png");
        require(item["mask_sha256"] == digest(&path)?, "mask hash mismatch")?;
        let angle = cam
            .eye
            .dot(v.cam.right)
            .atan2(cam.eye.dot(v.cam.eye))
            .to_degrees();
        if holes.is_empty() || r.frame == v.frame || !(8.0..=55.).contains(&angle.abs()) {
            continue;
        }
        let labels = enclosed(&image(&path, r.size, 1)?, v.w);
        for hole in holes.iter_mut().filter(|h| h.depth.is_some()) {
            hole.scores
                .push((r.frame, angle, hole.score(v, cam, &labels)));
        }
    }
    Ok(holes)
}

const N: usize = 192;
fn ray(i: usize) -> Vec2 {
    Vec2::from_angle(std::f32::consts::TAU * i as f32 / N as f32)
}

// A rounded, explicitly designed wall. Only fit a single star-shaped inner loop.
// The outer edge stops at the next background pixel or the user's width limit.
pub(super) fn rim(v: &View, hole: &Hole, mask: &[u8], spec: &Rim) -> Result<(Mesh, Value)> {
    require(hole.supported(), "rim requires two-sided opening support")?;
    let center = hole.cells.iter().map(|&i| uv(i, v.w)).sum::<Vec2>() / hole.cells.len() as f32;
    let mut inside = vec![false; mask.len()];
    for &i in &hole.cells {
        inside[i] = true;
    }
    require(
        v.index(center).is_some_and(|i| inside[i]),
        "opening is not radial",
    )?;
    let max_range = hole
        .cells
        .iter()
        .map(|&i| uv(i, v.w).distance(center))
        .fold(0., f32::max)
        + 1.;
    let mut profile = Vec::new();
    for i in 0..N {
        let at = |r| v.index(center + ray(i) * r);
        let mut inner = 0.;
        // On oblique edges a digital ray can briefly leave and reenter
        // the same hole. Fit the last exit and verify the full silhouette below.
        for k in 0..(max_range * 4.).ceil() as usize {
            let d = k as f32 * 0.25;
            if at(d).is_some_and(|j| inside[j]) {
                inner = d + 0.25;
            }
        }
        let mut outer = inner;
        while outer < inner + spec.width_px && at(outer).is_some_and(|j| mask[j] > 0) {
            outer += 0.25;
        }
        require(outer - inner >= 1.5, "insufficient material around opening")?;
        profile.push(Vec2::new(
            inner - 0.125,
            (outer - 0.125).min(inner - 0.125 + spec.width_px),
        ));
    }
    for _ in 0..6 {
        let prev = profile.clone();
        for (i, r) in profile.iter_mut().enumerate() {
            *r = prev[i] * 0.5 + (prev[(i + N - 1) % N] + prev[(i + 1) % N]) * 0.25;
        }
    }
    let mut common = 0;
    let mut union = hole.cells.len();
    let mut overhang = 0;
    let mut band = 0;
    let extent = profile.iter().map(|r| r.y).fold(0., f32::max);
    for (i, &m) in mask.iter().enumerate() {
        let d = uv(i, v.w) - center;
        if d.length_squared() > extent * extent {
            continue;
        }
        let a = d.to_angle().rem_euclid(std::f32::consts::TAU) * N as f32 / std::f32::consts::TAU;
        let j = a as usize % N;
        let r = profile[j].lerp(profile[(j + 1) % N], a.fract());
        if d.length() < r.x {
            if inside[i] {
                common += 1;
            } else {
                union += 1;
            }
        } else if d.length() <= r.y {
            band += 1;
            overhang += usize::from(m == 0);
        }
    }
    let iou = common as f32 / union as f32;
    require(
        iou >= 0.94 && band > 0 && overhang * 20 <= band,
        "rim would distort the observed opening",
    )?;
    let mut mesh = Mesh::default();
    let depth = hole.depth.unwrap();
    for (i, r) in profile.iter().enumerate() {
        for j in 0..SIDES {
            let (s, c) = phase(j).sin_cos();
            let radius = r.x + (r.y - r.x) * (1. + c) * 0.5;
            let z = depth + (1. - s) * spec.thickness_px * 0.5 / v.cam.scale;
            mesh.p.push(unproject(v.cam, center + ray(i) * radius, z));
        }
    }
    // Image Y points down, so cross-section then angular progression is outward.
    bridge(&mut mesh, N, true);
    let radii: Vec<_> = profile.iter().map(|v| v.to_array()).collect();
    Ok((
        mesh,
        json!({"opening":hole.id,"class":"designed_rim","center_px":center.to_array(),"inner_outer_px":radii,"front_z":depth,"thickness_px":spec.thickness_px,"opening_iou":iou,"overhang_px2":overhang}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn disk() -> (View, Vec<u8>) {
        let size = 128;
        let cam = Camera::new(size, size, 0., &Settings::default());
        let mask: Vec<_> = (0..size * size)
            .map(|i| u8::from((20.0..=32.).contains(&uv(i, size).distance(Vec2::splat(63.5)))))
            .collect();
        (
            View {
                w: size,
                h: size,
                frame: 0,
                time: 0.,
                cam,
                yaw: 0.,
                rgb: vec![0; size * size * 3],
                z: vec![1.5; size * size],
                sdf: vec![],
                grey: vec![],
            },
            mask,
        )
    }
    #[test]
    fn leaks_and_black_paint_are_not_openings() {
        let (v, mut mask) = disk();
        assert_eq!(candidates(&v, &mask).unwrap().len(), 1);
        for i in 0..64 {
            mask[i * 129] = 0;
        }
        assert!(candidates(&v, &mask).unwrap().is_empty());
        mask.fill(1);
        assert!(candidates(&v, &mask).unwrap().is_empty());
    }
    #[test]
    fn require_enclosed_support_on_both_sides_and_make_a_torus() {
        let (v, mask) = disk();
        let mut h = candidates(&v, &mask).unwrap().pop().unwrap();
        let spec = Rim {
            opening: h.id.clone(),
            thickness_px: 5.,
            width_px: 8.,
        };
        assert_eq!(h.score(&v, v.cam, &vec![0; mask.len()]), 0.);
        for a in [10., 20., -15.] {
            assert!(rim(&v, &h, &mask, &spec).is_err());
            let f = h.score(
                &v,
                Camera::new(v.w, v.h, a, &Settings::default()),
                &enclosed(&mask, v.w),
            );
            assert!(f > 0.8);
            h.scores.push((h.scores.len(), a, f));
        }
        let (m, data) = rim(&v, &h, &mask, &spec).unwrap();
        assert!(data["opening_iou"].as_f64().unwrap() > 0.95);
        assert_eq!(m.topology()["irregular_edges"], 0);
        assert_eq!(m.t.len(), 2 * m.p.len());
        let volume: f32 =
            m.t.iter()
                .map(|&[a, b, c]| m.p[a].dot(m.p[b].cross(m.p[c])))
                .sum();
        assert!(volume > 0.);
    }
    #[test]
    fn no_support_without_border_depth() {
        let (mut v, mask) = disk();
        v.z.fill(f32::INFINITY);
        let h = candidates(&v, &mask).unwrap().pop().unwrap();
        assert_eq!(h.score(&v, v.cam, &enclosed(&mask, v.w)), 0.);
        assert_eq!(h.record(v.w)["class"], "missing_depth");
    }
}
