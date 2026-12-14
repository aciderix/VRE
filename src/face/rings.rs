//! A face's plane from the sharpness of its concentric rings, independent of
//! the colour threshold that only starts the search.
//!
//! Luminance edges inside the subject whose normals point along the radius
//! are histogrammed by rectified radius, one histogram per polarity. Under the
//! right axis ratio, direction and centre, every circle of the face falls at
//! one radius, so the histograms are most concentrated. A coarse-to-fine grid
//! search starts from the colour fit. Raised rings keep their own centres and
//! do not sharpen with the face's; the coplanar rings decide.
use super::{Image, Plane};
use crate::features::edges::Field;
use crate::views::Raster;
use glam::DVec2 as V;
use std::f64::consts::FRAC_PI_2;
use vre_core::{Control, ErrorCode, Result};

/// Edge points the search keeps, to bound its cost.
const MAX_POINTS: usize = 20_000;
/// Smallest |cos| between an edge normal and the radius.
const RADIAL: f64 = 0.97;
/// Histogram bin, in rectified pixels.
const BIN: f64 = 0.5;
/// Radii searched, in units of the face's radius: the outer face, where
/// rings lie on the face itself rather than on raised central parts.
const INNER: f64 = 0.45;
// The outline itself is left out: a tilted case shows its side there.
const OUTER: f64 = 0.97;

/// The fitted plane and its evidence.
pub(super) struct Sharp {
    pub plane: Plane,
    pub score: f64,
    pub start_score: f64,
    pub points: usize,
    /// The strongest rings: radius in rectified pixels, +1 when the outside
    /// is brighter, and the share of radial edges in that bin.
    pub rings: Vec<(f64, i8, f64)>,
}

/// The face's radius in the start plane: the median rectified distance of the
/// subject's outline from the start centre. The radial band scales with it,
/// so it does not depend on which ring the colour seed happened to pick.
fn face_radius(img: &Image, start: &Plane) -> f64 {
    let inside = |x: usize, y: usize| img.inside[y * img.w + x];
    let mut radii = Vec::new();
    for y in 1..img.h.saturating_sub(1) {
        for x in 1..img.w.saturating_sub(1) {
            if inside(x, y)
                && !(inside(x - 1, y) && inside(x + 1, y) && inside(x, y - 1) && inside(x, y + 1))
            {
                radii.push(
                    start
                        .rectified(V::new(x as f64 + 0.5, y as f64 + 0.5))
                        .length(),
                );
            }
        }
    }
    if radii.is_empty() {
        return start.r0;
    }
    let mid = radii.len() / 2;
    *radii.select_nth_unstable_by(mid, f64::total_cmp).1
}

/// Edge points inside the subject near the starting face, with normals.
fn edges(img: &Image, start: &Plane, reach: f64, control: &Control) -> Result<Vec<(V, V)>> {
    let raster = Raster {
        width: img.w as u32,
        height: img.h as u32,
        rgba: img.rgba.clone(),
    };
    let window = [0, 0, img.w as u32, img.h as u32];
    let mut field = None;
    for contrast in [14u8, 28, 48] {
        match Field::new(&raster, window, contrast, control) {
            Ok(f) => {
                field = Some(f);
                break;
            }
            Err(e) if e.code == ErrorCode::LimitExceeded => continue,
            Err(e) => return Err(e),
        }
    }
    let Some(field) = field else {
        return Ok(Vec::new());
    };
    let mut kept: Vec<(V, V)> = field
        .points
        .iter()
        .filter(|e| {
            let (x, y) = (e.p.x as usize, e.p.y as usize);
            x < img.w
                && y < img.h
                && img.inside[y * img.w + x]
                && start.rectified(e.p).length() < reach
        })
        .map(|e| (e.p, e.normal))
        .collect();
    if kept.len() > MAX_POINTS {
        let stride = kept.len().div_ceil(MAX_POINTS);
        kept = kept.into_iter().step_by(stride).collect();
    }
    Ok(kept)
}

