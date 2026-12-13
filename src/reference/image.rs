//! Strict, bounded single-frame PNG input and a matched diagnostic sheet.
use super::{MAX_PNG_BYTES, Mask, Review};
use crate::render::{self, Camera};
use vre_core::{Error, Result, Scene};

pub(super) struct Target {
    pub rgb: Vec<[u8; 3]>,
    pub mask: Vec<bool>,
}

impl Target {
    pub fn read(png: &[u8], spec: &Review) -> Result<Self> {
        if png.len() > MAX_PNG_BYTES {
            return Err(Error::limit("reference PNG exceeds 16 MiB"));
        }
        let mut decoder = png::Decoder::new_with_limits(
            png,
            png::Limits {
                bytes: 32 * 1024 * 1024,
            },
        );
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let err = |e: png::DecodingError| format!("invalid reference PNG: {e}");
        let mut reader = decoder.read_info().map_err(err)?;
        let info = reader.info();
        if (info.width, info.height) != (spec.camera.width, spec.camera.height)
            || info.animation_control.is_some()
        {
            return Err("expected one static PNG matching the camera dimensions".into());
        }
        let count = (info.width * info.height) as usize;
        let mut bytes = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut bytes).map_err(err)?;
        reader.finish().map_err(err)?;
        let mut rgb = Vec::with_capacity(count);
        let mut mask = match &spec.mask {
            Mask::Contours { contours } => {
                super::contours::rasterize(contours, frame.width as usize, frame.height as usize)?
            }
            _ => Vec::with_capacity(count),
        };
        for px in bytes[..frame.buffer_size()].chunks_exact(frame.color_type.samples()) {
            let (c, a) = match *px {
                [g] => ([g; 3], 255),
                [g, a] => ([g; 3], a),
                [r, g, b] => ([r, g, b], 255),
                [r, g, b, a] => ([r, g, b], a),
                _ => return Err("unsupported reference PNG channels".into()),
            };
            rgb.push(c);
            let visible = match spec.mask {
                Mask::Contours { .. } => continue,
                Mask::Alpha { threshold } => a >= threshold,
                Mask::Key { color, tolerance } => {
                    let d2: u32 = c
                        .into_iter()
                        .zip(color)
                        .map(|(x, y)| u32::from(x.abs_diff(y)).pow(2))
                        .sum();
                    a >= 128 && d2 > u32::from(tolerance).pow(2)
                }
                Mask::Frame if a != 255 => {
                    return Err("frame comparison requires an opaque reference".into());
                }
                Mask::Frame => true,
            };
            mask.push(visible);
        }
        if !mask.contains(&true) {
            return Err("no reference foreground, check mask settings".into());
        }
        if !matches!(spec.mask, Mask::Frame) && !mask.contains(&false) {
            return Err(
                "mask includes the entire image, use frame or provide a background key or alpha"
                    .into(),
            );
        }
        Ok(Self { rgb, mask })
    }
}

pub(super) struct Picture {
    pub rgb: Vec<[u8; 3]>,
    pub mask: Vec<bool>,
    pub alpha: Vec<u8>,
    pub owner: Vec<Option<usize>>,
    pub ids: Vec<String>,
}

impl Picture {
    pub fn capture(scene: &Scene, camera: &Camera, mask: &Mask) -> Result<Self> {
        let frame = render::render(scene, camera)?;
        let coverage = match mask {
            Mask::Frame => vec![true; frame.rgba.len() / 4],
            Mask::Alpha { threshold } if camera.transparent => frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3] >= *threshold)
                .collect(),
            _ => frame.silhouette().collect(),
        };
        Ok(Self {
            rgb: frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| [p[0], p[1], p[2]])
                .collect(),
            alpha: frame.rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect(),
            mask: coverage,
            owner: frame.owners().collect(),
            ids: scene.parts.iter().map(|p| p.id.clone()).collect(),
        })
    }
}

