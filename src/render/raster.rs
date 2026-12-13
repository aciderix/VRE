//! Camera projection and two-sided triangle rasterization, shared by
//! diagnostic captures, exact picking and the directional shadow map.
use glam::{DVec3, Vec2, Vec3};
use vre_core::{Error, Result, Scene, err};

use super::Camera;

#[derive(Clone, Copy)]
pub(crate) struct View {
    pub width: u32,
    pub height: u32,
    pub center: Vec3,
    pub scale: f32,
    pub span: f32,
    /// Eye to target in metres. None means parallel rays.
    pub distance: Option<f32>,
    pub jitter: Vec2,
    pub right: Vec3,
    pub up: Vec3,
    pub eye: Vec3,
    pub near: f32,
    pub far: f32,
}

impl View {
    fn oriented(camera: &Camera) -> Self {
        let (sy, cy) = camera.yaw.to_radians().sin_cos();
        let (sp, cp) = camera.pitch.to_radians().sin_cos();
        let right = Vec3::new(cy, 0., -sy);
        let eye = Vec3::new(sy * cp, sp, cy * cp);
        Self {
            right,
            eye,
            up: eye.cross(right),
            width: camera.width,
            height: camera.height,
            center: Vec3::ZERO,
            scale: 1.,
            span: 1.,
            distance: None,
            jitter: Vec2::ZERO,
            near: 0.,
            far: 0.,
        }
    }

    /// The same projection used for rendering, before any mesh exists.
    pub(crate) fn fixed(camera: &Camera) -> Result<Self> {
        camera.validate()?;
        let mut view = Self::oriented(camera);
        view.center = camera
            .target
            .ok_or_else(|| Error::precondition("fixed view needs target"))?
            .into();
        let span = camera
            .span
            .ok_or_else(|| Error::precondition("fixed view needs span"))?;
        view.framed(camera, span)
    }

    pub fn new(scene: &Scene, camera: &Camera) -> Result<Self> {
        let mut view = Self::oriented(camera);
        let eye = view.eye;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
            for &xyz in &mesh.positions {
                let v = view.to_view(Vec3::from(xyz));
                if !v.is_finite() {
                    return Err("cannot project nonfinite geometry".into());
                }
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        let size = hi - lo;
        if !size.is_finite() || size.max_element() <= 0. {
            return Err("a render needs geometry with nonzero extent".into());
        }
        let aspect = camera.width as f32 / camera.height as f32;
        view.center = camera
            .target
            .map(Vec3::from)
            .unwrap_or_else(|| view.to_world((hi + lo) * 0.5));
        view.near = hi.z - view.center.dot(eye);
        view.far = lo.z - view.center.dot(eye);
        let mut span = camera.span.unwrap_or(1.12 * size.y.max(size.x / aspect));
        if let Some(fov) = camera.fov_y_deg {
            let slope = (fov.to_radians() * 0.5).tan();
            if camera.span.is_none() {
                // In camera coordinates |y| <= (distance-z) * tan(fov/2).
                // Fit every vertex at unit zoom, including the ones nearest the eye.
                let mut distance = (view.near.max(0.) * 1.01).max(size.max_element() * 0.001);
                for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
                    for &xyz in &mesh.positions {
                        let p = view.to_view(Vec3::from(xyz) - view.center);
                        distance =
                            distance.max(p.z + 1.12 * p.y.abs().max(p.x.abs() / aspect) / slope);
                    }
                }
                span = distance * (2. * slope);
            }
        }
        view.framed(camera, span)
    }

    fn framed(mut self, camera: &Camera, span: f32) -> Result<Self> {
        if let Some(fov) = camera.fov_y_deg {
            let slope = (fov.to_radians() * 0.5).tan();
            let distance = span / (2. * slope);
            if !distance.is_finite() || distance <= 0. || self.near >= distance * 0.9999 {
                return Err(Error::precondition("geometry reaches the camera plane")
                    .with_target("span")
                    .with_hint("increase span or move the camera back"));
            }
            self.distance = Some(distance);
        }
        self.span = span;
        self.scale = camera.height as f32 * camera.zoom / span;
        if !self.scale.is_finite() || self.scale <= 0. || !self.center.is_finite() {
            return Err("invalid camera framing".into());
        }
        Ok(self)
    }

