//! Geometric vision on one reference view: a foreground mask that leaves
//! out the backdrop, its gradients and soft shadows; the subject's outline
//! and holes as editable polygons in source pixels; and candidate mirror
//! axes. Everything is measured, nothing is stored: the agent approves an
//! outline by putting it on the view.
use crate::views::Raster;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;
use vre_core::{Error, Result};

/// Settings of `view_mask`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Largest difference between neighbouring backdrop pixels, per 8-bit
    /// channel, 1 to 64. Smooth gradients and soft shadows stay below it;
    /// the subject's edges rise above it. Default: from the noise along the
    /// window's border, 3 to 12. Raise it for a steep shadow; lower it if a
    /// light part of the subject leaks into the backdrop.
    #[serde(default)]
    #[schemars(range(min = 1, max = 64))]
    pub step: Option<u8>,
    /// Largest difference between a backdrop pixel and the window border's
    /// median colour, 1 to 255. Default 160.
    #[serde(default = "drift")]
    #[schemars(range(min = 1, max = 255))]
    pub drift: u8,
    /// Find holes: enclosed regions that match the backdrop of their row,
    /// such as a passage under an arch. Default true.
    #[serde(default = "yes")]
    pub holes: bool,
    /// Largest difference from the backdrop for a hole, 0 to 64. Default 12.
    #[serde(default = "hole_tolerance")]
    #[schemars(range(max = 64))]
    pub hole_tolerance: u8,
    /// Smallest foreground part and hole kept, in pixels. 1 to 100,000.
    /// Default 64.
    #[serde(default = "min_area")]
    #[schemars(range(min = 1, max = 100000))]
    pub min_area_px: u32,
    /// Largest distance in pixels between the traced outline and its
    /// simplified polygon, 0 to 8. Default 1.
    #[serde(default = "simplify")]
    #[schemars(range(min = 0.0, max = 8.0))]
    pub simplify_px: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            step: None,
            drift: drift(),
            holes: true,
            hole_tolerance: hole_tolerance(),
            min_area_px: min_area(),
            simplify_px: simplify(),
        }
    }
}

fn drift() -> u8 {
    160
}
fn yes() -> bool {
    true
}
fn hole_tolerance() -> u8 {
    12
}
fn min_area() -> u32 {
    64
}
fn simplify() -> f64 {
    1.0
}

/// Closed loops of points in pixels.
pub type Loops = Vec<Vec<[f64; 2]>>;

/// Most polygon points a report returns; a finer outline is simplified
/// further until it fits.
const MAX_POINTS: usize = 2048;

/// A window's pixels classified as subject or backdrop.
#[derive(Debug)]
pub struct Segmentation {
    pub width: u32,
    pub height: u32,
    /// The subject, holes excluded.
    pub inside: Vec<bool>,
    /// Enclosed pixels that match the backdrop.
    pub hole: Vec<bool>,
    pub border_rgb: [u8; 3],
    /// The step used, chosen or derived from the border.
    pub step: u8,
    /// Backdrop pixels darker than the border by more than the step: soft
    /// shadows and gradients kept out of the subject.
    pub shaded_backdrop_px: u64,
    pub specks_removed: u64,
}

fn differs(a: [u8; 4], b: [u8; 4], limit: u8) -> bool {
    (0..3).any(|c| a[c].abs_diff(b[c]) > limit)
}

fn luma(p: [u8; 3]) -> u32 {
    (299 * u32::from(p[0]) + 587 * u32::from(p[1]) + 114 * u32::from(p[2])) / 1000
}