/// How strongly the radial edges gather on circles.
fn score(points: &[(V, V)], plane: &Plane, r0: f64, hist: &mut [Vec<u32>; 2]) -> f64 {
    let (u, m) = (plane.minor(), plane.major());
    let bins = hist[0].len();
    for h in hist.iter_mut() {
        h.iter_mut().for_each(|b| *b = 0);
    }
    let (lo, hi) = (INNER * r0, OUTER * r0);
    let mut total = 0u64;
    for &(p, n) in points {
        let d = p - plane.c;
        let (a, b) = (d.dot(u), d.dot(m));
        let (x, y) = (a / plane.q, b);
        let r = x.hypot(y);
        if r <= lo || r >= hi {
            continue;
        }
        let (na, nb) = (n.dot(u) * plane.q, n.dot(m));
        let dot = (na * x + nb * y) / (na.hypot(nb) * r + 1e-12);
        if dot.abs() < RADIAL {
            continue;
        }
        let bin = (((r - lo) / BIN) as usize).min(bins - 1);
        hist[usize::from(dot < 0.)][bin] += 1;
        total += 1;
    }
    if total == 0 {
        return 0.;
    }
    let squares: f64 = hist
        .iter()
        .flatten()
        .map(|&c| f64::from(c) * f64::from(c))
        .sum();
    // The mean number of edges sharing a point's bin. It grows with both the
    // concentration and the number of radial edges, so a plane that keeps a
    // few edges in the band cannot win by discarding the rest.
    squares / total as f64
}

/// The point where the rectified edge normals cross, by reweighted least
/// squares. Each normal is a line through its edge; normals of concentric
/// circles meet at the centre, others are down-weighted as the scale shrinks.
/// Returns the centre in image pixels for the shape of `plane`.
fn centre(points: &[(V, V)], plane: &Plane, r0: f64) -> V {
    let (u, m) = (plane.minor(), plane.major());
    // Rectified positions and unit normals about the plane's current centre.
    let rect: Vec<(V, V)> = points
        .iter()
        .map(|&(p, n)| {
            let d = p - plane.c;
            let x = V::new(d.dot(u) / plane.q, d.dot(m));
            let normal = V::new(n.dot(u) * plane.q, n.dot(m)).normalize_or_zero();
            (x, normal)
        })
        .collect();
    let mut c = V::ZERO;
    for sigma in [0.08, 0.04, 0.02, 0.01] {
        let s2 = (sigma * r0) * (sigma * r0);
        let (mut a, mut b, mut d, mut rx, mut ry) = (0., 0., 0., 0., 0.);
        for &(x, n) in &rect {
            let r = (x - c).length();
            if r <= INNER * r0 || r >= OUTER * r0 {
                continue;
            }
            // Distance from the centre to the normal's line.
            let t = V::new(-n.y, n.x);
            let off = (c - x).dot(t);
            let w = 1. / (1. + off * off / s2);
            // Minimise Σ w ((c − x)·t)²: (Σ w t tᵀ) c = Σ w t tᵀ x.
            a += w * t.x * t.x;
            b += w * t.x * t.y;
            d += w * t.y * t.y;
            let tx = t.dot(x);
            rx += w * t.x * tx;
            ry += w * t.y * tx;
        }
        let det = a * d - b * b;
        if det.abs() < 1e-9 {
            break;
        }
        c = V::new((d * rx - b * ry) / det, (a * ry - b * rx) / det);
    }
    // Back to image pixels: undo the stretch along the minor axis.
    plane.c + u * (c.x * plane.q) + m * c.y
}

