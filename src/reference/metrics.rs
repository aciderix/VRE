//! Compare registered images in a half-open crop. These are measurements of
//! visible samples. They cannot establish the cause of a mismatch in 3D.
use std::sync::LazyLock;

#[derive(Clone, Debug, serde::Serialize)]
pub(super) struct Metrics {
    /// Foreground intersection over union, one for two empty masks.
    pub iou: f64,
    pub missed: usize,
    pub extra: usize,
    pub shared: usize,
    /// Mean Euclidean OKLab distance clipped to one per shared pixel.
    /// Returns zero when shared is zero.
    pub color_error: f64,
    /// Sum of absolute differences in signed linear luminance gradients
    /// divided by the combined contrast, floored at 0.01 per pair to limit
    /// noise amplification. Returns zero when there are no shared pairs.
    pub edge_error: f64,
    pub edge_pairs: usize,
    /// Symmetric mean distance between foreground boundary pixel centers.
    /// If either contour is absent, use zero for identical masks and the
    /// crop diagonal as a missing-contour penalty otherwise.
    pub contour_error_px: f64,
    pub contour_measured: bool,
}

static LINEAR: LazyLock<[f64; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let c = i as f64 / 255.;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
});

fn linear(rgb: [u8; 3]) -> [f64; 3] {
    rgb.map(|channel| LINEAR[channel as usize])
}

fn luminance([r, g, b]: [f64; 3]) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

// OKLab lightness and chromatic axes from D65 linear sRGB.
fn oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ]
}

// Test neighbors in the full mask. The edge of a detail crop must not
// become a false silhouette when it passes through a continuous surface.
fn boundary(mask: &[bool], i: usize, width: usize) -> bool {
    mask[i]
        && (i < width
            || i + width >= mask.len()
            || i.is_multiple_of(width)
            || (i + 1).is_multiple_of(width)
            || !mask[i - 1]
            || !mask[i + 1]
            || !mask[i - width]
            || !mask[i + width])
}

// Exact Euclidean distance transform in linear time. Each horizontal scan
// finds the nearest contour pixel in the same row. Down each column a row
// then contributes a parabola dx² + (y - row)². Keep only the parabolas
// that are nearest on a nonempty interval, in order of their start points.
fn mean_nearest(width: usize, from: &[bool], to: &[bool], count: usize) -> f64 {
    let height = from.len() / width;
    let mut horizontal = vec![0; to.len()];
    for (row, distances) in to
        .chunks_exact(width)
        .zip(horizontal.chunks_exact_mut(width))
    {
        let mut d = width;
        for x in 0..width {
            d = if row[x] { 0 } else { d + 1 };
            distances[x] = d;
        }
        d = width;
        for x in (0..width).rev() {
            d = if row[x] { 0 } else { d + 1 };
            distances[x] = distances[x].min(d);
        }
    }

    struct Site {
        row: f64,
        intercept: f64,
        start: f64,
    }
    let mut hull: Vec<Site> = Vec::with_capacity(height);
    let mut sum = 0.;
    for x in 0..width {
        hull.clear();
        for y in 0..height {
            let dx = horizontal[y * width + x];
            if dx >= width {
                continue;
            }
            let row = y as f64;
            let intercept = (dx * dx + y * y) as f64;
            let start = loop {
                let Some(last) = hull.last() else {
                    break f64::NEG_INFINITY;
                };
                let crossing = (intercept - last.intercept) / (2. * (row - last.row));
                if crossing > last.start {
                    break crossing;
                }
                hull.pop();
            };
            hull.push(Site {
                row,
                intercept,
                start,
            });
        }
        let mut k = 0;
        for y in 0..height {
            if from[y * width + x] {
                let row = y as f64;
                while k + 1 < hull.len() && hull[k + 1].start <= row {
                    k += 1;
                }
                let site = &hull[k];
                sum += (site.intercept + row * (row - 2. * site.row)).sqrt();
            }
        }
    }
    sum / count as f64
}

