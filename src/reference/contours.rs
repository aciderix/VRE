//! Pixel-space annotations on the original reference. Sample pixel centers
//! and fill by parity across all loops, so a portal can contain a pendant.
use vre_core::{Error, Result};

pub(super) fn rasterize(loops: &[Vec<[f64; 2]>], width: usize, height: usize) -> Result<Vec<bool>> {
    if !(1..=32).contains(&loops.len()) || loops.iter().map(Vec::len).sum::<usize>() > 1024 {
        return Err(
            Error::limit("expected 1..=32 contours with at most 1024 total points")
                .with_target("mask.contours"),
        );
    }
    for (i, ring) in loops.iter().enumerate() {
        let target = format!("mask.contours[{i}]");
        if ring.len() < 3 || ring.windows(2).any(|p| p[0] == p[1]) || ring.first() == ring.last() {
            return Err(Error::invalid(
                "use at least three points, distinct consecutive vertices and implicit closure",
            )
            .with_target(target));
        }
        if ring.iter().any(|&[x, y]| {
            !(0.0..=width as f64).contains(&x) || !(0.0..=height as f64).contains(&y)
        }) {
            return Err(Error::range("contour lies outside the original image").with_target(target));
        }
        let [x, y] = ring[0];
        let [dx, dy] = [ring[1][0] - x, ring[1][1] - y];
        if !ring
            .iter()
            .skip(2)
            .any(|&[a, b]| (a - x) * dy != (b - y) * dx)
        {
            return Err(Error::invalid("contour points are collinear").with_target(target));
        }
    }
    let mut mask = vec![false; width * height];
    let mut crossings = Vec::new();
    for (row, pixels) in mask.chunks_exact_mut(width).enumerate() {
        let y = row as f64 + 0.5;
        crossings.clear();
        for ring in loops {
            for (&[x0, y0], &[x1, y1]) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if (y0 > y) != (y1 > y) {
                    let x = x0 + (x1 - x0) * ((y - y0) / (y1 - y0));
                    crossings.push(((x - 0.5).ceil() as usize).min(width));
                }
            }
        }
        crossings.sort_unstable();
        for &[start, end] in crossings.as_chunks::<2>().0 {
            pixels[start..end].fill(true);
        }
    }
    Ok(mask)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn holes_islands_and_subpixel_edges_use_even_odd_fill() {
        let rect = |a, b| vec![[a, a], [b, a], [b, b], [a, b]];
        let mut loops = vec![rect(0.5, 8.5), rect(2., 6.), rect(3., 5.)];
        let mask = rasterize(&loops, 10, 10).unwrap();
        assert_eq!(mask.iter().filter(|&&v| v).count(), 64 - 16 + 4);
        assert!(mask[0] && !mask[8] && !mask[22] && mask[33]);
        loops[1].reverse();
        loops.reverse();
        assert_eq!(rasterize(&loops, 10, 10).unwrap(), mask);
    }
    #[test]
    fn reject_invalid_or_oversized_annotations() {
        let tri = vec![[0., 0.], [8., 0.], [8., 8.]];
        for bad in [
            vec![],
            vec![vec![]],
            vec![tri.clone(); 33],
            vec![vec![[1., 2.]; 1025]],
            vec![vec![[0., 0.], [3., 3.], [6., 6.]]],
            vec![vec![[0., 0.], [1., 2.], [0., 0.]]],
        ] {
            assert!(rasterize(&bad, 8, 8).is_err());
        }
        for x in [-1., 9., f64::NAN] {
            let mut ring = tri.clone();
            ring[1][0] = x;
            let error = rasterize(&[ring], 8, 8).unwrap_err();
            assert_eq!(error.target.as_deref(), Some("mask.contours[0]"));
        }
    }
}
