//! Measure a circular face in one reference view, as [ADR 0028] plans: the
//! face's plane from the boundary of one coloured ring, a rectified image,
//! the radii of its rings, the rotational order of each annulus, refined
//! centres with heights from parallax, and rings of same-coloured spots.
//! The agent only points; positions, sizes, counts and spacing are measured.
//! Nothing is stored.
//!
//! [ADR 0028]: ../../docs/decisions/0028-measured-detail-inventory.md
use crate::views::{Raster, encode, line, reduce};
use glam::DVec2 as V;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use vre_core::views::{Role, View};
use vre_core::{Control, Error, Result};

pub mod compare;
mod rings;
pub mod stability;
#[cfg(test)]
mod tests;

/// Arguments of `measure_face`.
#[derive(Debug, Clone, Deserialize, serde::Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub view: String,
    /// A point on a coloured ring of the face, source pixels.
    pub seed_px: [f64; 2],
    /// Largest colour difference from the seed, CIE76, 2..60.
    #[serde(default = "tolerance")]
    #[schemars(range(min = 2.0, max = 60.0))]
    pub tolerance: f64,
    /// Up to 4 points near centres of raised or sunken round elements.
    #[serde(default)]
    pub centres_px: Vec<[f64; 2]>,
    /// A point on one small repeated spot, such as a stone.
    #[serde(default)]
    pub spot_px: Option<[f64; 2]>,
    /// Sheet height, 128..1024 px.
    #[serde(default = "max_px")]
    #[schemars(range(min = 128, max = 1024))]
    pub max_px: u32,
    #[serde(default)]
    pub plane: PlaneMethod,
}

/// Plane from the seed colour's edges, or refined by sharp concentric rings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, serde::Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlaneMethod {
    #[default]
    Colour,
    Rings,
}

fn tolerance() -> f64 {
    16.
}
fn max_px() -> u32 {
    768
}

/// Window pixels the tool accepts: about 2,450 pixels square.
const MAX_PIXELS: usize = 6_000_000;
/// Angles sampled around a circle.
const TURN: usize = 720;
/// Highest rotational order tested.
const ORDERS: usize = 64;
/// Annulus width and reach, in units of the face's radius.
const BAND: f64 = 0.06;
const REACH: f64 = 1.44;
/// Smallest power ratio, against the median order, that counts as a repeat.
const SIGNIFICANT: f64 = 8.;

fn round3(x: f64) -> f64 {
    (x * 1000.).round() / 1000.
}
fn round1(x: f64) -> f64 {
    (x * 10.).round() / 10.
}

/// Deterministic SplitMix64, so the same image always gives the same fit.
struct Draw(u64);
impl Draw {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// CIELAB under D65 from 8-bit sRGB.
pub(crate) fn lab([r, g, b, _]: [u8; 4]) -> [f32; 3] {
    let lin = |c: u8| {
        let c = f32::from(c) / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(r), lin(g), lin(b));
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.950_47;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.088_83;
    let f = |t: f32| {
        if t > 0.008_856 {
            t.cbrt()
        } else {
            7.787 * t + 16. / 116.
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116. * fy - 16., 500. * (fx - fy), 200. * (fy - fz)]
}

pub(crate) fn difference(a: [f32; 3], b: [f32; 3]) -> f64 {
    let d = |i: usize| f64::from(a[i] - b[i]);
    (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
}

/// The view's window: colours, Lab values and the subject's extent.
struct Image {
    w: usize,
    h: usize,
    origin: V,
    rgba: Vec<[u8; 4]>,
    lab: Vec<[f32; 3]>,
    inside: Vec<bool>,
}

impl Image {
    fn new(raster: &Raster, view: &View, control: &Control) -> Result<Self> {
        let [l, t, r, b] = view.window_px;
        let (w, h) = ((r - l) as usize, (b - t) as usize);
        if w * h > MAX_PIXELS {
            return Err(Error::limit(format!(
                "the view holds {} pixels; measure_face reads at most {MAX_PIXELS}",
                w * h
            ))
            .with_target(&view.id));
        }
        let mut rgba = Vec::with_capacity(w * h);
        for y in t..b {
            control.check()?;
            let row = (y * raster.width) as usize;
            rgba.extend_from_slice(&raster.rgba[row + l as usize..row + r as usize]);
        }
        let lab = rgba.iter().map(|&p| lab(p)).collect();
        let origin = V::new(f64::from(l), f64::from(t));
        let inside = match &view.silhouette {
            Some(s) => fill(s.outer.iter().chain(&s.holes), origin, w, h),
            None => rgba.iter().map(|p| p[3] > 0).collect(),
        };
        Ok(Self {
            w,
            h,
            origin,
            rgba,
            lab,
            inside,
        })
    }

    fn contains(&self, p: V) -> bool {
        p.x >= 0. && p.y >= 0. && p.x < self.w as f64 && p.y < self.h as f64
    }

    /// Bilinear Lab at a point in window pixels, pixel centres at +0.5.
    fn sample(&self, p: V) -> Option<[f32; 3]> {
        let (x, y) = (p.x - 0.5, p.y - 0.5);
        if !(x >= 0. && y >= 0. && x <= (self.w - 1) as f64 && y <= (self.h - 1) as f64) {
            return None;
        }
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
        let at = |xx: usize, yy: usize| self.lab[yy * self.w + xx];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        Some(std::array::from_fn(|i| {
            (a[i] * (1. - fx) + b[i] * fx) * (1. - fy) + (c[i] * (1. - fx) + d[i] * fx) * fy
        }))
    }

    /// Median colour of the subject's pixels within `radius` of a point.
    fn colour_at(&self, p: V, radius: i64) -> Option<[f32; 3]> {
        let (cx, cy) = (p.x as i64, p.y as i64);
        let mut picked: [Vec<f32>; 3] = Default::default();
        for y in cy - radius..=cy + radius {
            for x in cx - radius..=cx + radius {
                if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
                    continue;
                }
                let i = y as usize * self.w + x as usize;
                if self.inside[i] {
                    for (c, v) in picked.iter_mut().zip(self.lab[i]) {
                        c.push(v);
                    }
                }
            }
        }
        if picked[0].is_empty() {
            return None;
        }
        Some(std::array::from_fn(|c| {
            let v = &mut picked[c];
            let mid = v.len() / 2;
            *v.select_nth_unstable_by(mid, f32::total_cmp).1
        }))
    }
}

/// Pixels of the window inside the loops, by parity at pixel centres.
fn fill<'a>(
    loops: impl Iterator<Item = &'a Vec<[f64; 2]>>,
    origin: V,
    w: usize,
    h: usize,
) -> Vec<bool> {
    let loops: Vec<&Vec<[f64; 2]>> = loops.collect();
    let mut mask = vec![false; w * h];
    let mut crossings = Vec::new();
    for (row, pixels) in mask.chunks_exact_mut(w).enumerate() {
        let y = origin.y + row as f64 + 0.5;
        crossings.clear();
        for ring in &loops {
            for (i, a) in ring.iter().enumerate() {
                let b = ring[(i + 1) % ring.len()];
                if (a[1] <= y) != (b[1] <= y) {
                    crossings.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) - origin.x);
                }
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            let from = (pair[0] - 0.5).ceil().max(0.) as usize;
            let to = ((pair[1] - 0.5).floor() + 1.).clamp(0., w as f64) as usize;
            for p in pixels.iter_mut().take(to).skip(from) {
                *p = true;
            }
        }
    }
    mask
}

