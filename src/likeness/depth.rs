//! Optional, model-independent evidence. A relative depth estimate can
//! rank visible points in one view. It supplies no lengths or hidden faces.
use super::{digest, field};
use crate::{
    render::{self, Camera, View},
    views,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use vre_core::{
    Control, Error, Project, Result,
    views::{Role, Visibility},
};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub view: String,
    pub window_px: [u32; 4],
    pub workspace_sha256: String,
    pub source_sha256: String,
    pub estimator: String,
    pub weights_sha256: String,
    /// Base64 row-major bytes at crop resolution, larger means closer.
    pub near_white_u8: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[serde(flatten)]
    pub evidence: Evidence,
    pub camera: Camera,
}

/// Midranks for ties, in [0,1]. Constant depth has no ordering.
fn ranks(samples: &[f32]) -> Option<Vec<f64>> {
    if samples.len() < 2 {
        return None;
    }
    let mut order: Vec<_> = (0..samples.len()).collect();
    order.sort_unstable_by(|&a, &b| samples[a].total_cmp(&samples[b]));
    let mut rank = vec![0.; samples.len()];
    let mut i = 0;
    while i < order.len() {
        let mut j = i + 1;
        while j < order.len() && samples[order[i]] == samples[order[j]] {
            j += 1;
        }
        if j - i == order.len() {
            return None;
        }
        let r = (i + j - 1) as f64 / (2. * (order.len() - 1) as f64);
        for &idx in &order[i..j] {
            rank[idx] = r;
        }
        i = j;
    }
    Some(rank)
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let (mut aa, mut bb, mut ab) = (0., 0., 0.);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (x - 0.5, y - 0.5);
        aa += x * x;
        bb += y * y;
        ab += x * y;
    }
    (ab / (aa * bb).sqrt()).clamp(-1., 1.)
}

/// Compare horizontal and vertical neighbours at one offset. Only pairs with
/// a five-percentile gap in both fields vote. Expose the denominator too.
fn local_order(
    pixels: &[(usize, usize)],
    w: usize,
    h: usize,
    a: &[f64],
    b: &[f64],
    step: usize,
) -> Value {
    let mut index = vec![usize::MAX; w * h];
    for (j, &(i, _)) in pixels.iter().enumerate() {
        index[i] = j;
    }
    let (mut pairs, mut votes, mut agree) = (0usize, 0usize, 0usize);
    for (j, &(i, _)) in pixels.iter().enumerate() {
        for other in [
            (i % w + step < w).then_some(i + step),
            (i / w + step < h).then_some(i + step * w),
        ]
        .into_iter()
        .flatten()
        {
            let k = index[other];
            if k == usize::MAX {
                continue;
            }
            pairs += 1;
            let (da, db) = (a[k] - a[j], b[k] - b[j]);
            if da.abs() >= 0.05 && db.abs() >= 0.05 {
                votes += 1;
                agree += usize::from(da * db > 0.);
            }
        }
    }
    json!({"offset_px":step,"pairs":pairs,"informative":votes,"agree":agree,
           "agreement":(votes>0).then(||agree as f64/votes as f64)})
}

/// Verify a relative field without needing a render or any geometry.
pub(crate) fn checked_map(ws: &vre_core::views::Workspace, req: &Evidence) -> Result<Vec<u8>> {
    if digest(ws)? != req.workspace_sha256 {
        return Err(Error::integrity("workspace changed since depth estimation")
            .with_target("workspace_sha256"));
    }
    let view = ws.view(&req.view)?;
    if view.role != Role::Fit || view.visibility != Visibility::Complete {
        return Err(
            Error::precondition("depth requires a complete construction view")
                .with_target(&req.view),
        );
    }
    if ws.source(&view.source)?.sha256 != req.source_sha256 || view.window_px != req.window_px {
        return Err(Error::integrity("depth source or crop mismatch").with_target(&req.view));
    }
    if req.estimator.trim().is_empty() || req.estimator.len() > 160 {
        return Err(
            Error::invalid("expected estimator label up to 160 bytes").with_target("estimator")
        );
    }
    if req.weights_sha256.len() != 64 || !req.weights_sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::invalid("expected SHA-256 in hexadecimal").with_target("weights_sha256"));
    }
    let (w, h) = (view.width() as usize, view.height() as usize);
    if w.max(h) > 1024 || w.min(h) < 16 {
        return Err(Error::range("expected crop sides of 16 to 1024 pixels").with_target(&req.view));
    }
    let bad_map = || {
        Error::invalid("expected one byte per crop pixel, base64 encoded")
            .with_target("near_white_u8")
    };
    if req.near_white_u8.len() != 4 * (w * h).div_ceil(3) {
        return Err(bad_map());
    }
    let map = STANDARD.decode(&req.near_white_u8).map_err(|_| bad_map())?;
    if map.len() != w * h {
        return Err(bad_map());
    }
    Ok(map)
}

