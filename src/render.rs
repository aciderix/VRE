//! CPU diagnostic captures with deterministic per-pixel component identity.
use vre_core::{Result, Scene};
mod beauty;
mod crystal;
mod lighting;
mod sheet;
pub use sheet::{contact_sheet, gallery};
mod raster;
#[cfg(test)]
mod tests;

use glam::Vec3;
use raster::Raster;
pub(crate) use raster::View;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Shaded,
    /// Supersampled presentation with material finishes, soft shadows and ambient occlusion.
    Beauty,
    Clay,
    Wireframe,
    Silhouette,
    Depth,
    Normals,
    Ids,
}

/// Right-handed orthographic camera. Front is viewed from +Z, up is +Y.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Camera {
    /// Output width in pixels (1..=2048).
    pub width: u32,
    /// Output height in pixels (1..=2048).
    pub height: u32,
    /// Azimuth in degrees, increasing toward +X.
    pub yaw: f32,
    /// Elevation in degrees (-90..=90).
    pub pitch: f32,
    /// Magnification relative to span or automatic framing (0.01..=100).
    pub zoom: f32,
    /// World point at image center in metres. Defaults to projected bounds center.
    pub target: Option<[f32; 3]>,
    /// Vertical span at unit zoom in metres. Defaults to fit with a 12% margin.
    pub span: Option<f32>,
    pub mode: Mode,
    /// Beauty pass exposure compensation in stops, from -4 through 4.
    pub exposure_ev: f32,
    /// Nonzero direction from surface to key in camera axes (right, up, toward eye).
    pub key_light: [f32; 3],
    /// In Beauty, receive the key shadow on a virtual horizontal plane at the asset base.
    pub ground_shadow: bool,
    /// Omit the backdrop and ground shadow for Beauty, Shaded and Clay cutouts.
    pub transparent: bool,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            width: 768,
            height: 768,
            yaw: 0.,
            pitch: 0.,
            zoom: 1.,
            target: None,
            span: None,
            mode: Mode::Shaded,
            exposure_ev: 0.,
            key_light: [-0.49, 0.68, 0.59],
            ground_shadow: false,
            transparent: false,
        }
    }
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    camera: Camera,
    raster: Raster,
    ids: Vec<String>,
}

pub(crate) struct SurfacePoint<'a> {
    pub id: &'a str,
    pub point: Vec3,
    pub normal: Vec3,
    triangle: usize,
    pub depth: f32,
}

impl Frame {
    /// Freeze automatic framing for a sequence or comparison between revisions.
    pub fn fixed_camera(&self) -> Camera {
        let view = self.raster.view;
        Camera {
            target: Some(view.center.to_array()),
            span: Some(view.height as f32 * self.camera.zoom / view.scale),
            ..self.camera.clone()
        }
    }

    /// Opaque triangle coverage in top-down row order independent of the shading mode.
    pub fn silhouette(&self) -> impl Iterator<Item = bool> + '_ {
        self.raster.hits.iter().map(|sample| sample.visible())
    }

    /// Part indices at pixel centers in row-major order. None marks background.
    pub(crate) fn owners(&self) -> impl Iterator<Item = Option<usize>> + '_ {
        self.raster.hits.iter().map(|hit| {
            hit.visible()
                .then(|| self.raster.faces[hit.face as usize].part)
        })
    }

    pub fn png(&self) -> Result<Vec<u8>> {
        png_rgba(self.width, self.height, &self.rgba)
    }

    pub(crate) fn surface(&self, x: u32, y: u32) -> Result<Option<SurfacePoint<'_>>> {
        let view = self.raster.view;
        if x >= view.width || y >= view.height {
            return Err(vre_core::Error::range("pixel is outside the frame"));
        }
        let hit = self.raster.hits[(y * view.width + x) as usize];
        if !hit.visible() {
            return Ok(None);
        }
        let face = &self.raster.faces[hit.face as usize];
        Ok(Some(SurfacePoint {
            id: &self.ids[face.part],
            point: view.unproject(x, y, hit.depth),
            normal: face.normal,
            triangle: face.triangle,
            depth: hit.depth,
        }))
    }

    /// Evaluate a subpixel path on the plane of a pixel's visible face.
    /// Coverage and triangle identity always come from the pixel center.
    pub(crate) fn projected_surface(
        &self,
        [x, y]: [u32; 2],
        offset: glam::Vec2,
    ) -> Result<Option<SurfacePoint<'_>>> {
        let Some(mut hit) = self.surface(x, y)? else {
            return Ok(None);
        };
        let view = self.raster.view;
        let nz = hit.normal.dot(view.eye);
        if nz.abs() < 0.1 {
            return Err(vre_core::Error::precondition(format!(
                "grazing surface at [{x}, {y}], change camera angle"
            )));
        }
        let lateral = (offset.x * view.right - offset.y * view.up) / view.scale;
        let dz = -lateral.dot(hit.normal) / nz;
        hit.point += lateral + dz * view.eye;
        hit.depth += dz;
        Ok(Some(hit))
    }

    /// Pick the nearest triangle at the pixel center, relative to the upper left.
    pub fn inspect(&self, x: u32, y: u32) -> Result<Value> {
        let Some(hit) = self.surface(x, y)? else {
            return Ok(json!({"hit":false,"pixel":[x,y]}));
        };
        Ok(json!({
            "hit": true,
            "pixel": [x, y],
            "part_id": hit.id,
            "triangle": hit.triangle,
            "position_m": hit.point.to_array(),
            "normal": hit.normal.to_array(),
            "depth_from_target_m": hit.depth,
        }))
    }

    /// Summarize visible coverage without returning full-resolution buffers.
    pub fn report(&self) -> Value {
        let view = self.raster.view;
        let mut counters = vec![(0u32, [view.width, view.height, 0, 0]); self.ids.len()];
        let mut covered = 0;
        for (i, owner) in self.owners().enumerate() {
            let Some(part) = owner else { continue };
            let x = i as u32 % view.width;
            let y = i as u32 / view.width;
            let (n, [x0, y0, x1, y1]) = &mut counters[part];
            *n += 1;
            *x0 = (*x0).min(x);
            *x1 = (*x1).max(x);
            *y0 = (*y0).min(y);
            *y1 = (*y1).max(y);
            covered += 1;
        }
        let parts: Vec<_> = self
            .ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let (n, bounds) = counters[i];
                json!({
                    "id": id,
                    "id_rgb": id_rgb(i),
                    "visible_pixels": n,
                    "bounds_px": (n > 0).then_some(bounds),
                })
            })
            .collect();
        json!({
            "camera": self.fixed_camera(),
            "target_m": view.center.to_array(),
            "meters_per_pixel": 1. / view.scale,
            "covered_pixels": covered,
            "parts": parts,
        })
    }
}

