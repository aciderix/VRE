//! Strict, bounded single-frame PNG input and a matched diagnostic sheet.
use super::{MAX_PNG_BYTES, Mask, Review};
use crate::render::{self, Camera};
use vre_core::Scene;

pub(super) struct Target {
    pub rgb: Vec<[u8; 3]>,
    pub mask: Vec<bool>,
}

impl Target {
    pub fn read(png: &[u8], spec: &Review) -> Result<Self, String> {
        if png.len() > MAX_PNG_BYTES {
            return Err("reference PNG exceeds 16 MiB".into());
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
        let mut mask = Vec::with_capacity(count);
        for px in bytes[..frame.buffer_size()].chunks_exact(frame.color_type.samples()) {
            let (c, a) = match *px {
                [g] => ([g; 3], 255),
                [g, a] => ([g; 3], a),
                [r, g, b] => ([r, g, b], 255),
                [r, g, b, a] => ([r, g, b], a),
                _ => return Err("unsupported reference PNG channels".into()),
            };
            let visible = match spec.mask {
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
            rgb.push(c);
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
    pub fn capture(scene: &Scene, camera: &Camera, mask: Mask) -> Result<Self, String> {
        let frame = render::render(scene, camera)?;
        let coverage = match mask {
            Mask::Frame => vec![true; frame.rgba.len() / 4],
            Mask::Alpha { threshold } if camera.transparent => frame
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3] >= threshold)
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
) -> Result<Vec<u8>, String> {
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