/// Classify the pixels of `window` on `raster`.
pub fn segment(raster: &Raster, window: [u32; 4], s: &Settings) -> Result<Segmentation> {
    if s.step.is_some_and(|v| !(1..=64).contains(&v)) || s.drift == 0 || s.hole_tolerance > 64 {
        return Err(Error::range(
            "step must be 1 to 64, drift 1 to 255 and hole_tolerance 0 to 64",
        ));
    }
    if !(1..=100_000).contains(&s.min_area_px) {
        return Err(Error::range("min_area_px must be 1 to 100,000").with_target("min_area_px"));
    }
    if !(0.0..=8.0).contains(&s.simplify_px) {
        return Err(Error::range("simplify_px must be 0 to 8").with_target("simplify_px"));
    }
    let [l, t, r, b] = window;
    let (w, h) = (r - l, b - t);
    let n = (w * h) as usize;
    let px = |x: u32, y: u32| raster.rgba[((t + y) * raster.width + l + x) as usize];
    let transparent = |p: [u8; 4]| p[3] < 128;
    let mut border = Vec::new();
    for x in 0..w {
        border.push(px(x, 0));
        border.push(px(x, h - 1));
    }
    for y in 0..h {
        border.push(px(0, y));
        border.push(px(w - 1, y));
    }
    let median = |c: usize| {
        let mut v: Vec<u8> = border.iter().map(|p| p[c]).collect();
        v.sort_unstable();
        v[v.len() / 2]
    };
    let reference = [median(0), median(1), median(2), 255];
    // The backdrop's own roughness: the 90th percentile of the differences
    // between neighbours along the border, which a shadow crossing the
    // border does not dominate.
    let step = s.step.unwrap_or_else(|| {
        let mut diffs: Vec<u8> = border
            .windows(2)
            .map(|pair| {
                (0..3)
                    .map(|c| pair[0][c].abs_diff(pair[1][c]))
                    .max()
                    .unwrap_or(0)
            })
            .collect();
        diffs.sort_unstable();
        let p90 = diffs.get(diffs.len() * 9 / 10).copied().unwrap_or(0);
        (p90 + 2).clamp(3, 12)
    });

    // The backdrop: everything the border reaches through small steps.
    let mut backdrop = vec![false; n];
    let mut queue = VecDeque::new();
    let seed = |x: u32, y: u32, backdrop: &mut Vec<bool>, queue: &mut VecDeque<(u32, u32)>| {
        let i = (y * w + x) as usize;
        let p = px(x, y);
        if !backdrop[i] && (transparent(p) || !differs(p, reference, s.drift)) {
            backdrop[i] = true;
            queue.push_back((x, y));
        }
    };
    for x in 0..w {
        seed(x, 0, &mut backdrop, &mut queue);
        seed(x, h - 1, &mut backdrop, &mut queue);
    }
    for y in 0..h {
        seed(0, y, &mut backdrop, &mut queue);
        seed(w - 1, y, &mut backdrop, &mut queue);
    }
    let grow =
        |backdrop: &mut Vec<bool>, queue: &mut VecDeque<(u32, u32)>, limit: [u8; 4], within: u8| {
            while let Some((x, y)) = queue.pop_front() {
                let p = px(x, y);
                let neighbours = [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ];
                for (nx, ny) in neighbours {
                    if nx >= w || ny >= h {
                        continue;
                    }
                    let i = (ny * w + nx) as usize;
                    if backdrop[i] {
                        continue;
                    }
                    let q = px(nx, ny);
                    let smooth = transparent(q) && transparent(p)
                        || (!differs(q, p, step) && !differs(q, limit, within));
                    if smooth {
                        backdrop[i] = true;
                        queue.push_back((nx, ny));
                    }
                }
            }
        };
    grow(&mut backdrop, &mut queue, reference, s.drift);

    // Holes: enclosed regions that match a smooth model of the backdrop at
    // their own place, such as a passage showing a radial gradient.
    let mut hole = vec![false; n];
    if s.holes {
        // Fit the clean backdrop: shadows darker than the border are left
        // out, then pixels far from a first fit.
        let border_luma = luma([reference[0], reference[1], reference[2]]);
        let clean = |x: u32, y: u32| {
            let p = px(x, y);
            let lit = luma([p[0], p[1], p[2]]) + u32::from(step) >= border_luma;
            (backdrop[(y * w + x) as usize] && lit).then_some(p)
        };
        let first = Backdrop::fit(w, h, clean);
        let limit = 2. * f64::from(s.hole_tolerance.max(4));
        let model = Backdrop::fit(w, h, |x, y| {
            clean(x, y).filter(|p| {
                let m = first.at(x, y);
                (0..3).all(|c| (f64::from(p[c]) - m[c]).abs() <= limit)
            })
        });
        let near = |x: u32, y: u32| {
            let p = px(x, y);
            let m = model.at(x, y);
            (0..3).all(|c| (f64::from(p[c]) - m[c]).abs() <= f64::from(s.hole_tolerance))
        };
        let mut seen = backdrop.clone();
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if seen[i] || !near(x, y) {
                    continue;
                }
                // Grow one candidate region and keep it if it is large enough.
                let mut region = vec![(x, y)];
                seen[i] = true;
                let mut k = 0;
                while k < region.len() {
                    let (cx, cy) = region[k];
                    k += 1;
                    let p = px(cx, cy);
                    for (nx, ny) in [
                        (cx.wrapping_sub(1), cy),
                        (cx + 1, cy),
                        (cx, cy.wrapping_sub(1)),
                        (cx, cy + 1),
                    ] {
                        if nx >= w || ny >= h {
                            continue;
                        }
                        let j = (ny * w + nx) as usize;
                        // A hole shows the backdrop itself: every pixel stays
                        // within the hole tolerance of the model.
                        if !seen[j] && !differs(px(nx, ny), p, step) && near(nx, ny) {
                            seen[j] = true;
                            region.push((nx, ny));
                        }
                    }
                }
                // A hole must also be large next to the window:
                // highlights on the subject are small.
                let large = (region.len() as u64) * 200 >= u64::from(w * h);
                if large && region.len() as u64 >= u64::from(s.min_area_px) {
                    for (hx, hy) in region {
                        hole[(hy * w + hx) as usize] = true;
                    }
                }
            }
        }
    }

    // The subject, without specks.
    let mut inside: Vec<bool> = (0..n).map(|i| !backdrop[i] && !hole[i]).collect();
    let mut label = vec![0u32; n];
    let mut specks = 0u64;
    let mut next = 0u32;
    for start in 0..n {
        if !inside[start] || label[start] != 0 {
            continue;
        }
        next += 1;
        let mut members = vec![start];
        label[start] = next;
        let mut k = 0;
        while k < members.len() {
            let i = members[k];
            k += 1;
            let (x, y) = ((i as u32) % w, (i as u32) / w);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
                    if nx < 0 || ny < 0 || nx >= i64::from(w) || ny >= i64::from(h) {
                        continue;
                    }
                    let j = (ny as u32 * w + nx as u32) as usize;
                    if inside[j] && label[j] == 0 {
                        label[j] = next;
                        members.push(j);
                    }
                }
            }
        }
        if (members.len() as u64) < u64::from(s.min_area_px) {
            specks += members.len() as u64;
            for i in members {
                inside[i] = false;
            }
        }
    }
    let border_luma = luma([reference[0], reference[1], reference[2]]);
    let shaded = (0..n)
        .filter(|&i| backdrop[i])
        .filter(|&i| {
            let p = px((i as u32) % w, (i as u32) / w);
            luma([p[0], p[1], p[2]]) + u32::from(step) < border_luma
        })
        .count() as u64;
    Ok(Segmentation {
        width: w,
        height: h,
        inside,
        hole,
        border_rgb: [reference[0], reference[1], reference[2]],
        step,
        shaded_backdrop_px: shaded,
        specks_removed: specks,
    })
}