/// An ellipse with semi-axes `a ≥ b`; `phi` turns the major axis from +x.
#[derive(Clone, Copy, Debug)]
struct Ellipse {
    c: V,
    a: f64,
    b: f64,
    phi: f64,
}

impl Ellipse {
    fn from_points(points: &[V]) -> Option<Self> {
        let oval = crate::features::Oval::fit(points, false)
            .or_else(|| crate::features::Oval::fit(points, true))?;
        let (a, b) = (oval.axes.x, oval.axes.y);
        let e = if a >= b {
            Self {
                c: oval.center,
                a,
                b,
                phi: oval.angle,
            }
        } else {
            Self {
                c: oval.center,
                a: b,
                b: a,
                phi: oval.angle + FRAC_PI_2,
            }
        };
        (e.a.is_finite() && e.b > 0. && e.c.is_finite()).then_some(e)
    }

    fn local(&self, p: V) -> V {
        V::from_angle(-self.phi).rotate(p - self.c)
    }

    /// Approximate distance to the curve, and how well an edge normal agrees.
    fn residual(&self, p: V, normal: V) -> (f64, f64) {
        let d = self.local(p);
        let rho = V::new(d.x / self.a, d.y / self.b).length().max(1e-9);
        let distance = (1. - 1. / rho).abs() * d.length();
        let g = V::from_angle(self.phi)
            .rotate(V::new(d.x / (self.a * self.a), d.y / (self.b * self.b)))
            .normalize_or_zero();
        (distance, g.dot(normal).abs())
    }

    /// How far a point lies from the centre, with 1 on the curve.
    fn radial(&self, p: V) -> f64 {
        let d = self.local(p);
        V::new(d.x / self.a, d.y / self.b).length()
    }

    fn sector(&self, p: V, sectors: usize) -> usize {
        let d = self.local(p);
        let t = (d.y / self.b).atan2(d.x / self.a);
        ((t + PI) / TAU * sectors as f64) as usize % sectors
    }

    fn perimeter(&self) -> f64 {
        let (a, b) = (self.a, self.b);
        PI * (3. * (a + b) - ((3. * a + b) * (a + 3. * b)).sqrt())
    }

    fn at(&self, t: f64) -> V {
        self.c + V::from_angle(self.phi).rotate(V::new(self.a * t.cos(), self.b * t.sin()))
    }
}

struct Fitted {
    e: Ellipse,
    rms: f64,
    coverage: f64,
    support: f64,
    inliers: Vec<bool>,
}

const SECTORS: usize = 72;
const INLIER_PX: f64 = 1.2;
const AGREE: f64 = 0.93;

fn assess(e: &Ellipse, points: &[(V, V)], active: &[bool]) -> Fitted {
    let mut inliers = vec![false; points.len()];
    let mut hit = [false; SECTORS];
    let (mut n, mut sq) = (0usize, 0.);
    for (i, &(p, normal)) in points.iter().enumerate() {
        if !active[i] {
            continue;
        }
        let (d, agree) = e.residual(p, normal);
        if d < INLIER_PX && agree > AGREE {
            inliers[i] = true;
            hit[e.sector(p, SECTORS)] = true;
            n += 1;
            sq += d * d;
        }
    }
    Fitted {
        e: *e,
        rms: if n > 0 {
            (sq / n as f64).sqrt()
        } else {
            f64::INFINITY
        },
        coverage: hit.iter().filter(|&&h| h).count() as f64 / SECTORS as f64,
        support: n as f64 / e.perimeter(),
        inliers,
    }
}

/// RANSAC over boundary points, scored by support times angular coverage,
/// then refined by least squares on the inliers.
fn ransac(
    points: &[(V, V)],
    active: &[bool],
    accept: &dyn Fn(&Ellipse) -> bool,
    draw: &mut Draw,
    control: &Control,
) -> Result<Option<Fitted>> {
    let pool: Vec<usize> = (0..points.len()).filter(|&i| active[i]).collect();
    if pool.len() < 60 {
        return Ok(None);
    }
    // Score on a subset; refine on every point.
    let stride = pool.len().div_ceil(12_000);
    let mut scoring = vec![false; points.len()];
    for &i in pool.iter().step_by(stride) {
        scoring[i] = true;
    }
    let mut best: Option<(f64, Ellipse)> = None;
    for round in 0..3000 {
        if round % 250 == 0 {
            control.check()?;
        }
        let sample: Vec<V> = (0..6)
            .map(|_| points[pool[draw.below(pool.len())]].0)
            .collect();
        let Some(e) = Ellipse::from_points(&sample) else {
            continue;
        };
        if !accept(&e) {
            continue;
        }
        let f = assess(&e, points, &scoring);
        let score = f.support * f.coverage;
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, e));
        }
    }
    let Some((_, mut e)) = best else {
        return Ok(None);
    };
    let mut fitted = assess(&e, points, active);
    for _ in 0..3 {
        let chosen: Vec<V> = points
            .iter()
            .zip(&fitted.inliers)
            .filter(|(_, k)| **k)
            .map(|(p, _)| p.0)
            .collect();
        match Ellipse::from_points(&chosen) {
            Some(refined) if accept(&refined) => {
                let next = assess(&refined, points, active);
                // Dividing by perimeter favours a smaller radius even if the
                // exact same pixels fit better after least squares.
                let tighter = next.inliers == fitted.inliers && next.rms < fitted.rms;
                if !tighter && next.support * next.coverage < fitted.support * fitted.coverage {
                    break;
                }
                e = refined;
                fitted = next;
            }
            _ => break,
        }
    }
    fitted.e = e;
    Ok(Some(fitted))
}