/// Four equal panels. Display cutouts on the same neutral background. The
/// fourth panel marks remaining disagreement after the selected trial.
pub(super) fn sheet(
    target: &Target,
    baseline: &Picture,
    chosen: &Picture,
    camera: &Camera,
) -> Result<Vec<u8>> {
    let w = camera.width as usize;
    let h = camera.height as usize;
    let mut pixels = vec![255; 16 * w * h];
    let backdrop = [26, 32, 44];
    for i in 0..w * h {
        let at = (i / w) * (2 * w) + i % w;
        let diff = match (target.mask[i], chosen.mask[i]) {
            (true, false) => [42, 222, 230],
            (false, true) => [255, 122, 50],
            (false, false) => [12, 15, 22],
            (true, true) => {
                let a = target.rgb[i];
                let b = chosen.rgb[i];
                let d = a
                    .into_iter()
                    .zip(b)
                    .map(|(x, y)| x.abs_diff(y))
                    .max()
                    .unwrap_or(0);
                let shade = 18 + (u16::from(b[0]) + u16::from(b[1]) + u16::from(b[2])) / 18;
                let v = shade as u8;
                [
                    v.saturating_add(d.saturating_mul(3)),
                    v,
                    v.saturating_add(d.saturating_mul(2)),
                ]
            }
        };
        for (offset, c) in [
            (
                0,
                if target.mask[i] {
                    target.rgb[i]
                } else {
                    backdrop
                },
            ),
            (
                w,
                if baseline.mask[i] {
                    baseline.rgb[i]
                } else {
                    backdrop
                },
            ),
            (
                2 * w * h,
                if chosen.mask[i] {
                    chosen.rgb[i]
                } else {
                    backdrop
                },
            ),
            (2 * w * h + w, diff),
        ] {
            let start = 4 * (at + offset);
            pixels[start..start + 3].copy_from_slice(&c);
        }
    }
    render::png_rgba(camera.width * 2, camera.height * 2, &pixels)
}

/// Matching crops at the same scale. Rings mark annotated pixels, crosses
/// mark mesh anchors. Draw at full resolution so even small offsets survive.
pub(super) fn landmarks(
    target: &Target,
    frame: &render::Frame,
    alignment: &super::Alignment,
) -> Result<Vec<u8>> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let mut rgba = vec![255; 8 * w * h];
    for (i, pixel) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
        let start = 4 * ((i / w) * w * 2 + i % w);
        let source = if target.mask[i] {
            target.rgb[i]
        } else {
            [26, 32, 44]
        };
        rgba[start..start + 3].copy_from_slice(&source);
        let at = start + 4 * w;
        for (c, bg) in [26u32, 32, 44].into_iter().enumerate() {
            let alpha = u32::from(pixel[3]);
            rgba[at + c] = ((u32::from(pixel[c]) * alpha + bg * (255 - alpha) + 127) / 255) as u8;
        }
    }
    let radius = (w.min(h) as f64 / 104.).clamp(4., 15.);
    for mark in &alignment.landmarks {
        let color = if mark.check_only {
            [255, 182, 43]
        } else {
            [70, 250, 242]
        };
        let p = glam::DVec2::from(mark.observed_px);
        let q = glam::DVec2::from(mark.projected_px);
        let mut dot = |v: glam::DVec2, right: bool, rgb: [u8; 3]| {
            if !(0.0..w as f64).contains(&v.x) || !(0.0..h as f64).contains(&v.y) {
                return;
            }
            let i = 4 * (v.y as usize * w * 2 + v.x as usize + usize::from(right) * w);
            rgba[i..i + 3].copy_from_slice(&rgb);
        };
        let limit = radius.ceil() as i32 + 3;
        let delta = q - p;
        let steps = delta.length().ceil().min((w + h) as f64) as usize;
        let visible = (0.0..w as f64).contains(&q.x) && (0.0..h as f64).contains(&q.y);
        for (thickness, tint) in [(2.5, [9, 15, 28]), (1.3, color)] {
            if visible && steps > 0 {
                for step in (radius as usize)..steps {
                    let at = p + delta * (step as f64 / steps as f64);
                    for i in -(thickness as i32)..=(thickness as i32) {
                        dot(at + glam::DVec2::new(i as f64, 0.), true, tint);
                        dot(at + glam::DVec2::new(0., i as f64), true, tint);
                    }
                }
            }
            for y in -limit..=limit {
                for x in -limit..=limit {
                    let offset = glam::DVec2::new(x as f64, y as f64);
                    if (offset.length() - radius).abs() < thickness {
                        dot(p + offset, false, tint);
                        dot(p + offset, true, tint);
                    }
                    if visible
                        && offset.abs().min_element() < thickness
                        && offset.length() < radius * 0.68
                    {
                        dot(q + offset, true, tint);
                    }
                }
            }
        }
    }
    render::png_rgba(frame.width * 2, frame.height, &rgba)
}