// Odd multiplier permutes 24-bit values while preserving black for background.
fn id_rgb(i: usize) -> [u8; 3] {
    let [r, g, b, _] = (i as u32 + 1).wrapping_mul(0x9e3779).to_le_bytes();
    [r, g, b]
}

fn rgb(v: Vec3) -> [u8; 3] {
    (v * 255. + Vec3::splat(0.5)).to_array().map(|x| x as u8)
}

fn diagnostic(raster: &Raster, mode: Mode, index: usize) -> [u8; 3] {
    let hit = raster.hits[index];
    if mode == Mode::Silhouette {
        return [if hit.visible() { 0 } else { 255 }; 3];
    }
    if !hit.visible() {
        return [0; 3];
    }
    let face = &raster.faces[hit.face as usize];
    match mode {
        Mode::Wireframe if hit.edge => [137, 225, 249],
        Mode::Wireframe => [17, 38, 53],
        Mode::Normals => rgb((face.normal + Vec3::ONE) * 0.5),
        Mode::Ids => id_rgb(face.part),
        Mode::Depth => {
            let view = raster.view;
            let range = (view.near - view.far).max(f32::MIN_POSITIVE);
            let t = 1. - ((view.near - hit.depth) / range).clamp(0., 1.);
            [(32. + 223. * t) as u8; 3]
        }
        _ => unreachable!(),
    }
}

pub(crate) fn validate_camera(camera: &Camera) -> Result<()> {
    let Camera { width, height, .. } = *camera;
    if !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
        return Err(vre_core::Error::range(
            "camera width and height must be 1..=2048",
        ));
    }
    if !camera.yaw.is_finite()
        || !(-90.0..=90.0).contains(&camera.pitch)
        || !(0.01..=100.).contains(&camera.zoom)
        || camera.span.is_some_and(|s| !s.is_finite() || s <= 0.)
    {
        return Err(
            "expected finite yaw, pitch in ±90°, zoom in 0.01..=100 and positive finite span"
                .into(),
        );
    }
    if !(-4.0..=4.0).contains(&camera.exposure_ev)
        || Vec3::from(camera.key_light).try_normalize().is_none()
    {
        return Err(vre_core::Error::range(
            "expected exposure_ev in [-4,4] and a finite nonzero key_light",
        ));
    }
    Ok(())
}

pub fn render(scene: &Scene, camera: &Camera) -> Result<Frame> {
    validate_camera(camera)?;
    let Camera { width, height, .. } = *camera;
    let raster = Raster::new(scene, View::new(scene, camera)?)?;
    let rgba = if camera.mode == Mode::Beauty {
        beauty::capture(scene, &raster, camera)?
    } else {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        let studio = matches!(camera.mode, Mode::Shaded | Mode::Clay)
            .then(|| lighting::Studio::new(scene, &raster, camera.mode))
            .transpose()?;
        for index in 0..raster.hits.len() {
            let color = match &studio {
                Some(_) if camera.transparent && !raster.hits[index].visible() => {
                    rgba.extend_from_slice(&[0; 4]);
                    continue;
                }
                Some(light) => light.shade(&raster, index),
                None => diagnostic(&raster, camera.mode, index),
            };
            rgba.extend_from_slice(&color);
            rgba.push(255);
        }
        rgba
    };
    Ok(Frame {
        width,
        height,
        rgba,
        camera: camera.clone(),
        raster,
        ids: scene.parts.iter().map(|p| p.id.clone()).collect(),
    })
}

pub(crate) fn png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}