/// The face's plane under a parallel camera: a circle of radius `r0` seen as
/// an ellipse with axis ratio `q`. The rectified frame stretches the minor
/// axis by 1/q and keeps source pixels along the major axis.
#[derive(Clone, Copy, Debug)]
struct Plane {
    c: V,
    r0: f64,
    q: f64,
    phi: f64,
}

impl Plane {
    fn major(&self) -> V {
        V::from_angle(self.phi)
    }
    /// Unit minor axis, pointing right, or up when vertical: the direction
    /// along which raised elements shift.
    fn minor(&self) -> V {
        let m = V::from_angle(self.phi + FRAC_PI_2);
        if m.x > 1e-9 || (m.x.abs() <= 1e-9 && m.y < 0.) {
            m
        } else {
            -m
        }
    }
    fn tilt(&self) -> f64 {
        self.q.clamp(0., 1.).acos()
    }
    fn image(&self, x: V) -> V {
        let (a, m) = (self.major(), self.minor());
        self.c + a * x.dot(a) + m * (x.dot(m) * self.q)
    }
    fn rectified(&self, p: V) -> V {
        let (a, m) = (self.major(), self.minor());
        let d = p - self.c;
        a * d.dot(a) + m * (d.dot(m) / self.q)
    }
}

/// A point at radius `r` and angle `t`, clockwise from up, around `centre`.
fn polar(centre: V, r: f64, t: f64) -> V {
    centre + V::new(t.sin(), -t.cos()) * r
}

struct Tables {
    cos: Vec<f64>,
    sin: Vec<f64>,
}
impl Tables {
    fn new() -> Self {
        let n = TURN;
        let (mut cos, mut sin) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for j in 0..n {
            let a = TAU * j as f64 / n as f64;
            cos.push(a.cos());
            sin.push(a.sin());
        }
        Self { cos, sin }
    }
    /// Fourier coefficient of order k of one sampled turn.
    fn coefficient(&self, row: &[f64], k: usize) -> (f64, f64) {
        let n = TURN;
        let (mut re, mut im) = (0., 0.);
        for (j, &x) in row.iter().enumerate() {
            let idx = (k * j) % n;
            re += x * self.cos[idx];
            im -= x * self.sin[idx];
        }
        (re, im)
    }
}

/// Rows of an annulus in Lab, each with its mean removed. Rows with fewer
/// than 90% valid samples are dropped; missing samples take the row mean.
fn annulus(img: &Image, plane: &Plane, centre: V, r_in: f64, r_out: f64) -> Vec<[Vec<f64>; 3]> {
    let rows = (((r_out - r_in) / 1.).ceil() as usize).clamp(2, 24);
    let mut out = Vec::with_capacity(rows);
    for i in 0..rows {
        let r = r_in + (r_out - r_in) * (i as f64 + 0.5) / rows as f64;
        let mut row: [Vec<f64>; 3] = Default::default();
        let mut valid = 0;
        let mut sum = [0f64; 3];
        let mut samples = Vec::with_capacity(TURN);
        for j in 0..TURN {
            let t = TAU * j as f64 / TURN as f64;
            let p = plane.image(polar(centre, r, t));
            let s = img.sample(p);
            if let Some(v) = s {
                valid += 1;
                for c in 0..3 {
                    sum[c] += f64::from(v[c]);
                }
            }
            samples.push(s);
        }
        if valid * 10 < TURN * 9 {
            continue;
        }
        let mean = sum.map(|s| s / valid as f64);
        for (c, values) in row.iter_mut().enumerate() {
            *values = samples
                .iter()
                .map(|s| s.map_or(0., |v| f64::from(v[c]) - mean[c]))
                .collect();
        }
        out.push(row);
    }
    out
}

struct Band {
    from: f64,
    to: f64,
    order: usize,
    ratio: f64,
    share: f64,
    phase: f64,
    second: (usize, f64),
    strongest: usize,
}

/// The rotational orders of every annulus around a centre.
fn orders(
    img: &Image,
    plane: &Plane,
    tables: &Tables,
    centre: V,
    control: &Control,
) -> Result<Vec<Band>> {
    let mut bands = Vec::new();
    let mut from = BAND;
    while from + BAND <= REACH + 1e-9 {
        control.check()?;
        let rows = annulus(
            img,
            plane,
            centre,
            from * plane.r0,
            (from + BAND) * plane.r0,
        );
        if let Some(b) = spectrum(&rows, tables, from, from + BAND) {
            bands.push(b);
        }
        from += BAND;
    }
    Ok(bands)
}

fn spectrum(rows: &[[Vec<f64>; 3]], tables: &Tables, from: f64, to: f64) -> Option<Band> {
    if rows.is_empty() {
        return None;
    }
    let mut power = vec![0f64; ORDERS + 1];
    let mut light = vec![(0f64, 0f64); ORDERS + 1];
    let mut energy = 0.;
    for row in rows {
        for (c, values) in row.iter().enumerate() {
            energy += values.iter().map(|x| x * x).sum::<f64>();
            for (k, p) in power.iter_mut().enumerate().skip(1) {
                let (re, im) = tables.coefficient(values, k);
                *p += re * re + im * im;
                if c == 0 {
                    light[k].0 += re;
                    light[k].1 += im;
                }
            }
        }
    }
    if energy <= 0. {
        return None;
    }
    let mut tested: Vec<f64> = power[2..].to_vec();
    let mid = tested.len() / 2;
    let median = *tested.select_nth_unstable_by(mid, f64::total_cmp).1;
    let mut ranked: Vec<usize> = (2..=ORDERS).collect();
    ranked.sort_by(|&a, &b| power[b].total_cmp(&power[a]));
    let strongest = ranked[0];
    let k = fundamental(&power, strongest);
    let k2 = *ranked.iter().find(|&&o| o != k).unwrap_or(&ranked[1]);
    let ratio = power[k] / median.max(1e-12);
    // The first bright maximum: x = cos(k t − ψ) peaks at t = ψ / k.
    let psi = -light[k].1.atan2(light[k].0);
    let step = TAU / k as f64;
    Some(Band {
        from,
        to,
        order: k,
        ratio,
        share: 2. * power[k] / (TURN as f64 * energy),
        phase: (psi / k as f64).rem_euclid(step),
        second: (k2, power[k2] / median.max(1e-12)),
        strongest,
    })
}