/// A smooth backdrop: per channel, a polynomial of degree 4 in the
/// window's normalized coordinates, fitted by least squares to the pixels
/// the border reached. Uniform sheets, linear and radial gradients fit it.
struct Backdrop {
    coefficients: [[f64; TERMS]; 3],
    size: [f64; 2],
}

const TERMS: usize = 15;

fn terms(u: f64, v: f64) -> [f64; TERMS] {
    let mut out = [0.; TERMS];
    let mut k = 0;
    for degree in 0..=4 {
        for i in 0..=degree {
            out[k] = u.powi(i) * v.powi(degree - i);
            k += 1;
        }
    }
    out
}

impl Backdrop {
    fn fit(w: u32, h: u32, sample: impl Fn(u32, u32) -> Option<[u8; 4]>) -> Self {
        let size = [f64::from(w), f64::from(h)];
        let mut normal = [[0.; TERMS]; TERMS];
        let mut rhs = [[0.; 3]; TERMS];
        let stride = (w.max(h) / 256).max(1);
        let mut count = 0;
        for y in (0..h).step_by(stride as usize) {
            for x in (0..w).step_by(stride as usize) {
                let Some(p) = sample(x, y) else { continue };
                let t = terms(
                    2. * f64::from(x) / size[0] - 1.,
                    2. * f64::from(y) / size[1] - 1.,
                );
                for i in 0..TERMS {
                    for j in 0..TERMS {
                        normal[i][j] += t[i] * t[j];
                    }
                    for c in 0..3 {
                        rhs[i][c] += t[i] * f64::from(p[c]);
                    }
                }
                count += 1;
            }
        }
        // A light ridge keeps the system solvable with few samples.
        for (i, row) in normal.iter_mut().enumerate() {
            row[i] += 1e-6 * f64::from(count.max(1));
        }
        let mut coefficients = [[0.; TERMS]; 3];
        for c in 0..3 {
            let mut a = normal;
            let mut b: [f64; TERMS] = std::array::from_fn(|i| rhs[i][c]);
            for col in 0..TERMS {
                let pivot = (col..TERMS)
                    .max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))
                    .unwrap_or(col);
                a.swap(col, pivot);
                b.swap(col, pivot);
                if a[col][col].abs() < 1e-12 {
                    continue;
                }
                let pivot_row = a[col];
                for row in col + 1..TERMS {
                    let f = a[row][col] / pivot_row[col];
                    for (value, &above) in a[row].iter_mut().zip(&pivot_row).skip(col) {
                        *value -= f * above;
                    }
                    b[row] -= f * b[col];
                }
            }
            for row in (0..TERMS).rev() {
                let tail: f64 = (row + 1..TERMS)
                    .map(|k| a[row][k] * coefficients[c][k])
                    .sum();
                coefficients[c][row] = if a[row][row].abs() < 1e-12 {
                    0.
                } else {
                    (b[row] - tail) / a[row][row]
                };
            }
        }
        Self { coefficients, size }
    }

    fn at(&self, x: u32, y: u32) -> [f64; 3] {
        let t = terms(
            2. * f64::from(x) / self.size[0] - 1.,
            2. * f64::from(y) / self.size[1] - 1.,
        );
        std::array::from_fn(|c| (0..TERMS).map(|k| self.coefficients[c][k] * t[k]).sum())
    }
}