    pub fn to_world(self, p: Vec3) -> Vec3 {
        p.x * self.right + p.y * self.up + p.z * self.eye
    }

    pub fn to_view(self, p: Vec3) -> Vec3 {
        Vec3::new(p.dot(self.right), p.dot(self.up), p.dot(self.eye))
    }

    /// Pixels per metre on a plane parallel to the image at this depth.
    pub fn scale_at(self, depth: f32) -> f32 {
        match self.distance {
            Some(d) => self.scale / (1. - depth / d),
            None => self.scale,
        }
    }

    fn pixel(self, x: u32, y: u32, offset: Vec2) -> Vec2 {
        let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) + offset + self.jitter;
        Vec2::new(
            p.x - self.width as f32 * 0.5,
            self.height as f32 * 0.5 - p.y,
        )
    }

    /// Unit vector from the sample to the camera in its orthonormal basis.
    pub fn toward_eye(self, x: u32, y: u32, offset: Vec2) -> Vec3 {
        match self.distance {
            None => Vec3::Z,
            Some(d) => (-self.pixel(x, y, offset) / (self.scale * d))
                .extend(1.)
                .normalize(),
        }
    }

    /// Z remains in metres relative to the target, increasing toward the eye.
    pub fn project(self, world: Vec3) -> Vec3 {
        let p = self.to_view(world - self.center);
        let scale = self.scale_at(p.z);
        Vec3::new(
            self.width as f32 * 0.5 + p.x * scale - self.jitter.x,
            self.height as f32 * 0.5 - p.y * scale - self.jitter.y,
            p.z,
        )
    }

    pub fn unproject(self, x: u32, y: u32, depth: f32) -> Vec3 {
        let at = self.pixel(x, y, Vec2::ZERO) / self.scale_at(depth);
        self.center + self.to_world(at.extend(depth))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub face: u32,
    pub depth: f32,
    pub edge: bool,
    pub uv: [u16; 2],
}

impl Hit {
    pub fn visible(self) -> bool {
        self.depth.is_finite()
    }
}

pub(super) struct Face {
    pub part: usize,
    pub triangle: usize,
    pub normal: Vec3,
}

pub(super) struct Raster {
    pub view: View,
    pub hits: Vec<Hit>,
    pub faces: Vec<Face>,
}

impl Raster {
    pub fn new(scene: &Scene, view: View) -> Result<Self> {
        let empty = Hit {
            face: 0,
            depth: f32::NEG_INFINITY,
            edge: false,
            uv: [0; 2],
        };
        let mut raster = Self {
            view,
            hits: vec![empty; (view.width * view.height) as usize],
            faces: vec![],
        };
        // A triangle count alone does not bound work on overlapping full-screen faces.
        let mut budget = 128_000_000u64;
        for (part, object) in scene.parts.iter().enumerate() {
            let Some(mesh) = &object.mesh else { continue };
            let vertices: Vec<_> = mesh
                .positions
                .iter()
                .map(|&xyz| view.project(xyz.into()))
                .collect();
            if vertices
                .iter()
                .any(|v| !v.is_finite() || view.distance.is_some_and(|d| v.z >= 0.9999 * d))
            {
                return Err(Error::precondition(
                    "invalid projected geometry, check camera distance and span",
                )
                .with_target(&object.id));
            }
            for (triangle, &indices) in mesh.indices.iter().enumerate() {
                let [i, j, k] = indices.map(|i| i as usize);
                if i.max(j).max(k) >= vertices.len() {
                    return Err(err!("invalid triangle {triangle} in part {}", object.id));
                }
                let [a, b, c] = [vertices[i], vertices[j], vertices[k]];
                let [p, q, r] = [i, j, k].map(|idx| Vec3::from(mesh.positions[idx]));
                let normal = (q - p).cross(r - p).normalize_or_zero();
                let face = Face {
                    part,
                    triangle,
                    normal,
                };
                raster.draw([a, b, c], face, &mut budget)?;
            }
        }
        Ok(raster)
    }