/// Total share of the given orders in their bands around a centre.
fn symmetry(
    img: &Image,
    plane: &Plane,
    tables: &Tables,
    centre: V,
    targets: &[(f64, f64, usize)],
) -> f64 {
    let mut total = 0.;
    for &(from, to, k) in targets {
        let rows = annulus(img, plane, centre, from * plane.r0, to * plane.r0);
        let (mut p, mut energy) = (0., 0.);
        for row in &rows {
            for values in row {
                energy += values.iter().map(|x| x * x).sum::<f64>();
                let (re, im) = tables.coefficient(values, k);
                p += re * re + im * im;
            }
        }
        if energy > 0. {
            total += 2. * p / (TURN as f64 * energy);
        }
    }
    total
}

/// Bands, as (from, to) in units of the face's radius, and their order.
type Targets = Vec<(f64, f64, usize)>;

/// Move a centre to where the face is most rotationally symmetric in the
/// bands that showed a repeat around it.
fn refine(
    img: &Image,
    plane: &Plane,
    tables: &Tables,
    start: V,
    control: &Control,
) -> Result<(V, Targets)> {
    let bands = orders(img, plane, tables, start, control)?;
    let targets: Vec<(f64, f64, usize)> = bands
        .iter()
        .filter(|b| b.ratio >= SIGNIFICANT && b.order >= 3)
        .map(|b| (b.from, b.to, b.order))
        .collect();
    if targets.is_empty() {
        return Ok((start, targets));
    }
    let mut best = (symmetry(img, plane, tables, start, &targets), start);
    for (span, step) in [(0.06f64, 0.01f64), (0.012, 0.002)] {
        let base = best.1;
        let n = (span / step).round() as i64;
        for i in -n..=n {
            control.check()?;
            for j in -n..=n {
                let c = base + V::new(i as f64, j as f64) * step * plane.r0;
                let s = symmetry(img, plane, tables, c, &targets);
                if s > best.0 {
                    best = (s, c);
                }
            }
        }
    }
    Ok((best.1, targets))
}

/// Peaks of the radial edge profile around a centre of the rectified face.
fn rings(
    img: &Image,
    plane: &Plane,
    centre: V,
    around: &str,
    control: &Control,
) -> Result<Vec<Value>> {
    let step = 0.5;
    let first = 0.1 * plane.r0;
    let count = ((REACH * plane.r0 - first) / step) as usize;
    let mut profile = vec![0f64; count];
    let mut light = vec![0f64; count];
    let mut values = Vec::with_capacity(TURN);
    let mut levels = Vec::with_capacity(TURN);
    for (i, slot) in profile.iter_mut().enumerate() {
        if i % 64 == 0 {
            control.check()?;
        }
        let r = first + step * i as f64;
        values.clear();
        levels.clear();
        for j in 0..TURN {
            let t = TAU * j as f64 / TURN as f64;
            let a = img.sample(plane.image(polar(centre, r - step / 2., t)));
            let b = img.sample(plane.image(polar(centre, r + step / 2., t)));
            if let (Some(a), Some(b)) = (a, b) {
                values.push(f64::from((b[0] - a[0]).abs()));
                levels.push(f64::from(a[0] + b[0]) / 2.);
            }
        }
        if values.len() * 2 < TURN {
            continue;
        }
        let upper = values.len() * 65 / 100;
        *slot = *values.select_nth_unstable_by(upper, f64::total_cmp).1 / step;
        let mid = levels.len() / 2;
        light[i] = *levels.select_nth_unstable_by(mid, f64::total_cmp).1;
    }
    let mut sorted: Vec<f64> = profile.iter().copied().filter(|v| *v > 0.).collect();
    if sorted.is_empty() {
        return Ok(Vec::new());
    }
    let mid = sorted.len() / 2;
    let floor = 1.3 * *sorted.select_nth_unstable_by(mid, f64::total_cmp).1;
    let gap = ((0.012 * plane.r0) / step).ceil() as usize;
    let mut peaks: Vec<usize> = (1..count.saturating_sub(1))
        .filter(|&i| {
            let v = profile[i];
            v > floor
                && (i.saturating_sub(gap)..(i + gap + 1).min(count))
                    .all(|j| j == i || profile[j] < v || (profile[j] == v && j > i))
        })
        .collect();
    peaks.sort_by(|&a, &b| profile[b].total_cmp(&profile[a]));
    peaks.truncate(10);
    peaks.sort_unstable();
    let shift = (2. / step) as usize;
    Ok(peaks
        .into_iter()
        .map(|i| {
            let r = first + step * i as f64;
            let inner = light[i.saturating_sub(shift)];
            let outer = light[(i + shift).min(count - 1)];
            json!({"around": around, "radius_r0": round3(r / plane.r0), "radius_px": round1(r),
                "strength": round1(profile[i]),
                "brighter": if inner > outer {"inside"} else {"outside"}})
        })
        .collect())
}

/// The fundamental among the strongest order's divisors: narrow repeated
/// shapes put nearly as much power in their harmonics.
fn fundamental(power: &[f64], strongest: usize) -> usize {
    (3..=strongest)
        .find(|&d| strongest.is_multiple_of(d) && power[d] >= 0.5 * power[strongest])
        .unwrap_or(strongest)
}

fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.;
    }
    let mid = values.len() / 2;
    *values.select_nth_unstable_by(mid, f64::total_cmp).1
}

