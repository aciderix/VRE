//! Magnified inspection of fixed-angle and final leave-one-out predictions.
use super::{Detail, encode, line, load, source_raster};
use crate::cameras::bundle::{self, Request};
use serde_json::{Value, json};
use std::path::Path;
use vre_core::{Control, Result};

const TILE: usize = 144;
const ZOOM: f64 = 4.;

pub(super) fn draw(path: &Path, req: &Request, control: &Control) -> Result<(Value, Vec<Vec<u8>>)> {
    let ws = load(path)?;
    req.validate(&ws)?;
    let cols = req.views.len().min(8);
    let rows = req.check_px.len().min(5);
    let mut tiles = vec![vec![16u8; TILE * TILE * 4]; cols * rows];
    for src in &ws.sources {
        let mut views = req
            .views
            .iter()
            .enumerate()
            .filter(|(_, id)| ws.view(id).is_ok_and(|v| v.source == src.id))
            .peekable();
        if views.peek().is_none() {
            continue;
        }
        control.check()?;
        let image = source_raster(path, src)?;
        if req.detail != Detail::Full {
            continue;
        }
        for (i, id) in views.filter(|(i, _)| *i < cols) {
            let [l, t, r, b] = ws.view(id)?.window_px.map(f64::from);
            for (j, marks) in req.check_px.values().take(rows).enumerate() {
                let [x, y] = marks[i];
                let tile = &mut tiles[j * cols + i];
                for (n, pixel) in tile.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let dx = n % TILE;
                    let dy = n / TILE;
                    let at = |d: usize| (d as f64 + 0.5 - TILE as f64 * 0.5) / ZOOM;
                    let (u, v) = (x + at(dx), y + at(dy));
                    if dx > 0 && dy > 0 && (l..r).contains(&u) && (t..b).contains(&v) {
                        pixel.copy_from_slice(&image.at(u as u32, v as u32));
                    } else {
                        pixel.copy_from_slice(&[21, 27, 38, 255]);
                    }
                }
            }
        }
    }
    let mut report = bundle::report(&ws, req, control)?;
    if req.detail != Detail::Full {
        return Ok((report.data, vec![]));
    }
    let mut out = vec![0; TILE * TILE * cols * rows * 4];
    let size = TILE as u32;
    let centre = TILE as f64 / 2. - 0.5;
    for (j, marks) in req.check_px.values().take(rows).enumerate() {
        for (i, &[x, y]) in marks.iter().take(cols).enumerate() {
            let tile = &mut tiles[j * cols + i];
            let index = j * req.views.len() + i;
            let position = |[a, b]: [f64; 2]| [centre + ZOOM * (a - x), centre + ZOOM * (b - y)];
            let [a, b] = position(report.fixed[index]);
            let [u, v] = position(report.final_px[index]);
            let mut stroke = |p: [f64; 2], q: [f64; 2], color| {
                let inside = |d: f64| (0.0..TILE as f64).contains(&d);
                if p.iter().chain(&q).copied().all(inside) {
                    line(tile, size, size, p, q, color);
                }
            };
            for s in [-1., 1.] {
                stroke(
                    [a - 5., b - 5. * s],
                    [a + 5., b + 5. * s],
                    [255, 83, 102, 255],
                );
                let c = centre + 8. * s;
                stroke([c, centre - 3.], [c, centre + 3.], [51, 237, 251, 255]);
                stroke([centre - 3., c], [centre + 3., c], [51, 237, 251, 255]);
            }
            stroke([u - 5., v], [u + 5., v], [255, 239, 60, 255]);
            stroke([u, v - 5.], [u, v + 5.], [255, 239, 60, 255]);
            for row in 0..TILE {
                let dst = ((j * TILE + row) * cols + i) * TILE * 4;
                out[dst..dst + TILE * 4]
                    .copy_from_slice(&tile[row * TILE * 4..(row + 1) * TILE * 4]);
            }
        }
    }
    report.data["sheet"] = json!({"rows":req.check_px.keys().take(rows).collect::<Vec<_>>(),
        "columns":&req.views[..cols],"zoom":ZOOM,"legend":"Cyan centre observed. Red x fixed angles. Yellow + final prediction. Off-tile strokes omitted."});
    Ok((
        report.data,
        vec![encode(&out, cols as u32 * size, rows as u32 * size)?],
    ))
}
