//! One contact sheet: for each view the reference with the disagreement
//! drawn over it, beside the model rendered in the same frame.
use glam::DVec2 as V;
use serde_json::{Value, json};
use vre_core::Result;

/// Reference pixels the model leaves uncovered.
pub(crate) const MISSING: [u8; 3] = [42, 222, 230];
/// Model pixels outside the reference outline.
pub(crate) const EXCESS: [u8; 3] = [255, 122, 50];
/// A reference edge with no model edge near it.
pub(crate) const UNMATCHED_REFERENCE: [u8; 3] = [255, 64, 220];
/// A model edge with no reference edge near it.
pub(crate) const UNMATCHED_MODEL: [u8; 3] = [255, 230, 40];
const BACKDROP: [u8; 3] = [26, 32, 44];

/// What to draw for one view, in its render grid.
pub(crate) struct Panel {
    pub id: String,
    pub w: usize,
    pub h: usize,
    /// The reference crop at render scale, RGBA.
    pub reference: Vec<u8>,
    /// The model render, RGBA with a transparent background.
    pub model: Vec<u8>,
    pub reference_mask: Vec<bool>,
    pub model_mask: Vec<bool>,
    pub dots: Vec<(V, [u8; 3])>,
    /// Part shifts from the part's edge centroid, drawn three times longer.
    pub arrows: Vec<(V, V)>,
    /// Landmarks: observed, and the predicted pixel of the bound part.
    pub marks: Vec<(V, Option<V>)>,
}

impl Panel {
    /// Resample to at most `longest` pixels per side, so a comparison of
    /// many large views keeps only small panels until the sheet is drawn.
    pub fn shrink(self, longest: usize) -> Self {
        let k = longest as f64 / self.w.max(self.h) as f64;
        if k >= 1. {
            return self;
        }
        let (w, h) = (
            ((self.w as f64 * k).round() as usize).max(1),
            ((self.h as f64 * k).round() as usize).max(1),
        );
        let source = |x: usize, y: usize| {
            let sx = (((x as f64 + 0.5) / k) as usize).min(self.w - 1);
            let sy = (((y as f64 + 0.5) / k) as usize).min(self.h - 1);
            sy * self.w + sx
        };
        let mut reference = Vec::with_capacity(4 * w * h);
        let mut model = Vec::with_capacity(4 * w * h);
        let mut reference_mask = Vec::with_capacity(w * h);
        let mut model_mask = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let i = source(x, y);
                reference.extend_from_slice(&self.reference[4 * i..4 * i + 4]);
                model.extend_from_slice(&self.model[4 * i..4 * i + 4]);
                reference_mask.push(self.reference_mask[i]);
                model_mask.push(self.model_mask[i]);
            }
        }
        Self {
            id: self.id,
            w,
            h,
            reference,
            model,
            reference_mask,
            model_mask,
            dots: self.dots.into_iter().map(|(p, c)| (p * k, c)).collect(),
            arrows: self
                .arrows
                .into_iter()
                .map(|(a, b)| (a * k, b * k))
                .collect(),
            marks: self
                .marks
                .into_iter()
                .map(|(a, b)| (a * k, b.map(|b| b * k)))
                .collect(),
        }
    }
}

struct Canvas {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

impl Canvas {
    fn put(&mut self, x: i64, y: i64, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let at = 4 * (y as usize * self.w + x as usize);
            self.rgba[at..at + 3].copy_from_slice(&c);
            self.rgba[at + 3] = 255;
        }
    }

    fn line(&mut self, a: V, b: V, c: [u8; 3]) {
        let steps = (b - a).abs().max_element().ceil().max(1.) as usize;
        for k in 0..=steps {
            let p = a + (b - a) * (k as f64 / steps as f64);
            self.put(p.x.round() as i64, p.y.round() as i64, c);
        }
    }
}

fn blend(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    std::array::from_fn(|i| (f64::from(a[i]) * (1. - t) + f64::from(b[i]) * t).round() as u8)
}