/// Count a ring of spots of one colour around the best of the centres. The
/// angular spectrum of the similarity to the spot's colour, at the spot's
/// radius, gives the order. Each expected position is seen where the
/// similarity peaks; elsewhere the spot is hidden or absent.
fn spots(
    img: &Image,
    plane: &Plane,
    tables: &Tables,
    seed: V,
    tolerance: f64,
    centres: &[(String, V)],
) -> Result<Value> {
    let colour = img.colour_at(seed, 1).ok_or_else(|| {
        Error::precondition("the spot point lies outside the subject").with_target("spot_px")
    })?;
    let seed_rect = plane.rectified(seed);
    let mut found: Vec<(f64, Value)> = Vec::new();
    for (name, centre) in centres {
        let r = seed_rect.distance(*centre);
        if r < 0.03 * plane.r0 {
            continue;
        }
        let half = (0.02 * plane.r0).max(2.);
        let mut profile = vec![0f64; TURN];
        for i in 0..7 {
            let rr = r - half + 2. * half * f64::from(i) / 6.;
            for (j, p) in profile.iter_mut().enumerate() {
                let t = TAU * j as f64 / TURN as f64;
                if let Some(v) = img.sample(plane.image(polar(*centre, rr, t))) {
                    let d = difference(v, colour) / tolerance;
                    *p = p.max((-d * d).exp());
                }
            }
        }
        let mean = profile.iter().sum::<f64>() / TURN as f64;
        let centred: Vec<f64> = profile.iter().map(|x| x - mean).collect();
        let power: Vec<f64> = (0..=ORDERS)
            .map(|k| {
                if k == 0 {
                    return 0.;
                }
                let (re, im) = tables.coefficient(&centred, k);
                re * re + im * im
            })
            .collect();
        let strongest = (3..=ORDERS)
            .max_by(|&a, &b| power[a].total_cmp(&power[b]))
            .unwrap_or(3);
        let k = fundamental(&power, strongest);
        let ratio = power[k] / median(power[3..].to_vec()).max(1e-12);
        let (re, im) = tables.coefficient(&centred, k);
        let step = TAU / k as f64;
        let phase = ((-im.atan2(re)) / k as f64).rem_euclid(step);
        let reach = ((step / 4.) / TAU * TURN as f64) as i64;
        let peaks: Vec<(f64, f64)> = (0..k)
            .map(|i| {
                let j0 = ((phase + i as f64 * step) / TAU * TURN as f64).round() as i64;
                // A flat-topped stone used to be located at its leading
                // edge. Average the plateau in unwrapped coordinates.
                let at = |dj: i64| profile[(j0 + dj).rem_euclid(TURN as i64) as usize];
                let high = (-reach..=reach).map(at).fold(0., f64::max);
                let mut n = 0.;
                let mut sum = 0.;
                for dj in -reach..=reach {
                    if at(dj) == high {
                        n += 1.;
                        sum += dj as f64;
                    }
                }
                (
                    ((j0 as f64 + sum / n) * 360. / TURN as f64).rem_euclid(360.),
                    high,
                )
            })
            .collect();
        let mut strengths: Vec<f64> = peaks.iter().map(|p| p.1).collect();
        strengths.sort_by(|a, b| b.total_cmp(a));
        let reference = strengths[k / 4];
        // At least three distinct peaks must have support. With a zero
        // baseline the relative threshold alone accepts every empty sector.
        if reference <= 1e-6 || ratio < SIGNIFICANT || strengths[2] < 0.5 * reference {
            continue;
        }
        let seen: Vec<f64> = peaks
            .iter()
            .filter(|p| p.1 >= 0.5 * reference)
            .map(|p| round1(p.0))
            .collect();
        let missing: Vec<f64> = (0..k)
            .filter(|&i| peaks[i].1 < 0.5 * reference)
            .map(|i| round1((phase + i as f64 * step).to_degrees().rem_euclid(360.)))
            .collect();
        // Regularity: how far the seen peaks sit from their lattice positions.
        let deviations: Vec<f64> = (0..k)
            .filter(|&i| peaks[i].1 >= 0.5 * reference)
            .map(|i| {
                let d = (peaks[i].0.to_radians() - (phase + i as f64 * step)).rem_euclid(TAU);
                d.min(TAU - d).to_degrees()
            })
            .collect();
        let rms =
            (deviations.iter().map(|d| d * d).sum::<f64>() / deviations.len().max(1) as f64).sqrt();
        let step_deg = 360. / k as f64;
        // Strong and regular rings first; the seed spot must be one of them.
        let seed_angle = {
            let d = seed_rect - *centre;
            d.x.atan2(-d.y).rem_euclid(TAU)
        };
        let seed_on = (0..k).any(|i| {
            let d = (seed_angle - (phase + i as f64 * step)).rem_euclid(TAU);
            d.min(TAU - d) <= step / 4. && peaks[i].1 >= 0.5 * reference
        });
        let complete = seen.len() as f64 / k as f64;
        let score = if seed_on {
            ratio * complete * complete / (1. + 10. * rms / step_deg)
        } else {
            0.
        };
        found.push((score, json!({"around": name, "order": k, "power_ratio": round1(ratio),
            "strongest_order": strongest, "seen": seen.len(), "angles_deg": seen, "missing_deg": missing,
            "radius_r0": round3(r / plane.r0), "phase_deg": round1(phase.to_degrees()),
            "spacing_rms_deg": round1(rms), "includes_the_spot": seed_on,
            "status": if missing.is_empty() {"observed"} else {"observed; missing positions predicted by the spacing"}})));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(json!(found.into_iter().map(|f| f.1).collect::<Vec<_>>()))
}

fn circle(out: &mut [u8], w: u32, h: u32, centre: V, r: f64, colour: [u8; 4]) {
    let mut a = centre + V::new(r, 0.);
    for i in 1..=96 {
        let t = TAU * i as f64 / 96.;
        let b = centre + V::new(t.cos(), t.sin()) * r;
        line(out, w, h, a.to_array(), b.to_array(), colour);
        a = b;
    }
}

fn cross(out: &mut [u8], w: u32, h: u32, p: V, size: f64, colour: [u8; 4]) {
    line(
        out,
        w,
        h,
        (p - V::new(size, 0.)).to_array(),
        (p + V::new(size, 0.)).to_array(),
        colour,
    );
    line(
        out,
        w,
        h,
        (p - V::new(0., size)).to_array(),
        (p + V::new(0., size)).to_array(),
        colour,
    );
}

fn validate(view: &View, request: &Request) -> Result<()> {
    if view.role != Role::Fit {
        return Err(Error::precondition("measure a construction view only").with_target(&view.id));
    }
    if !(2.0..=60.0).contains(&request.tolerance) {
        return Err(Error::range("tolerance must be 2..60").with_target("tolerance"));
    }
    if !(128..=1024).contains(&request.max_px) {
        return Err(Error::range("max_px must be 128..1024").with_target("max_px"));
    }
    if request.centres_px.len() > 4 {
        return Err(Error::range("give at most 4 centres").with_target("centres_px"));
    }
    Ok(())
}

struct Seeds {
    seed: V,
    centres: Vec<V>,
    spot: Option<V>,
}

fn seeds(img: &Image, request: &Request) -> Result<Seeds> {
    let local = |p: [f64; 2], target: &str| -> Result<V> {
        let v = V::from(p) - img.origin;
        if img.contains(v) {
            Ok(v)
        } else {
            Err(Error::range("the point lies outside the view's window").with_target(target))
        }
    };
    let seed = local(request.seed_px, "seed_px")?;
    let centres_local: Vec<V> = request
        .centres_px
        .iter()
        .map(|&p| local(p, "centres_px"))
        .collect::<Result<_>>()?;
    let spot = request.spot_px.map(|p| local(p, "spot_px")).transpose()?;

    Ok(Seeds {
        seed,
        centres: centres_local,
        spot,
    })
}

struct ColourFit {
    plane: Plane,
    first: Fitted,
    second: Option<Fitted>,
    spread: Option<f64>,
    colour: [f32; 3],
}

fn fit_colour(img: &Image, seed: V, tolerance: f64, control: &Control) -> Result<ColourFit> {
    // 1. The seed's colour region and its boundary.
    let colour = img.colour_at(seed, 2).ok_or_else(|| {
        Error::precondition("the seed lies outside the subject").with_target("seed_px")
    })?;
    let (w, h) = (img.w, img.h);
    let region: Vec<bool> = (0..w * h)
        .map(|i| img.inside[i] && difference(img.lab[i], colour) < tolerance)
        .collect();
    let at = |x: i64, y: i64| {
        x >= 0
            && y >= 0
            && (x as usize) < w
            && (y as usize) < h
            && region[y as usize * w + x as usize]
    };
    let mut boundary = Vec::new();
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            if !at(x, y) || (at(x - 1, y) && at(x + 1, y) && at(x, y - 1) && at(x, y + 1)) {
                continue;
            }
            let v = |dx: i64, dy: i64| f64::from(u8::from(at(x + dx, y + dy)));
            let gx = v(1, -1) + 2. * v(1, 0) + v(1, 1) - v(-1, -1) - 2. * v(-1, 0) - v(-1, 1);
            let gy = v(-1, 1) + 2. * v(0, 1) + v(1, 1) - v(-1, -1) - 2. * v(0, -1) - v(1, -1);
            let n = V::new(gx, gy);
            if n.length() > 0. {
                boundary.push((V::new(x as f64 + 0.5, y as f64 + 0.5), n.normalize()));
            }
        }
    }
    if boundary.len() > 60_000 {
        let stride = boundary.len().div_ceil(60_000);
        boundary = boundary.into_iter().step_by(stride).collect();
    }
    if boundary.len() < 100 {
        return Err(Error::precondition(
            "the seed's colour region has too short a boundary: point at a ring with a distinct colour or raise the tolerance",
        )
        .with_target("seed_px"));
    }

    // 2. The ring's edges: the best ellipse through the seed's region, then
    // a concentric second edge of the same shape.
    control.step("fit the face's ellipse", 1, Some(5))?;
    let size = w.max(h) as f64;
    let small = w.min(h) as f64;
    let near_seed = |e: &Ellipse| {
        let rho = e.radial(seed);
        e.b >= 0.05 * small
            && e.a <= 0.75 * size
            && e.b / e.a >= 0.3
            && img.contains(e.c)
            && (0.7..=1.35).contains(&rho)
    };
    let mut draw = Draw(0x5EED_FACE);
    let everything = vec![true; boundary.len()];
    let first =
        ransac(&boundary, &everything, &near_seed, &mut draw, control)?.ok_or_else(|| {
            Error::precondition(
                "no ellipse fits the seed's colour region: point at a ring of the face",
            )
            .with_target("seed_px")
        })?;
    let rest: Vec<bool> = first.inliers.iter().map(|k| !k).collect();
    let e1 = first.e;
    let same_shape = |e: &Ellipse| {
        let dq = (e.b / e.a - e1.b / e1.a).abs();
        let dphi = (e.phi - e1.phi).rem_euclid(PI);
        let dphi = dphi.min(PI - dphi);
        near_seed(e)
            && e.c.distance(e1.c) <= 0.15 * e1.a
            && dq <= 0.05
            && (e1.b / e1.a > 0.95 || dphi <= 10f64.to_radians())
            && (e.a / e1.a - 1.).abs() > 0.015
    };
    let second = ransac(&boundary, &rest, &same_shape, &mut draw, control)?
        .filter(|f| f.coverage >= 0.3 && f.support >= 0.08);
    // The plane: both edges of the ring when their tilts agree within 3°,
    // weighted by support; the larger edge is the face's reference circle.
    let tilt_of = |e: &Ellipse| (e.b / e.a).min(1.).acos();
    let mut plane = Plane {
        c: e1.c,
        r0: e1.a,
        q: (e1.b / e1.a).min(1.),
        phi: e1.phi,
    };
    let mut spread = None;
    if let Some(s2) = &second {
        let e2 = s2.e;
        let d = (tilt_of(&e1) - tilt_of(&e2)).abs();
        spread = Some(d);
        let (w1, w2) = (first.support * first.coverage, s2.support * s2.coverage);
        if d <= 3f64.to_radians() {
            let t = (tilt_of(&e1) * w1 + tilt_of(&e2) * w2) / (w1 + w2);
            // Average the major axes' directions on the doubled circle.
            let dir = V::from_angle(2. * e1.phi) * w1 + V::from_angle(2. * e2.phi) * w2;
            plane = Plane {
                c: (e1.c * w1 + e2.c * w2) / (w1 + w2),
                r0: e1.a.max(e2.a),
                q: t.cos(),
                phi: dir.y.atan2(dir.x) / 2.,
            };
        } else if w2 > w1 {
            plane = Plane {
                c: e2.c,
                r0: e2.a,
                q: (e2.b / e2.a).min(1.),
                phi: e2.phi,
            };
        }
    }
    Ok(ColourFit {
        plane,
        first,
        second,
        spread,
        colour,
    })
}