/// Search the axis ratio, the minor axis's direction and the centre that make
/// the face's rings sharpest, starting from `start`.
pub(super) fn fit(img: &Image, start: Plane, seed: V, control: &Control) -> Result<Option<Sharp>> {
    // The band's unit: the face's own radius, never less than the seeded ring.
    let r0 = face_radius(img, &start).max(start.r0);
    let points = edges(img, &start, 1.1 * r0, control)?;
    if points.len() < 200 {
        return Ok(None);
    }
    let bins = (((OUTER - INNER) * r0) / BIN).ceil() as usize + 1;
    let mut hist = [vec![0u32; bins], vec![0u32; bins]];
    let start_score = score(&points, &start, r0, &mut hist);
    let tilt0 = start.tilt();
    // The minor axis's direction, which `Plane::minor` orients to the right.
    let angle0 = {
        let m = start.minor();
        m.y.atan2(m.x)
    };
    let make = |tilt: f64, angle: f64, c: V| Plane {
        c,
        r0: start.r0,
        q: tilt.cos().clamp(1e-3, 1.),
        // `phi` turns the major axis, a quarter turn from the minor one.
        phi: angle - std::f64::consts::FRAC_PI_2,
    };
    let mut best = (start_score, tilt0, angle0, start.c);
    // For each candidate shape the centre is computed, not searched: the edge
    // normals of concentric circles all cross at their centre. Searching the
    // centre and the shape together trades a wrong centre for a wrong tilt.
    // The first round covers every tilt up to 65° and every direction, so the
    // answer does not depend on the colour fit's shape; the centres still
    // start from its centre.
    let rounds = [(32.5f64, 1.5f64, 90f64, 3f64), (2., 0.1, 4., 0.2)];
    for (round, (span_t, step_t, span_a, step_a)) in rounds.into_iter().enumerate() {
        let (_, t_mid, a_mid, c_mid) = best;
        let (t_mid, a_mid, c_mid) = if round == 0 {
            (32.5f64.to_radians(), FRAC_PI_2, start.c)
        } else {
            (t_mid, a_mid, c_mid)
        };
        let nt = (span_t / step_t).round() as i64;
        let na = (span_a / step_a).round() as i64;
        for it in -nt..=nt {
            control.check()?;
            let tilt = t_mid + (it as f64 * step_t).to_radians();
            if !(0.0..=65f64.to_radians()).contains(&tilt) {
                continue;
            }
            for ia in -na..=na {
                let angle = a_mid + (ia as f64 * step_a).to_radians();
                let shape = make(tilt, angle, c_mid);
                let c = centre(&points, &shape, r0);
                let s = score(&points, &make(tilt, angle, c), r0, &mut hist);
                if s > best.0 {
                    best = (s, tilt, angle, c);
                }
            }
        }
    }
    // Then refine centre and shape together near that answer, where the
    // sharpness itself is the better guide than the crossing point.
    let local = [
        (0.03f64, 0.0025f64, 3f64, 0.25f64, 6f64, 0.5f64),
        (0.03, 0.0025, 3., 0.25, 6., 0.5),
        (0.006, 0.001, 0.6, 0.05, 1.2, 0.1),
    ];
    for (span_c, step_c, span_t, step_t, span_a, step_a) in local {
        control.check()?;
        let (_, tilt, angle, c_mid) = best;
        let nc = (span_c / step_c).round() as i64;
        for ix in -nc..=nc {
            for iy in -nc..=nc {
                let c = c_mid + V::new(ix as f64, iy as f64) * step_c * r0;
                let s = score(&points, &make(tilt, angle, c), r0, &mut hist);
                if s > best.0 {
                    best = (s, tilt, angle, c);
                }
            }
        }
        let (_, t_mid, a_mid, c) = best;
        let nt = (span_t / step_t).round() as i64;
        let na = (span_a / step_a).round() as i64;
        for it in -nt..=nt {
            let tilt = t_mid + (it as f64 * step_t).to_radians();
            if !(0.0..=65f64.to_radians()).contains(&tilt) {
                continue;
            }
            for ia in -na..=na {
                let angle = a_mid + (ia as f64 * step_a).to_radians();
                let s = score(&points, &make(tilt, angle, c), r0, &mut hist);
                if s > best.0 {
                    best = (s, tilt, angle, c);
                }
            }
        }
    }
    let (s, tilt, angle, c) = best;
    let mut plane = make(tilt, angle, c);
    score(&points, &plane, r0, &mut hist);
    // The strongest bins, merged within two pixels.
    let total: u32 = hist.iter().flatten().sum();
    let mut peaks: Vec<(f64, i8, f64)> = Vec::new();
    let mut order: Vec<(u32, usize, usize)> = (0..2)
        .flat_map(|p| hist[p].iter().enumerate().map(move |(i, &n)| (n, p, i)))
        .collect();
    order.sort_by_key(|o| std::cmp::Reverse(o.0));
    for (n, p, i) in order {
        if peaks.len() == 8 || n == 0 {
            break;
        }
        let radius = INNER * r0 + (i as f64 + 0.5) * BIN;
        let polarity = if p == 0 { 1 } else { -1 };
        if peaks
            .iter()
            .any(|q| q.1 == polarity && (q.0 - radius).abs() < 2.)
        {
            continue;
        }
        peaks.push((radius, polarity, f64::from(n) / f64::from(total.max(1))));
    }
    // The unit: the outer edge of the band the seed lies on, in the final
    // plane: the nearest ring outward within 15% of the seed's radius, else the
    // nearest inward, else the seed's radius. It does not follow the edge the
    // colour fit picked, nor the stronger of the band's two edges.
    let r_seed = plane.rectified(seed).length();
    let outward = peaks
        .iter()
        .filter(|p| p.0 >= r_seed && p.0 <= 1.15 * r_seed)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let inward = peaks
        .iter()
        .filter(|p| p.0 < r_seed && p.0 >= r_seed / 1.15)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    plane.r0 = outward.or(inward).map_or(r_seed, |p| p.0);
    Ok(Some(Sharp {
        plane,
        score: s,
        start_score,
        points: points.len(),
        rings: peaks,
    }))
}