/// Closed outlines on the pixel-corner lattice, in window coordinates:
/// the subject's outer loops, then its holes, each simplified within
/// `epsilon` pixels.
pub fn outlines(seg: &Segmentation, epsilon: f64) -> (Loops, Loops) {
    let (w, h) = (seg.width, seg.height);
    let fg = |x: i64, y: i64| {
        x >= 0
            && y >= 0
            && x < i64::from(w)
            && y < i64::from(h)
            && seg.inside[(y as u32 * w + x as u32) as usize]
    };
    // Directions in screen order: right, down, left, up. Each edge keeps
    // the subject on its right.
    const STEPS: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let stride = i64::from(w) + 1;
    let mut out = vec![0u8; ((w + 1) * (h + 1)) as usize];
    for y in 0..i64::from(h) {
        for x in 0..i64::from(w) {
            if !fg(x, y) {
                continue;
            }
            let vertex = |vx: i64, vy: i64| (vy * stride + vx) as usize;
            if !fg(x, y - 1) {
                out[vertex(x, y)] |= 1;
            }
            if !fg(x + 1, y) {
                out[vertex(x + 1, y)] |= 2;
            }
            if !fg(x, y + 1) {
                out[vertex(x + 1, y + 1)] |= 4;
            }
            if !fg(x - 1, y) {
                out[vertex(x, y + 1)] |= 8;
            }
        }
    }
    let original = out.clone();
    // At a vertex with two edges, turn right: diagonal neighbours stay apart.
    let choose = |bits: u8, incoming: usize| -> Option<usize> {
        [(incoming + 1) % 4, incoming, (incoming + 3) % 4]
            .into_iter()
            .find(|&d| bits & (1 << d) != 0)
    };
    let (mut outer, mut holes) = (Vec::new(), Vec::new());
    for start in 0..out.len() {
        while out[start] != 0 {
            let first = out[start].trailing_zeros() as usize;
            let mut points = Vec::new();
            let (mut v, mut d) = (start, first);
            loop {
                out[v] &= !(1 << d);
                let (vx, vy) = ((v as i64) % stride, (v as i64) / stride);
                points.push([vx as f64, vy as f64]);
                let (nx, ny) = (vx + STEPS[d].0, vy + STEPS[d].1);
                let next = (ny * stride + nx) as usize;
                if next == start && choose(original[next], d) == Some(first) {
                    break;
                }
                match choose(out[next], d) {
                    Some(nd) => {
                        v = next;
                        d = nd;
                    }
                    None => break,
                }
            }
            let area = signed_area(&points);
            let simplified = simplify_loop(&corners(&points), epsilon);
            if simplified.len() >= 3 {
                if area > 0. {
                    outer.push(simplified);
                } else {
                    holes.push(simplified);
                }
            }
        }
    }
    (outer, holes)
}

