//! Subpixel ridge tracking around a guided Catmull-Rom path.
use super::*;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub id: String,
    pub points: Vec<[f32; 2]>,
    pub radius_px: f32,
    pub lift_px: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dark: bool,
    pub search_px: f32,
}
impl Stroke {
    pub(super) fn validate(&self, w: usize, h: usize) -> Result<()> {
        require(
            valid_id(&self.id)
                && (2..=128).contains(&self.points.len())
                && (1.2..=16.).contains(&self.radius_px)
                && (0.0..=5.).contains(&self.search_px)
                && ((0.1..=4.).contains(&self.lift_px) || (-0.6..=-0.1).contains(&self.lift_px))
                && self.lift_px <= self.radius_px
                && self
                    .points
                    .iter()
                    .all(|&[x, y]| x >= 0. && y >= 0. && x < w as f32 && y < h as f32),
            "invalid ornament settings",
        )?;
        let length = self
            .points
            .windows(2)
            .map(|p| Vec2::from(p[0]).distance(p[1].into()))
            .sum::<f32>();
        require(
            (3.0..=5500.).contains(&length),
            "stroke length outside limits",
        )
    }
    pub(in crate::components::volume) fn sample(&self) -> Vec<Vec2> {
        let mut out = vec![];
        let p = |i: usize| Vec2::from(self.points[i.min(self.points.len() - 1)]);
        for i in 0..self.points.len() - 1 {
            let (a, b, c, d) = (p(i.saturating_sub(1)), p(i), p(i + 1), p(i + 2));
            let steps = (b.distance(c) * 2.).ceil().max(1.) as usize;
            for k in 0..steps {
                let t = k as f32 / steps as f32;
                out.push(
                    b + 0.5
                        * t
                        * ((c - a)
                            + t * ((2. * a - 5. * b + 4. * c - d) + t * (3. * (b - c) + d - a))),
                );
            }
        }
        out.push(p(self.points.len() - 1));
        out
    }
}
pub(in crate::components::volume) fn sample<F: Fn(usize) -> f32>(
    v: &View,
    p: Vec2,
    f: F,
) -> Option<f32> {
    if p.x < 0. || p.y < 0. || p.x >= (v.w - 1) as f32 || p.y >= (v.h - 1) as f32 {
        return None;
    }
    let i = p.y as usize * v.w + p.x as usize;
    let a = p.fract();
    let row = |i| f(i) * (1. - a.x) + f(i + 1) * a.x;
    let val = row(i) * (1. - a.y) + row(i + v.w) * a.y;
    val.is_finite().then_some(val)
}
fn contrast(v: &View, q: Vec2, n: Vec2, dark: bool) -> f32 {
    let grey = |p| {
        sample(v, p, |i| {
            let c = &v.rgb[3 * i..3 * i + 3];
            0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32
        })
    };
    if let (Some(a), Some(b), Some(c)) = (grey(q - n), grey(q), grey(q + n)) {
        let sign = if dark { -1. } else { 1. };
        sign * (b - 0.5 * (a + c)) - 0.18 * (a - c).abs()
    } else {
        0.
    }
}
#[derive(Clone, Copy)]
struct Point {
    p: Vec2,
    normal: Vec2,
    support: f32,
}
fn track(v: &View, s: &Stroke) -> Vec<Point> {
    let line = s.sample();
    let mut normals = vec![];
    let mut offsets = vec![];
    for (i, &p) in line.iter().enumerate() {
        let n = (line[(i + 2).min(line.len() - 1)] - line[i.saturating_sub(2)])
            .normalize_or_zero()
            .perp();
        let mut shift = 0.;
        let mut best = contrast(v, p, n * s.radius_px, s.dark).max(0.);
        let steps = (s.search_px * 2.) as i32;
        for k in -steps..=steps {
            let d = k as f32 * 0.5;
            let score = contrast(v, p + n * d, n * s.radius_px, s.dark) - 3. * d * d;
            if score > best {
                best = score;
                shift = d;
            }
        }
        offsets.push(shift);
        normals.push(n);
    }
    // A slowly varying offset follows the ridge without tracking every glint.
    for _ in 0..3 {
        let old = offsets.clone();
        let radius = (s.radius_px * 1.6).round() as usize;
        for (i, u) in offsets.iter_mut().enumerate() {
            let window = &old[i.saturating_sub(radius)..(i + 1 + radius).min(old.len())];
            *u = window.iter().sum::<f32>() / window.len() as f32;
        }
    }
    line.into_iter()
        .enumerate()
        .map(|(i, p)| {
            let neighborhood = &offsets[i.saturating_sub(4)..(i + 5).min(offsets.len())];
            let normal = normals[i] * s.radius_px;
            let p = p + normals[i] * (neighborhood.iter().sum::<f32>() / neighborhood.len() as f32);
            Point {
                p,
                normal,
                support: contrast(v, p, normal, s.dark),
            }
        })
        .collect()
}