/// Validate crop and camera, verify source bytes, then compare visible ranks
/// on the intersection of the approved mask and the rendered silhouette.
pub fn compare(
    project: &Project,
    path: &Path,
    req: &Request,
    control: &Control,
) -> Result<(Value, Vec<u8>)> {
    control.check()?;
    let ws = views::load(path)?;
    let camera = &req.camera;
    let req = &req.evidence;
    let map = checked_map(&ws, req)?;
    let view = ws.view(&req.view)?;
    let (w, h) = (view.width() as usize, view.height() as usize);
    let mask = view
        .silhouette
        .as_ref()
        .ok_or_else(|| Error::precondition("approve a silhouette first").with_target(&req.view))?;
    if camera.width != view.width() || camera.height != view.height() {
        return Err(Error::precondition("camera must match the full crop").with_target("camera"));
    }
    View::fixed(camera)?;
    if !view.camera.as_ref().is_some_and(|hint| {
        hint.yaw_deg as f32 == camera.yaw && hint.pitch_deg as f32 == camera.pitch
    }) {
        return Err(
            Error::precondition("camera orientation differs from view hint").with_target("camera"),
        );
    }
    views::sources_for(path, &ws, std::slice::from_ref(&req.view), control)?;
    control.step("render depth", 0, Some(3))?;
    let scene = project.scene()?;
    let camera = Camera {
        mode: render::Mode::Depth,
        ground_shadow: false,
        ..camera.clone()
    };
    let rendered = render::render(&scene, &camera)?;
    let loops = mask.outer.iter().chain(&mask.holes).collect::<Vec<_>>();
    let [l, t, _, _] = req.window_px.map(f64::from);
    let approved = field::fill(&loops, [l, t], 1., w, h);
    let mut pixels = Vec::new();
    let mut estimated = Vec::new();
    let mut depths = Vec::new();
    for (i, (owner, z)) in rendered.owners().zip(rendered.depths()).enumerate() {
        if approved[i]
            && let Some(part) = owner
        {
            pixels.push((i, part));
            estimated.push(f32::from(map[i]));
            depths.push(z);
        }
    }
    if pixels.len() < 64 {
        return Err(
            Error::precondition("fewer than 64 shared foreground pixels").with_target(&req.view),
        );
    }
    control.step("rank estimate", 1, Some(3))?;
    let a = ranks(&estimated).ok_or_else(|| {
        Error::precondition("constant estimated depth").with_target("near_white_u8")
    })?;
    control.step("rank visible surfaces", 2, Some(3))?;
    let b = ranks(&depths)
        .ok_or_else(|| Error::precondition("constant visible depth").with_target(&req.view))?;
    let mut image = [21, 24, 32, 255u8].repeat(w * h * 3);
    let mut parts = vec![(0usize, 0., 0.); scene.parts.len()];
    for (j, &(i, part)) in pixels.iter().enumerate() {
        let delta = a[j] - b[j];
        let (n, signed, total) = &mut parts[part];
        *n += 1;
        *signed += delta;
        *total += delta.abs();
        let gray = |x: f64| [(30. + x * 225.).round() as u8; 3];
        let intensity = (delta.abs() * 255.).round() as u8;
        let color = if delta > 0. {
            [intensity, intensity / 2, 0]
        } else {
            [0, intensity, intensity]
        };
        for (panel, rgb) in [gray(a[j]), gray(b[j]), color].into_iter().enumerate() {
            let start = 4 * ((i / w * 3 + panel) * w + i % w);
            image[start..start + 3].copy_from_slice(&rgb);
        }
    }
    let mut sorted = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.0 >= 16)
        .collect::<Vec<_>>();
    sorted.sort_by(|(_, a), (_, b)| b.2.total_cmp(&a.2));
    let regions = sorted
        .into_iter()
        .take(12)
        .map(|(i, &(n, signed, total))| {
            json!({
                "part":scene.parts[i].id,"pixels":n,"mean_rank_delta":signed/n as f64,
                "mean_abs_rank_delta":total/n as f64
            })
        })
        .collect::<Vec<_>>();
    let local = [8, 24].map(|step| local_order(&pixels, w, h, &a, &b, step));
    control.step("compare depth", 3, Some(3))?;
    let data = json!({
        "view":view.id,"window_px":req.window_px,"workspace_sha256":req.workspace_sha256,
        "source_sha256":req.source_sha256,"estimator":req.estimator,"weights_sha256":req.weights_sha256,
        "map_sha256":crate::reference::sha256(&map),"revision":project.revision(),"document_sha256":digest(project.document())?,
        "camera":camera,"overlap_px":pixels.len(),"reference_px":approved.iter().filter(|&&b|b).count(),
        "rendered_px":rendered.silhouette().filter(|&b|b).count(),"spearman":correlation(&a,&b),
        "mean_abs_rank_delta":parts.iter().map(|p|p.2).sum::<f64>()/pixels.len() as f64,
        "regions":regions,"local_order":local,"note":"Relative ranks on shared visible pixels only. Left estimate, middle render, right orange for closer in estimate and cyan for closer in render. No metric scale."
    });
    Ok((data, views::encode(&image, 3 * w as u32, h as u32)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_order_ignores_wrap_background_and_flat_pairs() {
        let pixels = [(0, 0), (1, 0), (2, 0), (4, 0)];
        let a = [0., 1., 0.99, 0.];
        let b = [0., 1., 0., 1.];
        let row = local_order(&pixels, 3, 2, &a, &b, 1);
        assert_eq!(row["pairs"], 3);
        assert_eq!(row["informative"], 1);
        assert_eq!(row["agreement"], 1.);
        assert!(local_order(&pixels, 3, 2, &a, &b, 8)["agreement"].is_null());
    }

    #[test]
    fn monotone_depth_and_reversal_with_ties() {
        let a = ranks(&[1., 2., 2., 4.]).unwrap();
        assert_eq!(a, [0., 0.5, 0.5, 1.]);
        assert_eq!(correlation(&a, &ranks(&[2., 4., 4., 16.]).unwrap()), 1.);
        assert_eq!(correlation(&a, &ranks(&[4., 2., 2., 1.]).unwrap()), -1.);
        assert!(ranks(&[1., 1.]).is_none());
    }
}