fn signed_area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.
}

/// Drop points where the outline keeps its direction.
fn corners(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let n = points.len();
    (0..n)
        .filter(|&i| {
            let (a, b, c) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
            (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) != 0.
        })
        .map(|i| points[i])
        .collect()
}

fn distance_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    if len2 == 0. {
        return ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt();
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0., 1.);
    ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
}

fn douglas_peucker(points: &[[f64; 2]], epsilon: f64, keep: &mut Vec<[f64; 2]>) {
    let (a, b) = (points[0], points[points.len() - 1]);
    let (mut far, mut index) = (0., 0);
    for (i, &p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let d = distance_to_segment(p, a, b);
        if d > far {
            far = d;
            index = i;
        }
    }
    if far > epsilon {
        douglas_peucker(&points[..=index], epsilon, keep);
        douglas_peucker(&points[index..], epsilon, keep);
    } else {
        keep.push(a);
    }
}

/// Simplify a closed loop: split it at the point farthest from its first
/// point and simplify both halves.
fn simplify_loop(points: &[[f64; 2]], epsilon: f64) -> Vec<[f64; 2]> {
    if points.len() <= 3 || epsilon <= 0. {
        return points.to_vec();
    }
    let first = points[0];
    let far = (1..points.len())
        .max_by(|&i, &j| {
            let d =
                |k: usize| (points[k][0] - first[0]).powi(2) + (points[k][1] - first[1]).powi(2);
            d(i).total_cmp(&d(j))
        })
        .unwrap_or(1);
    let mut ring: Vec<[f64; 2]> = points.to_vec();
    ring.push(first);
    let mut keep = Vec::new();
    douglas_peucker(&ring[..=far], epsilon, &mut keep);
    douglas_peucker(&ring[far..], epsilon, &mut keep);
    keep
}