/// Lay the panels out in a grid and encode the sheet, with each panel's
/// rectangle in sheet pixels.
pub(crate) fn compose(panels: &[Panel], panel_px: u32) -> Result<(Vec<u8>, Value)> {
    let n = panels.len().max(1);
    let columns = (n as f64).sqrt().ceil().clamp(1., 4.) as usize;
    let rows = n.div_ceil(columns);
    let cell = (panel_px as usize).min(2048 / (2 * columns) - 8).max(32);
    let gap = 8;
    let (sw, sh) = (columns * (2 * cell + gap) + gap, rows * (cell + gap) + gap);
    let mut canvas = Canvas {
        w: sw,
        h: sh,
        rgba: [12u8, 15, 22, 255].repeat(sw * sh),
    };
    let mut layout = Vec::new();
    for (k, panel) in panels.iter().enumerate() {
        let scale = cell as f64 / panel.w.max(panel.h) as f64;
        let (pw, ph) = (
            ((panel.w as f64 * scale).round() as usize).max(1),
            ((panel.h as f64 * scale).round() as usize).max(1),
        );
        let x0 = gap + (k % columns) * (2 * cell + gap);
        let y0 = gap + (k / columns) * (cell + gap);
        for oy in 0..ph {
            for ox in 0..pw {
                let sx = ((ox as f64 + 0.5) / scale) as usize;
                let sy = ((oy as f64 + 0.5) / scale) as usize;
                let i = sy.min(panel.h - 1) * panel.w + sx.min(panel.w - 1);
                let r = &panel.reference[4 * i..4 * i + 4];
                let grey =
                    (0.299 * f64::from(r[0]) + 0.587 * f64::from(r[1]) + 0.114 * f64::from(r[2]))
                        * f64::from(r[3])
                        / 255.
                        + 255. * (1. - f64::from(r[3]) / 255.);
                let base = [(18. + grey * 0.5) as u8; 3];
                let colour = match (panel.reference_mask[i], panel.model_mask[i]) {
                    (true, false) => blend(base, MISSING, 0.55),
                    (false, true) => blend(base, EXCESS, 0.55),
                    _ => base,
                };
                canvas.put((x0 + ox) as i64, (y0 + oy) as i64, colour);
                let m = &panel.model[4 * i..4 * i + 4];
                let a = f64::from(m[3]) / 255.;
                let shaded = std::array::from_fn(|c| {
                    (f64::from(m[c]) * a + f64::from(BACKDROP[c]) * (1. - a)).round() as u8
                });
                canvas.put((x0 + cell + ox) as i64, (y0 + oy) as i64, shaded);
            }
        }
        let origin = V::new(x0 as f64, y0 as f64);
        let at = |p: V| origin + p * scale;
        for &(p, c) in &panel.dots {
            let q = at(p);
            canvas.put(q.x as i64, q.y as i64, c);
        }
        for &(from, shift) in &panel.arrows {
            let (a, b) = (at(from), at(from + shift * 3.));
            canvas.line(a, b, [255, 255, 255]);
            canvas.put(a.x as i64, a.y as i64, [255, 40, 40]);
        }
        for &(observed, predicted) in &panel.marks {
            let o = at(observed);
            for k in 0..24 {
                let angle = k as f64 / 24. * std::f64::consts::TAU;
                let q = o + V::new(angle.cos(), angle.sin()) * 4.;
                canvas.put(q.x.round() as i64, q.y.round() as i64, MISSING);
            }
            if let Some(p) = predicted {
                let p = at(p);
                canvas.line(p - V::X * 3., p + V::X * 3., EXCESS);
                canvas.line(p - V::Y * 3., p + V::Y * 3., EXCESS);
                canvas.line(o, p, [255, 255, 255]);
            }
        }
        layout.push(json!({"view": panel.id, "overlay_px": [x0, y0, pw, ph], "model_px": [x0 + cell, y0, pw, ph], "scale": scale}));
    }
    let png = crate::views::encode(&canvas.rgba, sw as u32, sh as u32)?;
    Ok((png, json!({"size_px": [sw, sh], "panels": layout})))
}
