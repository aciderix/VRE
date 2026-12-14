//! Draw trial ellipses and independently checked rim samples in source space.
use super::{Raster, Result, TAU, Trial, V, View};
use crate::face::cross;
use crate::views::{encode, line, reduce};

pub(super) fn draw(
    raster: &Raster,
    view: &View,
    size: u32,
    trials: &[Option<Trial>],
    rim: Option<&[V]>,
) -> Result<Vec<u8>> {
    let (mut pixels, w, h, k) = reduce(raster, view.window_px, size);
    let colours = [
        [27, 239, 254, 255],
        [255, 186, 20, 255],
        [255, 64, 178, 255],
        [139, 255, 41, 255],
        [157, 117, 255, 255],
        [255, 82, 61, 255],
        [255, 255, 255, 255],
    ];
    for (t, colour) in trials.iter().zip(colours) {
        let Some(t) = t else { continue };
        let p = t.plane;
        let edge = |i: usize| (p.image(V::from_angle(TAU * i as f64 / 360.) * p.r0) * k).to_array();
        for j in 0..360 {
            line(&mut pixels, w, h, edge(j), edge(j + 1), colour);
        }
        cross(&mut pixels, w, h, p.c * k, 4., colour);
    }
    if let Some(hints) = rim {
        let origin = V::new(view.window_px[0] as f64, view.window_px[1] as f64);
        for (i, &hint) in hints.iter().enumerate() {
            let check = trials[i % trials.len()]
                .as_ref()
                .and_then(|t| t.evidence["held_out"].as_array())
                .and_then(|rows| rows.iter().find(|row| row["index"] == i));
            let hit = check.and_then(|v| {
                let p = &v["edge_px"];
                Some((
                    V::new(p[0].as_f64()?, p[1].as_f64()?) - origin,
                    v["error_px"].as_f64()?,
                ))
            });
            let (pos, colour) = match hit {
                Some((p, d)) if d <= 2.5 => (p, [52, 255, 161, 255]),
                Some((p, d)) if d <= 5. => (p, [255, 190, 20, 255]),
                Some((p, _)) => (p, [255, 40, 52, 255]),
                None => (hint, [255, 40, 52, 255]),
            };
            for dx in [-1., 1.] {
                cross(
                    &mut pixels,
                    w,
                    h,
                    pos * k + V::new(dx, 0.),
                    5.,
                    [8, 14, 24, 255],
                );
            }
            cross(&mut pixels, w, h, pos * k, 5., colour);
            if hit.is_none() {
                super::super::circle(&mut pixels, w, h, pos * k, 7., colour);
            }
        }
    }
    encode(&pixels, w, h)
}