pub(super) struct Guides {
    pub lift: Vec<f32>,
    pub ids: Vec<u8>,
    pub near: Vec<bool>,
    lines: Vec<Vec<Point>>,
}
impl Guides {
    pub fn new(v: &View, study: &Study, cancel: &AtomicBool) -> Result<Self> {
        let mut lift = vec![0f32; v.w * v.h];
        let mut ids = vec![0; lift.len()];
        let mut near = vec![false; lift.len()];
        let mut lines = vec![];
        let mut work = 0;
        for (index, s) in study.strokes.iter().enumerate() {
            checkpoint(cancel)?;
            let line = track(v, s);
            let r = s.radius_px;
            let side = (r + 4.).ceil() as i32;
            work += line.len() * ((side * 2 + 1).pow(2) as usize);
            require(work <= 90_000_000, "stroke budget exceeded")?;
            let evidence = line
                .iter()
                .map(|q| (q.support / 55.).clamp(0., 1.))
                .sum::<f32>()
                / line.len() as f32;
            let amplitude = s.lift_px * (0.62 + 0.38 * evidence);
            for &Point { p, .. } in &line {
                for y in (p.y as i32 - side).max(0)..=(p.y as i32 + side).min(v.h as i32 - 1) {
                    for x in (p.x as i32 - side).max(0)..=(p.x as i32 + side).min(v.w as i32 - 1) {
                        let k = y as usize * v.w + x as usize;
                        near[k] = true;
                        let q = p.distance_squared(Vec2::new(x as f32, y as f32)) / (r * r);
                        if q >= 1. {
                            continue;
                        }
                        let h = amplitude * (1. - q).powi(2);
                        if h.abs() > lift[k].abs() {
                            lift[k] = h;
                            ids[k] = (index + 1) as u8;
                        }
                    }
                }
            }
            lines.push(line);
        }
        Ok(Self {
            lift,
            ids,
            near,
            lines,
        })
    }
    pub fn save(
        &self,
        v: &View,
        dir: &Path,
        study: &Study,
        before: &[f32],
        after: &[f32],
    ) -> Result<Value> {
        let mut records = vec![];
        let mut supported = 0;
        let mut total = 0;
        let mut raised = 0;
        let mut recessed = 0;
        let mut pixels = [0u8; 3].repeat(v.w * v.h);
        let mut probe = vec![0u8; v.w * v.h * 2];
        for i in 0..self.ids.len() {
            let change = (before[i] - after[i]) * v.cam.scale;
            if change.is_finite() {
                let val = ((change * 4096.).round() + 32768.).clamp(1., 65535.) as u16;
                probe[i * 2..i * 2 + 2].copy_from_slice(&val.to_be_bytes());
                let color = if self.ids[i] > 0 {
                    [42, 220, 181]
                } else if change < 0. {
                    [81, 133, 204]
                } else {
                    [242, 183, 66]
                };
                let weight = (change.abs() * 1.7).min(1.);
                pixels[3 * i..3 * i + 3].copy_from_slice(&color.map(|c| (c as f32 * weight) as u8));
            }
        }
        for (s, line) in study.strokes.iter().zip(&self.lines) {
            let mut xyz = vec![];
            let mut n = 0;
            let mut sum = 0.;
            let mut strong = 0;
            for (j, &Point { p, normal, support }) in line.iter().enumerate() {
                total += 1;
                if support >= 12. {
                    strong += 1;
                    supported += 1;
                }
                let z = |map: &[f32]| sample(v, p, |i| map[i]);
                let (Some(a), Some(b)) = (z(before), z(after)) else {
                    continue;
                };
                if (b - a).abs() > 0.012 {
                    continue;
                }
                let delta = (a - b) * v.cam.scale;
                if delta > 0.1 {
                    raised += 1;
                }
                recessed += usize::from(delta < -0.1);
                sum += delta;
                n += 1;
                if j % 3 == 0 || j + 1 == line.len() {
                    xyz.push(json!({"index":j,"pixel":p.to_array(),"normal_px":normal.to_array(),"position":unproject(v.cam,p,b).to_array(),"contrast":support,"net_lift_px":delta}));
                }
            }
            records.push(json!({"id":s.id,"samples":line.len(),"image_supported":strong,"paired":n,"mean_lift_px":(n>0).then(||sum/n as f32),"points":xyz}));
        }
        fs::write(dir.join("curves.json"), serde_json::to_vec(&records)?)?;
        for (name, channels, data) in [
            ("guides", 1, &self.ids),
            ("delta", 2, &probe),
            ("edits", 3, &pixels),
        ] {
            fs::write(
                dir.join(format!("{name}.png")),
                render::png_bytes(v.w, v.h, channels, data)?,
            )?;
        }
        Ok(
            json!({"count":records.len(),"samples":total,"positive_contrast":supported,"raised_over_tenth_px":raised,"recessed_over_tenth_px":recessed}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn track_a_light_ridge() {
        let mut v = View {
            frame: 0,
            time: 0.,
            yaw: 0.,
            w: 32,
            h: 32,
            cam: Camera::new(32, 32, 0., &Settings::default()),
            rgb: vec![0; 32 * 32 * 3],
            grey: vec![],
            z: vec![],
            sdf: vec![],
        };
        for y in 0..32 {
            v.rgb[3 * (y * 32 + 15)..3 * (y * 32 + 16)].fill(255);
        }
        let s = Stroke {
            id: "edge".into(),
            points: vec![[13., 4.], [13., 14.], [13., 27.]],
            radius_px: 2.,
            lift_px: 0.6,
            dark: false,
            search_px: 2.,
        };
        assert!(track(&v, &s).iter().all(|q| (q.p.x - 15.).abs() < 0.01));
        let mut fixed = s;
        fixed.search_px = 0.;
        assert!(track(&v, &fixed).iter().all(|q| (q.p.x - 13.).abs() < 0.01));
    }
}