/// All buffers have identical dimensions. The caller validates their sizes
/// and the crop bounds before measuring either the frame or a selected detail.
pub(super) fn measure(
    width: usize,
    target: &[[u8; 3]],
    candidate: &[[u8; 3]],
    expected: &[bool],
    actual: &[bool],
    [x0, y0, x1, y1]: [usize; 4],
) -> Metrics {
    let (w, h) = (x1 - x0, y1 - y0);
    let (mut missed, mut extra, mut shared) = (0, 0, 0);
    let (mut color, mut difference, mut contrast, mut edge_pairs) = (0., 0., 0f64, 0);
    let mut a = Vec::with_capacity(w * h);
    let mut b = Vec::with_capacity(w * h);
    // Keep only the previous row's linear luminance for vertical edges.
    let mut above = vec![None; w];
    for y in y0..y1 {
        let mut left: Option<[f64; 2]> = None;
        for x in x0..x1 {
            let i = y * width + x;
            a.push(boundary(expected, i, width));
            b.push(boundary(actual, i, width));
            let top = &mut above[x - x0];
            if !expected[i] || !actual[i] {
                missed += usize::from(expected[i]);
                extra += usize::from(actual[i]);
                left = None;
                *top = None;
                continue;
            }
            shared += 1;
            let (rgb1, rgb2) = (linear(target[i]), linear(candidate[i]));
            if target[i] != candidate[i] {
                let [l1, a1, b1] = oklab(rgb1);
                let [l2, a2, b2] = oklab(rgb2);
                color += ((l1 - l2).powi(2) + (a1 - a2).powi(2) + (b1 - b2).powi(2))
                    .sqrt()
                    .min(1.);
            }
            let pair = [luminance(rgb1), luminance(rgb2)];
            for [p, q] in [left, *top].into_iter().flatten() {
                let (u, v) = (pair[0] - p, pair[1] - q);
                difference += (u - v).abs();
                contrast += u.abs() + v.abs();
                edge_pairs += 1;
            }
            left = Some(pair);
            *top = Some(pair);
        }
    }
    let union = shared + missed + extra;
    let n = a.iter().filter(|&&v| v).count();
    let m = b.iter().filter(|&&v| v).count();
    let contour_measured = n > 0 && m > 0;
    let contour_error_px = if a == b && missed + extra == 0 {
        0.
    } else if contour_measured {
        0.5 * (mean_nearest(w, &a, &b, n) + mean_nearest(w, &b, &a, m))
    } else {
        (w as f64).hypot(h as f64)
    };
    Metrics {
        iou: if union == 0 {
            1.
        } else {
            shared as f64 / union as f64
        },
        missed,
        extra,
        shared,
        color_error: color / shared.max(1) as f64,
        edge_error: if edge_pairs == 0 {
            0.
        } else {
            (difference / contrast.max(0.01 * edge_pairs as f64)).min(1.)
        },
        edge_pairs,
        contour_error_px,
        contour_measured,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WHITE: [u8; 3] = [255; 3];
    const BLACK: [u8; 3] = [0; 3];

    #[test]
    fn absence_is_distinct_from_a_measured_contour() {
        let empty = measure(
            3,
            &[BLACK; 12],
            &[WHITE; 12],
            &[false; 12],
            &[false; 12],
            [0, 0, 3, 4],
        );
        assert_eq!(
            (
                empty.iou,
                empty.contour_error_px,
                empty.color_error,
                empty.edge_error
            ),
            (1., 0., 0., 0.)
        );
        assert!(!empty.contour_measured);
        let missing = measure(
            3,
            &[BLACK; 12],
            &[WHITE; 12],
            &[true; 12],
            &[false; 12],
            [0, 0, 3, 4],
        );
        assert_eq!(
            (
                missing.missed,
                missing.extra,
                missing.shared,
                missing.edge_pairs
            ),
            (12, 0, 0, 0)
        );
        assert_eq!((missing.iou, missing.contour_error_px), (0., 5.));
        assert!(!missing.contour_measured);
    }

    #[test]
    fn crop_uses_only_shared_internal_pairs_and_no_artificial_contour() {
        let mut candidate = [WHITE; 24];
        let reference = [BLACK; 24];
        let full = [true; 24];
        let rect = [1, 1, 5, 3];
        let crop = measure(6, &reference, &candidate, &full, &full, rect);
        assert_eq!((crop.shared, crop.edge_pairs), (8, 10));
        assert!(!crop.contour_measured);
        assert!((crop.color_error - 1.).abs() < 1e-6);
        assert_eq!(crop.edge_error, 0.);
        candidate[8] = BLACK;
        let edge = measure(6, &reference, &candidate, &full, &full, rect);
        assert_eq!(edge.edge_error, 1.);
        let mut mask = full;
        mask[8] = false;
        let occluded = measure(6, &reference, &candidate, &full, &mask, rect);
        assert_eq!(occluded.iou, 7. / 8.);
        assert_eq!((occluded.edge_pairs, occluded.edge_error), (7, 0.));
    }

    #[test]
    fn signed_gradients_detect_reversed_edges_and_ignore_disjoint_areas() {
        let a = [WHITE, BLACK, BLACK, WHITE];
        let b = [BLACK, WHITE, WHITE, BLACK];
        let m = measure(4, &a, &b, &[true; 4], &[true; 4], [0, 0, 4, 1]);
        assert_eq!((m.edge_pairs, m.edge_error), (3, 1.));
        let m = measure(
            4,
            &a,
            &b,
            &[true, false, true, false],
            &[true; 4],
            [0, 0, 4, 1],
        );
        assert_eq!((m.edge_pairs, m.edge_error, m.extra), (0, 0., 2));
        let c = measure(
            1,
            &[[255, 0, 0]],
            &[[0, 255, 0]],
            &[true],
            &[true],
            [0, 0, 1, 1],
        );
        assert!((c.color_error - 0.51981).abs() < 0.0001);
    }

    #[test]
    fn unequal_contour_lengths_use_symmetric_directed_means() {
        let mut a = [false; 35];
        let mut b = [false; 35];
        a[1] = true;
        b[1] = true;
        b[32] = true; // Difference of (3, 4) image pixels.
        let compare =
            |x: &[bool], y: &[bool]| measure(7, &[WHITE; 35], &[WHITE; 35], x, y, [0, 0, 7, 5]);
        for m in [compare(&a, &b), compare(&b, &a)] {
            assert!(m.contour_measured);
            assert_eq!(m.contour_error_px, 1.25);
        }
    }

    #[test]
    fn transform_agrees_with_exhaustive_nearest_pixel_search() {
        for (w, h) in [(1, 15), (24, 1), (36, 17), (7, 23)] {
            let from = vec![true; w * h];
            for step in [2, 5, 17, 64] {
                let to: Vec<_> = (0..w * h).map(|i| (i * 37 + i / 5) % step == 0).collect();
                let mut sum = 0.;
                for i in 0..w * h {
                    let nearest = (0..w * h)
                        .filter(|&j| to[j])
                        .map(|j| (i % w).abs_diff(j % w).pow(2) + (i / w).abs_diff(j / w).pow(2))
                        .min()
                        .unwrap();
                    sum += (nearest as f64).sqrt();
                }
                let measured = mean_nearest(w, &from, &to, w * h);
                assert!((sum / (w * h) as f64 - measured).abs() < 1e-10);
            }
        }
    }
}