/// The face's plane by the requested method, with the colour fit that starts
/// it and, for rings, the ring search's evidence.
fn fit_plane(
    img: &Image,
    seed: V,
    request: &Request,
    tolerance: f64,
    control: &Control,
) -> Result<(ColourFit, Option<rings::Sharp>)> {
    let mut colour = fit_colour(img, seed, tolerance, control)?;
    if request.plane == PlaneMethod::Colour {
        return Ok((colour, None));
    }
    control.step("sharpen the face's rings", 1, Some(5))?;
    let sharp = rings::fit(img, colour.plane, seed, control)?;
    if let Some(s) = &sharp {
        colour.plane = s.plane;
    }
    Ok((colour, sharp))
}

/// What the ring search found, for the report.
fn sharp_json(sharp: &rings::Sharp, r0: f64) -> Value {
    json!({"sharpness": round3(sharp.score), "start_sharpness": round3(sharp.start_score),
        "edge_points": sharp.points,
        "rings": sharp.rings.iter().map(|&(r, p, share)| json!({"radius_r0": round3(r / r0),
            "outside": if p > 0 {"brighter"} else {"darker"}, "share": round3(share)})).collect::<Vec<_>>()})
}

struct Measurements {
    ring_rows: Vec<Value>,
    repeats: Vec<Value>,
    centres: Vec<Value>,
    spots_json: Option<Value>,
    named: Vec<(String, V)>,
}

