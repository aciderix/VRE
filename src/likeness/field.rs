//! Distance fields on pixel grids. Pixel `i` covers `[i, i + 1)`, so its
//! centre lies at `i + 0.5`, as in the renderer and the workspace.
use crate::features::edges::Edge;
use glam::DVec2 as V;
use std::f64::consts::PI;

const FAR: f64 = 1e30;
/// No site in the grid.
pub(crate) const NONE: u32 = u32::MAX;

/// For every pixel, the squared distance to the nearest site's centre and
/// that site's row-major index, or `NONE` when the grid holds no site.
/// Exact Euclidean transform after Felzenszwalb and Huttenlocher.
pub(crate) fn transform(sites: &[bool], w: usize, h: usize) -> (Vec<f64>, Vec<u32>) {
    // Columns: the nearest site above or below, and its row.
    let mut g = vec![FAR; w * h];
    let mut row = vec![NONE; w * h];
    for x in 0..w {
        let mut last = None;
        for y in 0..h {
            if sites[y * w + x] {
                last = Some(y);
            }
            if let Some(s) = last {
                g[y * w + x] = ((y - s) * (y - s)) as f64;
                row[y * w + x] = s as u32;
            }
        }
        let mut next = None;
        for y in (0..h).rev() {
            if sites[y * w + x] {
                next = Some(y);
            }
            if let Some(s) = next {
                let d = ((s - y) * (s - y)) as f64;
                if d < g[y * w + x] {
                    g[y * w + x] = d;
                    row[y * w + x] = s as u32;
                }
            }
        }
    }
    // Rows: the lower envelope of the parabolas of the columns that see a site.
    let mut d2 = vec![FAR; w * h];
    let mut site = vec![NONE; w * h];
    let mut v = vec![0usize; w];
    let mut z = vec![0f64; w + 1];
    for y in 0..h {
        let base = y * w;
        let mut k: isize = -1;
        for q in 0..w {
            let fq = g[base + q];
            if fq >= FAR {
                continue;
            }
            loop {
                if k < 0 {
                    k = 0;
                    v[0] = q;
                    z[0] = f64::NEG_INFINITY;
                    z[1] = f64::INFINITY;
                    break;
                }
                let p = v[k as usize];
                let s = ((fq + (q * q) as f64) - (g[base + p] + (p * p) as f64))
                    / (2. * (q as f64 - p as f64));
                if s <= z[k as usize] {
                    k -= 1;
                    continue;
                }
                k += 1;
                v[k as usize] = q;
                z[k as usize] = s;
                z[k as usize + 1] = f64::INFINITY;
                break;
            }
        }
        if k < 0 {
            continue;
        }
        let mut j = 0;
        for q in 0..w {
            while z[j + 1] < q as f64 {
                j += 1;
            }
            let p = v[j];
            let dx = q as f64 - p as f64;
            d2[base + q] = dx * dx + g[base + p];
            site[base + q] = (row[base + p] as usize * w + p) as u32;
        }
    }
    (d2, site)
}

/// Signed distance to the boundary of a mask, positive inside, with the
/// nearest inside pixel of every outside pixel. The frame counts as outside.
pub(crate) struct Signed {
    pub w: usize,
    pub h: usize,
    pub sdf: Vec<f32>,
    /// For an outside pixel, the nearest inside pixel, or `NONE`.
    pub inside: Vec<u32>,
}

impl Signed {
    pub fn new(mask: &[bool], w: usize, h: usize) -> Self {
        let (out2, inside) = transform(mask, w, h);
        let outside: Vec<bool> = mask.iter().map(|m| !m).collect();
        let (in2, _) = transform(&outside, w, h);
        let mut sdf = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                sdf[i] = if mask[i] {
                    let border = (x + 1).min(y + 1).min(w - x).min(h - y) as f64;
                    (in2[i].sqrt().min(border) - 0.5) as f32
                } else {
                    (0.5 - out2[i].sqrt().min(1e6)) as f32
                };
            }
        }
        Self { w, h, sdf, inside }
    }

    /// Bilinear signed distance at a point of the grid, in pixels.
    pub fn at(&self, q: V) -> f64 {
        let x = (q.x - 0.5).clamp(0., (self.w - 1) as f64);
        let y = (q.y - 0.5).clamp(0., (self.h - 1) as f64);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let s = |x: usize, y: usize| f64::from(self.sdf[y * self.w + x]);
        (s(x0, y0) * (1. - fx) + s(x1, y0) * fx) * (1. - fy)
            + (s(x0, y1) * (1. - fx) + s(x1, y1) * fx) * fy
    }

    /// The nearest inside pixel to a point, if the mask has one.
    pub fn nearest_inside(&self, q: V) -> Option<usize> {
        let i = self.pixel(q);
        if self.sdf[i] > 0. {
            return Some(i);
        }
        (self.inside[i] != NONE).then_some(self.inside[i] as usize)
    }

    pub fn pixel(&self, q: V) -> usize {
        let x = (q.x.floor().max(0.) as usize).min(self.w - 1);
        let y = (q.y.floor().max(0.) as usize).min(self.h - 1);
        y * self.w + x
    }
}