/// The mirror axis that best maps the subject onto itself: a position in
/// window pixels and the intersection over union of subject and image.
pub fn mirror(seg: &Segmentation, vertical: bool) -> Option<(f64, f64)> {
    let (w, h) = (seg.width as i64, seg.height as i64);
    let (len, across) = if vertical { (w, h) } else { (h, w) };
    let at = |u: i64, v: i64| {
        let (x, y) = if vertical { (u, v) } else { (v, u) };
        seg.inside[(y * w + x) as usize]
    };
    let mut lo = len;
    let mut hi = -1;
    let mut area = 0u64;
    for v in 0..across {
        for u in 0..len {
            if at(u, v) {
                lo = lo.min(u);
                hi = hi.max(u);
                area += 1;
            }
        }
    }
    if area == 0 {
        return None;
    }
    // Axes through the middle fifth of the subject, at half-pixel steps:
    // pixel u maps to sum - 1 - u.
    let centre = lo + hi + 1;
    let reach = ((hi - lo + 1) / 5).max(2);
    let mut best: Option<(f64, f64)> = None;
    for sum in (centre - reach)..=(centre + reach) {
        let mut both = 0u64;
        for v in 0..across {
            for u in lo..=hi {
                let m = sum - 1 - u;
                if at(u, v) && m >= 0 && m < len && at(m, v) {
                    both += 1;
                }
            }
        }
        let iou = both as f64 / (2 * area - both) as f64;
        if best.is_none_or(|(_, b)| iou > b) {
            best = Some((sum as f64 / 2., iou));
        }
    }
    best
}

/// Report the segmentation of `window`, with outlines and mirror axes in
/// source pixels.
pub fn report(
    raster: &Raster,
    window: [u32; 4],
    s: &Settings,
) -> Result<(Value, Segmentation, Loops, Loops)> {
    let seg = segment(raster, window, s)?;
    let mut epsilon = s.simplify_px;
    let (mut outer, mut holes) = outlines(&seg, epsilon);
    while outer.iter().chain(&holes).map(Vec::len).sum::<usize>() > MAX_POINTS {
        epsilon = (epsilon * 1.5).max(0.5);
        (outer, holes) = outlines(&seg, epsilon);
    }
    let shift = |loops: &mut Loops| {
        for points in loops.iter_mut() {
            for p in points.iter_mut() {
                *p = [p[0] + f64::from(window[0]), p[1] + f64::from(window[1])];
            }
        }
    };
    let (mut outer_src, mut holes_src) = (outer.clone(), holes.clone());
    shift(&mut outer_src);
    shift(&mut holes_src);
    let area = seg.inside.iter().filter(|&&i| i).count() as u64;
    let hole_px = seg.hole.iter().filter(|&&i| i).count() as u64;
    let (mut lo, mut hi) = ([u32::MAX; 2], [0u32; 2]);
    for (i, _) in seg.inside.iter().enumerate().filter(|(_, i)| **i) {
        let (x, y) = (i as u32 % seg.width, i as u32 / seg.width);
        lo = [lo[0].min(x), lo[1].min(y)];
        hi = [hi[0].max(x + 1), hi[1].max(y + 1)];
    }
    let axis = |vertical: bool| {
        mirror(&seg, vertical).map(|(at, iou)| {
            let origin = f64::from(if vertical { window[0] } else { window[1] });
            json!({"at_px": at + origin, "iou": iou})
        })
    };
    let data = json!({
        "window_px": window,
        "backdrop": {"border_rgb": seg.border_rgb, "step": seg.step, "shaded_px": seg.shaded_backdrop_px},
        "mask": {
            "area_px": area,
            "share": area as f64 / f64::from(seg.width * seg.height),
            "bounds_px": (area > 0).then(|| [lo[0] + window[0], lo[1] + window[1], hi[0] + window[0], hi[1] + window[1]]),
            "parts": outer_src.len(), "holes": holes_src.len(), "hole_px": hole_px,
            "specks_removed_px": seg.specks_removed,
        },
        "silhouette": {"outer": outer_src, "holes": holes_src},
        "simplify_px": epsilon,
        "symmetry": {"vertical": axis(true), "horizontal": axis(false)},
    });
    Ok((data, seg, outer, holes))
}

#[cfg(test)]
mod tests;