    fn draw(&mut self, [a, b, c]: [Vec3; 3], face: Face, budget: &mut u64) -> Result<()> {
        let lo = a.min(b).min(c).truncate().floor().max(Vec2::ZERO);
        let hi = a
            .max(b)
            .max(c)
            .truncate()
            .ceil()
            .min(Vec2::new(self.view.width as f32, self.view.height as f32));
        if lo.x >= hi.x || lo.y >= hi.y {
            return Ok(());
        }
        let [x0, y0] = lo.as_uvec2().to_array();
        let [x1, y1] = hi.as_uvec2().to_array();
        // A thin projected face can involve large, nearly cancelling
        // terms. Evaluate its edge equations in double precision so coverage
        // at shared edges does not depend on which vertex is first.
        let [a, b, c] = [a, b, c].map(|p| p.as_dvec3());
        let area = (b - a).truncate().perp_dot((c - a).truncate());
        if !area.is_finite() {
            return Err(vre_core::Error::range(
                "projection overflow, reduce zoom or increase span",
            ));
        }
        if area.abs() < 1e-8 {
            return Ok(());
        }

        // Barycentric coordinates are affine in screen space. Their gradient
        // lengths give the scale needed for a constant pixel wire width.
        let dx = DVec3::new(b.y - c.y, c.y - a.y, a.y - b.y) / area;
        let dy = DVec3::new(c.x - b.x, a.x - c.x, b.x - a.x) / area;
        let border = DVec3::new(dx.x.hypot(dy.x), dx.y.hypot(dy.y), dx.z.hypot(dy.z)) * 0.64;
        let z = DVec3::new(a.z, b.z, c.z);
        // Edge coverage stays in screen space. Depth and attributes use the
        // barycentric coordinates on the original triangle before projection.
        let reciprocal = self
            .view
            .distance
            .map(|d| (DVec3::splat(d as f64) - z).recip());
        let idx = self.faces.len() as u32;
        self.faces.push(face);
        for y in y0..y1 {
            let row = DVec3::X + dy * (y as f64 + 0.5 - a.y);
            // Clip each scanline against the three affine edge equations.
            // A long diagonal wire can cover a few pixels in a huge box.
            // Keep a one-pixel guard around the interval. The test below
            // remains authoritative for winding, edges and shared vertices.
            let (mut begin, mut end) = (x0, x1);
            if x1 - x0 > 12 {
                for k in 0..3 {
                    if dx[k] != 0. {
                        let cut = a.x - 0.5 - (row[k] + 1e-6) / dx[k];
                        if dx[k] > 0. {
                            begin = begin.max(cut.floor() as u32);
                        } else {
                            end = end.min((cut.ceil() + 1.) as u32);
                        }
                    }
                }
            }
            *budget = budget
                .checked_sub(1 + u64::from(end.saturating_sub(begin)))
                .ok_or_else(|| {
                    vre_core::Error::limit(
                        "raster work limit exceeded, reduce resolution or overlapping geometry",
                    )
                })?;
            for x in begin..end {
                let weights = row + dx * (x as f64 + 0.5 - a.x);
                if weights.min_element() < -1e-6 {
                    continue;
                }
                let surface = match reciprocal {
                    Some(inv) => {
                        let w = weights.max(DVec3::ZERO) * inv;
                        w / w.element_sum()
                    }
                    None => weights,
                };
                let depth = surface.dot(z) as f32;
                let old = &mut self.hits[(y * self.view.width + x) as usize];
                if depth > old.depth {
                    *old = Hit {
                        face: idx,
                        depth,
                        edge: weights.cmplt(border).any(),
                        uv: [surface.y, surface.z].map(|x| (x * 65535. + 0.5) as u16),
                    };
                }
            }
        }
        Ok(())
    }
}