fn measure(
    img: &Image,
    plane: Plane,
    request: &Request,
    points: &Seeds,
    control: &Control,
) -> Result<Measurements> {
    let tilt = plane.tilt();
    let centres_local = &points.centres;
    let spot = points.spot;
    // 3. Rings, orders and refined centres in the rectified face.
    control.step("measure rings and repeats", 2, Some(5))?;
    let tables = Tables::new();
    let mut ring_rows = rings(img, &plane, V::ZERO, "face", control)?;
    let mut named: Vec<(String, V)> = vec![("face".into(), V::ZERO)];
    let repeats_json = |bands: &[Band], around: &str| -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        let mut i = 0;
        while i < bands.len() {
            let b = &bands[i];
            if b.ratio < SIGNIFICANT || b.order < 3 {
                i += 1;
                continue;
            }
            let mut j = i;
            let mut strongest = i;
            while j + 1 < bands.len()
                && bands[j + 1].order == b.order
                && bands[j + 1].ratio >= SIGNIFICANT
            {
                j += 1;
                if bands[j].ratio > bands[strongest].ratio {
                    strongest = j;
                }
            }
            let s = &bands[strongest];
            out.push(json!({"around": around, "order": b.order, "from_r0": round3(b.from), "to_r0": round3(bands[j].to),
                "power_ratio": round1(s.ratio), "share": round3(s.share), "phase_deg": round1(s.phase.to_degrees()),
                "strongest_order": s.strongest,
                "runner_up": {"order": s.second.0, "power_ratio": round1(s.second.1)}}));
            i = j + 1;
        }
        out.sort_by(|a, b| {
            b["power_ratio"]
                .as_f64()
                .unwrap_or(0.)
                .total_cmp(&a["power_ratio"].as_f64().unwrap_or(0.))
        });
        out.truncate(6);
        out
    };
    let face_bands = orders(img, &plane, &tables, V::ZERO, control)?;
    let mut repeats = repeats_json(&face_bands, "face");
    control.step("refine the centres", 3, Some(5))?;
    let minor = plane.minor();
    let across = V::new(-minor.y, minor.x);
    let mut centres = Vec::new();
    for (i, &p) in centres_local.iter().enumerate() {
        let name = format!("centre {}", i + 1);
        let start = plane.rectified(p);
        let (refined, targets) = refine(img, &plane, &tables, start, control)?;
        let bands = orders(img, &plane, &tables, refined, control)?;
        repeats.extend(repeats_json(&bands, &name));
        ring_rows.extend(rings(img, &plane, refined, &name, control)?);
        let offset = refined / plane.r0;
        let height = (!targets.is_empty() && tilt >= 6f64.to_radians())
            .then(|| offset.dot(minor) / tilt.tan());
        let image = plane.image(refined) + img.origin;
        centres.push(json!({"name": name, "given_px": request.centres_px[i],
            "refined_px": [round1(image.x), round1(image.y)],
            "offset_r0": {"along_tilt": round3(offset.dot(minor)), "across": round3(offset.dot(across))},
            "height_r0": height.map(round3),
            "orders_used": targets.iter().map(|t| t.2).collect::<Vec<_>>(),
            "status": if targets.is_empty() {"not refined: no repeat around this point"} else if height.is_none() {"refined, tilt too small for height"} else {"refined to the most symmetric point, height inferred from parallax"}}));
        named.push((name, refined));
    }

    // 4. Spots.
    control.step("group spots", 4, Some(5))?;
    let spots_json = spot
        .map(|s| spots(img, &plane, &tables, s, request.tolerance, &named))
        .transpose()?;

    Ok(Measurements {
        ring_rows,
        repeats,
        centres,
        spots_json,
        named,
    })
}

