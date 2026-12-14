//! Image-space proposals for a single reference view. No semantic labels or
//! depth claims. All measurements are in original source pixels.
use crate::views::{Raster, encode, line, reduce};
use glam::DVec2 as V;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use vre_core::{Control, Error, Result};

mod conics;
pub(crate) mod edges;
mod strokes;
pub(crate) use conics::Oval;
pub(crate) use strokes::{Repeat, Stroke};
#[cfg(test)]
mod tests;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub view: String,
    /// Optional [left,top,right,bottom) inside this view, source pixels.
    #[serde(default)]
    pub region_px: Option<[u32; 4]>,
    /// Minimum smoothed edge contrast, 1..255.
    #[serde(default = "contrast")]
    #[schemars(range(min = 1, max = 255))]
    pub contrast: u8,
    /// Minimum stroke length or oval major diameter, 8..2048 px.
    #[serde(default = "length")]
    #[schemars(range(min = 8, max = 2048))]
    pub min_px: u32,
    #[serde(default)]
    pub offset: usize,
    /// Results per family, 1..64.
    #[serde(default = "limit")]
    #[schemars(range(min = 1, max = 64))]
    pub limit: usize,
}
fn contrast() -> u8 {
    22
}
fn length() -> u32 {
    16
}
fn limit() -> usize {
    8
}

fn rounded(n: f64) -> f64 {
    (n * 1000.).round() / 1000.
}
fn xy(v: V) -> [f64; 2] {
    v.to_array().map(rounded)
}

/// Straight strokes, ovals and regular parallel runs of one window, in the
/// window's pixels, ordered as view_features orders them.
pub(crate) struct Detected {
    pub lines: Vec<Stroke>,
    pub ovals: Vec<Oval>,
    pub runs: Vec<Repeat>,
}

/// Detect with explicit thresholds. `min_px` bounds stroke length and oval
/// major diameter.
pub(crate) fn detect(
    raster: &Raster,
    window: [u32; 4],
    contrast: u8,
    min_px: f64,
    control: &Control,
) -> Result<Detected> {
    let field = edges::Field::new(raster, window, contrast, control)?;
    let chains = field.trace(control)?;
    let ovals = conics::detect(&field, &chains, min_px, control)?;
    let (lines, _) = strokes::fit(&chains, min_px, control)?;
    let runs = strokes::repeats(&lines, control)?;
    Ok(Detected { lines, ovals, runs })
}

/// Same full-window ordering and thresholds as a default view_features call.
/// The caller has validated the window against the verified source.
pub(crate) fn ovals(
    raster: &Raster,
    window: [u32; 4],
    control: &Control,
) -> Result<Vec<conics::Oval>> {
    let field = edges::Field::new(raster, window, contrast(), control)?;
    conics::detect(&field, &field.trace(control)?, f64::from(length()), control)
}

pub(crate) fn report(
    raster: &Raster,
    window: [u32; 4],
    request: &Request,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    let region = request.region_px.unwrap_or(window);
    let [l, t, r, b] = region;
    if l < window[0]
        || t < window[1]
        || r > window[2]
        || b > window[3]
        || r.saturating_sub(l) < 8
        || b.saturating_sub(t) < 8
    {
        return Err(
            Error::range("region must be inside the view and at least 8 by 8")
                .with_target("region_px"),
        );
    }
    if r - l > 2048 || b - t > 2048 {
        return Err(
            Error::limit("choose a region at most 2048 px per side").with_target("region_px")
        );
    }
    if request.contrast == 0 {
        return Err(Error::range("contrast must be positive").with_target("contrast"));
    }
    if !(8..=2048).contains(&request.min_px) {
        return Err(Error::range("min_px must be 8..2048").with_target("min_px"));
    }
    if !(1..=64).contains(&request.limit) {
        return Err(Error::range("limit must be 1..64").with_target("limit"));
    }
    control.step("trace edges", 0, Some(3))?;
    let field = edges::Field::new(raster, region, request.contrast, control)?;
    let chains = field.trace(control)?;
    let min = f64::from(request.min_px);
    control.step("fit conics", 1, Some(3))?;
    let rings = conics::detect(&field, &chains, min, control)?;
    control.step("fit strokes", 2, Some(3))?;
    let (lines, curves) = strokes::fit(&chains, min, control)?;
    let repeats = strokes::repeats(&lines, control)?;
    let origin = V::new(l as f64, t as f64);
    let (mut out, w, h, scale) = reduce(raster, region, 768);
    let mut draw = |a: V, b: V, c| {
        line(
            &mut out,
            w,
            h,
            (a * scale - V::splat(0.5)).to_array(),
            (b * scale - V::splat(0.5)).to_array(),
            c,
        )
    };
    let counts = [lines.len(), curves.len(), rings.len(), repeats.len()];
    let end = request.offset.saturating_add(request.limit);
    let page = |n: usize| request.offset.min(n)..end.min(n);
    let mut objects = Vec::new();
    for i in page(lines.len()) {
        let s = &lines[i];
        draw(s.a, s.b, [55, 255, 90, 255]);
        objects.push(json!({"id":format!("line{i}"),"kind":"line","ends_px":[xy(s.a+origin),xy(s.b+origin)],"length_px":rounded(s.length()),"rms_px":rounded(s.rms)}));
    }
    for i in page(curves.len()) {
        let s = &curves[i];
        let mut a = s.a;
        for k in 1..=64 {
            let b = s.at(k as f64 / 64.);
            draw(a, b, [255, 95, 250, 255]);
            a = b;
        }
        objects.push(json!({"id":format!("curve{i}"),"kind":"quadratic","control_px":[xy(s.a+origin),xy(s.control+origin),xy(s.b+origin)],"rms_px":rounded(s.rms)}));
    }
    for i in page(rings.len()) {
        let s = &rings[i];
        let mut a = s.at(0.);
        for k in 1..=180 {
            let b = s.at(k as f64 / 180.);
            draw(a, b, [255, 160, 20, 255]);
            a = b;
        }
        objects.push(json!({"id":format!("oval{i}"),"kind":if s.axes.x==s.axes.y {"circle"}else{"ellipse"},
            "center_px":xy(s.center+origin),"span_px":xy(s.extent()*2.),"radii_px":xy(s.axes),"angle_deg":rounded(s.angle.to_degrees().rem_euclid(180.)),
            "coverage":rounded(s.coverage),"rms_px":rounded(s.rms)}));
    }
    for i in page(repeats.len()) {
        let s = &repeats[i];
        for &idx in &s.members {
            draw(lines[idx].a, lines[idx].b, [0, 235, 255, 255]);
        }
        objects.push(json!({"id":format!("repeat{i}"),"kind":"parallel_run","pitch_px":rounded(s.pitch),
            "members":s.members.iter().map(|j|format!("line{j}")).collect::<Vec<_>>(),
            "first_px":xy(lines[s.members[0]].mid()+origin),"last_px":xy(lines[*s.members.last().unwrap()].mid()+origin)}));
    }
    control.step("features", 3, Some(3))?;
    let next = (end < *counts.iter().max().unwrap()).then_some(end);
    let data = json!({"view":request.view,"region_px":region,"image_px":[w,h],"scale":scale,
        "contrast":request.contrast,"min_px":request.min_px,"counts":{"lines":counts[0],"curves":counts[1],"ovals":counts[2],"repeats":counts[3]},
        "features":objects,"next_offset":next,"note":"Source pixels. Proposed edges can include highlights or shadows. Check the overlay before assigning landmarks or depth."});
    Ok((data, encode(&out, w, h)?))
}
