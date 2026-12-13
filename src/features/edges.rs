//! Subpixel non-maximum suppression and direction-aware contour tracing.
use super::{Control, Error, Raster, Result, V};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub p: V,
    pub normal: V,
}
pub(crate) struct Field {
    pub w: usize,
    pub h: usize,
    pub points: Vec<Edge>,
    map: Vec<u32>,
}
impl Field {
    pub(crate) fn new(
        raster: &Raster,
        [l, t, r, b]: [u32; 4],
        contrast: u8,
        control: &Control,
    ) -> Result<Self> {
        let (w, h) = ((r - l) as usize, (b - t) as usize);
        let mut light = Vec::with_capacity(w * h);
        for y in t..b {
            control.check()?;
            for x in l..r {
                let [r, g, b, a] = raster.rgba[(y * raster.width + x) as usize].map(f32::from);
                light.push((0.299 * r + 0.587 * g + 0.114 * b - 255.) * a / 255. + 255.);
            }
        }
        // Sobel, scaled to the contrast of an axis-aligned step.
        let gradient = |i: usize, a: usize, b: usize| {
            (light[i + a - b] + 2. * light[i + a] + light[i + a + b]
                - light[i - a - b]
                - 2. * light[i - a]
                - light[i - a + b])
                * 0.25
        };
        let mut mag = vec![0f32; w * h];
        for y in 1..h - 1 {
            control.check()?;
            for x in 1..w - 1 {
                let i = y * w + x;
                mag[i] = gradient(i, 1, w).hypot(gradient(i, w, 1));
            }
        }
        let mut map = vec![0; w * h];
        let mut points = Vec::new();
        for y in 2..h - 2 {
            control.check()?;
            for x in 2..w - 2 {
                let i = y * w + x;
                let m = mag[i];
                if m < f32::from(contrast) {
                    continue;
                }
                let normal = V::new(gradient(i, 1, w) as f64, gradient(i, w, 1) as f64).normalize();
                let d = normal / normal.abs().max_element();
                let sample = |v: V| {
                    let j = i as isize + v.x.signum() as isize;
                    let k = v.y.signum() as isize * w as isize;
                    let a = v.x.abs() as f32;
                    let b = v.y.abs() as f32;
                    (1. - b) * mag[j as usize]
                        + (1. - a) * mag[(i as isize + k) as usize]
                        + a.min(b) * mag[(j + k) as usize]
                };
                let (lo, hi) = (sample(-d), sample(d));
                if m <= lo || m < hi {
                    continue;
                }
                let shift = 0.5 * f64::from((hi - lo) / ((m - lo) + (m - hi)));
                let p = V::new(x as f64 + 0.5, y as f64 + 0.5) + d * shift;
                if points.len() >= 160_000 {
                    return Err(
                        Error::limit("too many edges, reduce region or raise contrast")
                            .with_target("contrast"),
                    );
                }
                points.push(Edge { p, normal });
                map[i] = points.len() as u32;
            }
        }
        Ok(Self { w, h, points, map })
    }

    pub fn near(&self, p: V, mut visit: impl FnMut(usize, Edge)) {
        let x = p.x.floor() as i32;
        let y = p.y.floor() as i32;
        for j in (y - 2).max(0)..=(y + 2).min(self.h as i32 - 1) {
            for i in (x - 2).max(0)..=(x + 2).min(self.w as i32 - 1) {
                let id = self.map[j as usize * self.w + i as usize];
                if id > 0 {
                    visit(id as usize - 1, self.points[id as usize - 1]);
                }
            }
        }
    }

    pub fn trace(&self, control: &Control) -> Result<Vec<Vec<V>>> {
        let mut used = vec![false; self.points.len()];
        let mut chains = Vec::new();
        for (start, e) in self.points.iter().enumerate() {
            if start % 1024 == 0 {
                control.check()?;
            }
            if used[start] {
                continue;
            }
            used[start] = true;
            let mut chain = vec![e.p];
            for sign in [1., -1.] {
                let mut last = *e;
                loop {
                    let mut best = None;
                    let mut cost = 3.;
                    self.near(last.p, |idx, c| {
                        if used[idx] {
                            return;
                        }
                        let diff = c.p - last.p;
                        let align = last.normal.dot(c.normal);
                        let len = diff.length();
                        let forward = last.normal.perp_dot(diff) * sign;
                        if len > 2.35 || forward < 0.7 * len || align < 0.8 {
                            return;
                        }
                        let score = len + 2. * (len - forward) + 2. * (1. - align);
                        if score < cost {
                            best = Some((idx, c));
                            cost = score;
                        }
                    });
                    let Some((idx, c)) = best else {
                        break;
                    };
                    used[idx] = true;
                    chain.push(c.p);
                    last = c;
                }
                chain.reverse();
            }
            if chain.len() >= 5 {
                chains.push(chain);
            }
        }
        chains.sort_by_key(|c| std::cmp::Reverse(c.len()));
        Ok(chains)
    }
}