/// Measure one circular face of a view.
pub(crate) fn report(
    raster: &Raster,
    view: &View,
    request: &Request,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    validate(view, request)?;
    control.step("read the view", 0, Some(5))?;
    let img = Image::new(raster, view, control)?;
    let points = seeds(&img, request)?;
    let seed = points.seed;
    let (fit, sharp) = fit_plane(&img, seed, request, request.tolerance, control)?;
    let ColourFit {
        plane,
        first,
        second,
        spread,
        colour,
    } = fit;
    let Measurements {
        ring_rows,
        repeats,
        centres,
        spots_json,
        named,
    } = measure(&img, plane, request, &points, control)?;
    let minor = plane.minor();
    let w = img.w;
    let tilt = plane.tilt();
    let edge_json = |f: &Fitted| {
        json!({"centre_px": [round1(f.e.c.x + img.origin.x), round1(f.e.c.y + img.origin.y)],
            "axes_px": [round1(f.e.a), round1(f.e.b)], "major_axis_deg": round1(f.e.phi.to_degrees().rem_euclid(180.)),
            "rms_px": round3(f.rms), "coverage": round3(f.coverage), "support": round3(f.support)})
    };

    // 5. The sheet: the view with its fitted edges, then the rectified face.
    let height = request.max_px;
    let (mut left, lw, lh, scale) = reduce(raster, view.window_px, height);
    let k = scale;
    let draw_ellipse = |out: &mut Vec<u8>, e: &Ellipse, colour| {
        let mut a = e.at(0.) * k;
        for i in 1..=120 {
            let b = e.at(TAU * i as f64 / 120.) * k;
            line(out, lw, lh, a.to_array(), b.to_array(), colour);
            a = b;
        }
    };
    draw_ellipse(&mut left, &first.e, [255, 160, 20, 255]);
    if let Some(s) = &second {
        draw_ellipse(&mut left, &s.e, [255, 90, 200, 255]);
    }
    cross(&mut left, lw, lh, seed * k, 6., [255, 255, 255, 255]);
    let side = height;
    let half = REACH * plane.r0;
    let s = f64::from(side) / (2. * half);
    let mut right = vec![0u8; (side * side * 4) as usize];
    for y in 0..side {
        for x in 0..side {
            let rect = V::new(f64::from(x) + 0.5, f64::from(y) + 0.5) / s - V::splat(half);
            let p = plane.image(rect);
            let o = ((y * side + x) * 4) as usize;
            let colour = if img.contains(p) {
                img.rgba[p.y as usize * w + p.x as usize]
            } else {
                [24, 26, 32, 255]
            };
            right[o..o + 4].copy_from_slice(&colour);
        }
    }
    let to_panel = |v: V| (v + V::splat(half)) * s;
    for r in &ring_rows {
        let radius = r["radius_px"].as_f64().unwrap_or(0.);
        let around = r["around"].as_str().unwrap_or("face");
        let centre = named
            .iter()
            .find(|n| n.0 == around)
            .map_or(V::ZERO, |n| n.1);
        circle(
            &mut right,
            side,
            side,
            to_panel(centre),
            radius * s,
            [60, 230, 90, 255],
        );
    }
    cross(
        &mut right,
        side,
        side,
        to_panel(V::ZERO),
        8.,
        [255, 255, 255, 255],
    );
    for (_, c) in named.iter().skip(1) {
        cross(
            &mut right,
            side,
            side,
            to_panel(*c),
            8.,
            [255, 70, 230, 255],
        );
    }
    let best_spots = spots_json
        .as_ref()
        .and_then(|v| v.get(0))
        .filter(|sp| sp["order"].as_u64().is_some());
    if let Some(sp) = best_spots {
        let around = sp["around"].as_str().unwrap_or("face");
        let centre = named
            .iter()
            .find(|n| n.0 == around)
            .map_or(V::ZERO, |n| n.1);
        let r = sp["radius_r0"].as_f64().unwrap_or(0.) * plane.r0;
        let dot = (0.012 * plane.r0 * s).max(3.);
        for a in sp["angles_deg"].as_array().into_iter().flatten() {
            let t = a.as_f64().unwrap_or(0.).to_radians();
            circle(
                &mut right,
                side,
                side,
                to_panel(polar(centre, r, t)),
                dot + 2.,
                [255, 230, 40, 255],
            );
        }
        for a in sp["missing_deg"].as_array().into_iter().flatten() {
            let t = a.as_f64().unwrap_or(0.).to_radians();
            circle(
                &mut right,
                side,
                side,
                to_panel(polar(centre, r, t)),
                dot + 2.,
                [255, 60, 60, 255],
            );
        }
    }
    let (sw, sh) = (lw + side, lh.max(side));
    let mut sheet = vec![0u8; (sw * sh * 4) as usize];
    for y in 0..sh {
        for x in 0..sw {
            let o = ((y * sw + x) * 4) as usize;
            let px = if x < lw {
                (y < lh).then(|| &left[((y * lw + x) * 4) as usize..][..4])
            } else {
                (y < side).then(|| &right[((y * side + x - lw) * 4) as usize..][..4])
            };
            match px {
                Some(p) => sheet[o..o + 4].copy_from_slice(p),
                None => sheet[o..o + 4].copy_from_slice(&[16, 17, 22, 255]),
            }
        }
    }
    let data = json!({
        "view": view.id, "source": view.source, "role": view.role,
        "plane": {
            "centre_px": [round1(plane.c.x + img.origin.x), round1(plane.c.y + img.origin.y)],
            "radius_px": round1(plane.r0), "tilt_deg": round1(tilt.to_degrees()),
            "tilt_spread_deg": spread.map(|d| round1(d.to_degrees())),
            "minor_axis_deg": round1(minor.y.atan2(minor.x).to_degrees().rem_euclid(180.)),
            "edges": std::iter::once(&first).chain(second.as_ref()).map(edge_json).collect::<Vec<_>>(),
            "seed_lab": colour.map(|c| round1(f64::from(c))),
            "method": request.plane,
            "ring_search": sharp.as_ref().map(|s| sharp_json(s, plane.r0)),
            "status": match (request.plane, &sharp) {
                (PlaneMethod::Colour, _) => "observed: the boundary of the seed's colour region",
                (PlaneMethod::Rings, Some(_)) => "observed: the sharpest concentric luminance edges, started from the colour fit",
                (PlaneMethod::Rings, None) => "colour fit kept: too few radial edges for the ring search",
            }},
        "rings": ring_rows,
        "repeats": repeats,
        "centres": centres,
        "spots": spots_json,
        "image_px": [sw, sh],
        "note": "R0 is the face's radius, the fitted ellipse's semi-major axis. Angles run clockwise from up in the rectified face. Heights come from parallax under a parallel camera and share one unknown sign per face. Check the sheet: left, the fitted edges; right, the rectified face with rings, centres and spots."
    });
    control.step("measured", 5, Some(5))?;
    Ok((data, encode(&sheet, sw, sh)?))
}