/// Orientation class of an edge normal: eight bins over half a turn, so the
/// direction of the contrast does not matter.
pub(crate) fn bin(normal: V) -> usize {
    let angle = normal.y.atan2(normal.x).rem_euclid(PI);
    ((angle / (PI / 8.)) as usize).min(7)
}

/// For each orientation bin and pixel, the nearest edge point whose normal
/// lies within about 34 degrees.
pub(crate) struct Oriented {
    w: usize,
    h: usize,
    bins: Vec<Vec<u32>>,
}

impl Oriented {
    pub fn new(points: &[Edge], w: usize, h: usize) -> Self {
        let mut bins = Vec::with_capacity(8);
        for b in 0..8 {
            let mut sites = vec![false; w * h];
            let mut owner = vec![NONE; w * h];
            for (i, e) in points.iter().enumerate() {
                let d = (bin(e.normal) + 8 - b) % 8;
                if !(d == 0 || d == 1 || d == 7) {
                    continue;
                }
                let (x, y) = (e.p.x.floor(), e.p.y.floor());
                if x < 0. || y < 0. || x >= w as f64 || y >= h as f64 {
                    continue;
                }
                let at = y as usize * w + x as usize;
                if !sites[at] {
                    sites[at] = true;
                    owner[at] = i as u32;
                }
            }
            let (_, site) = transform(&sites, w, h);
            bins.push(
                site.into_iter()
                    .map(|s| if s == NONE { NONE } else { owner[s as usize] })
                    .collect(),
            );
        }
        Self { w, h, bins }
    }

    /// The nearest compatible point to `q`, by its pixel.
    pub fn nearest(&self, q: V, normal: V) -> Option<usize> {
        let x = (q.x.floor().max(0.) as usize).min(self.w - 1);
        let y = (q.y.floor().max(0.) as usize).min(self.h - 1);
        let id = self.bins[bin(normal)][y * self.w + x];
        (id != NONE).then_some(id as usize)
    }
}

/// Even-odd fill of closed loops given in source pixels, at the pixel
/// centres of a grid where source `x` maps to `(x - origin.x) * scale`.
pub(crate) fn fill(
    loops: &[&Vec<[f64; 2]>],
    origin: [f64; 2],
    scale: f64,
    w: usize,
    h: usize,
) -> Vec<bool> {
    let mut inside = vec![false; w * h];
    let mut crossings = Vec::new();
    for y in 0..h {
        let sy = (y as f64 + 0.5) / scale + origin[1];
        crossings.clear();
        for points in loops {
            for k in 0..points.len() {
                let (a, c) = (points[k], points[(k + 1) % points.len()]);
                if (a[1] <= sy) != (c[1] <= sy) {
                    let x = a[0] + (sy - a[1]) / (c[1] - a[1]) * (c[0] - a[0]);
                    crossings.push((x - origin[0]) * scale);
                }
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            let from = (pair[0] - 0.5).ceil().clamp(0., w as f64) as usize;
            let end = (pair[1] - 0.5).ceil().clamp(0., w as f64) as usize;
            for x in from..end {
                inside[y * w + x] = true;
            }
        }
    }
    inside
}

/// Average of the two directed means between four-connected inner boundary
/// pixel centres, including holes. Return distance and fraction of the
/// reference bounding box diagonal. An empty mask has no contour.
pub(super) fn symmetric(
    reference: &[bool],
    model: &[bool],
    w: usize,
    h: usize,
) -> Option<(f64, f64)> {
    let boundary = |mask: &[bool]| -> Vec<bool> {
        mask.iter()
            .enumerate()
            .map(|(i, &on)| {
                on && (i < w
                    || i >= w * (h - 1)
                    || i % w == 0
                    || i % w == w - 1
                    || !mask[i - 1]
                    || !mask[i + 1]
                    || !mask[i - w]
                    || !mask[i + w])
            })
            .collect()
    };
    let a = boundary(reference);
    let b = boundary(model);
    let mean = |from: &[bool], to: &[bool]| {
        let (squared, _) = transform(to, w, h);
        let mut count = 0;
        let mut sum = 0.;
        for (&site, d) in from.iter().zip(squared) {
            if site {
                count += 1;
                sum += d.sqrt();
            }
        }
        sum / f64::from(count)
    };
    if !a.contains(&true) || !b.contains(&true) {
        return None;
    }
    let (mut l, mut t, mut r, mut bottom) = (w, h, 0, 0);
    for (i, &site) in a.iter().enumerate() {
        if site {
            l = l.min(i % w);
            r = r.max(i % w + 1);
            t = t.min(i / w);
            bottom = bottom.max(i / w + 1);
        }
    }
    let distance = (mean(&a, &b) + mean(&b, &a)) / 2.;
    Some((
        distance,
        distance / ((r - l) as f64).hypot((bottom - t) as f64),
    ))
}
