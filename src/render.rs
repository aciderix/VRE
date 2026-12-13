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
use serde_json::{Value, json};

pub use vre_core::view::{Camera, Mode};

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
            span: Some(view.span),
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

    /// Depth of the visible surface at pixel centers, in metres from the
    /// target toward the eye. Negative infinity marks background.
    pub(crate) fn depths(&self) -> impl Iterator<Item = f32> + '_ {
        self.raster.hits.iter().map(|hit| hit.depth)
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
        let ray = view.to_world(view.toward_eye(x, y, offset));
        let nz = hit.normal.dot(ray);
        if nz.abs() < 0.1 {
            return Err(vre_core::Error::precondition(format!(
                "grazing surface at [{x}, {y}], change camera angle"
            )));
        }
        let lateral = (offset.x * view.right - offset.y * view.up) / view.scale_at(hit.depth);
        let dz = -lateral.dot(hit.normal) / nz;
        hit.point += lateral + dz * ray;
        hit.depth += if view.distance.is_some() {
            dz * ray.dot(view.eye)
        } else {
            dz
        };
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
            "meters_per_pixel": 1. / self.raster.view.scale_at(hit.depth),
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
            "projection":if view.distance.is_some() {"perspective"} else {"orthographic"},
            "eye_distance_m": view.distance,
            "effective_fov_y_deg":view.distance.map(|d|2.*(view.height as f32/(2.*d*view.scale)).atan().to_degrees()),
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
    camera.validate()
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
