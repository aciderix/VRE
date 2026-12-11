//! Headless reference renderer for the VRE scene viewport.
//!
//! The first implementation uses a deterministic CPU triangle rasterizer. Camera,
//! depth, and component picking can therefore be tested without a window or GPU.

use std::fmt;

use vre_core::{EntityId, Mat4, Vec3};
use vre_scene::Scene;

pub const MAX_VIEWPORT_PIXELS: usize = 2_097_152;
pub const MAX_VIEWPORT_DIMENSION: usize = 4_096;

/// Orbit camera using a Z-up world coordinate system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f64,
    pub pitch: f64,
    pub distance: f64,
    pub vertical_fov: f64,
}

impl Camera {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.72,
            pitch: 0.42,
            distance: 4.5,
            vertical_fov: std::f64::consts::FRAC_PI_4,
        }
    }

    /// Frames all mesh vertices using their complete scene-space transforms.
    pub fn frame_scene(&mut self, scene: &Scene) {
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut found = false;
        for node in scene.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            let Ok(world) = scene.world_transform(node.id()) else {
                continue;
            };
            for vertex in mesh.vertices() {
                let p = world.transform_point(*vertex);
                if !p.is_finite() {
                    continue;
                }
                found = true;
                min.x = min.x.min(p.x);
                min.y = min.y.min(p.y);
                min.z = min.z.min(p.z);
                max.x = max.x.max(p.x);
                max.y = max.y.max(p.y);
                max.z = max.z.max(p.z);
            }
        }
        if found {
            self.target = (min + max) * 0.5;
            let extent = max - min;
            let span = extent.x.max(extent.y).max(extent.z).max(0.1);
            self.distance =
                (span * 0.5 / (self.vertical_fov * 0.5).tan() * 2.2).clamp(0.25, 1_000_000.0);
        } else {
            self.target = Vec3::ZERO;
            self.distance = 4.5;
        }
    }

    pub fn orbit(&mut self, delta_yaw: f64, delta_pitch: f64) {
        if delta_yaw.is_finite() {
            self.yaw += delta_yaw;
        }
        if delta_pitch.is_finite() {
            self.pitch = (self.pitch + delta_pitch).clamp(-1.48, 1.48);
        }
    }

    pub fn pan(&mut self, delta_x: f64, delta_y: f64, viewport_height: usize) {
        if !delta_x.is_finite() || !delta_y.is_finite() || viewport_height == 0 {
            return;
        }
        let basis = self.basis();
        let scale = 2.0 * self.distance * (self.vertical_fov * 0.5).tan() / viewport_height as f64;
        self.target += basis.right * (-delta_x * scale) + basis.up * (delta_y * scale);
    }

    pub fn zoom(&mut self, scroll_delta: f64) {
        if scroll_delta.is_finite() {
            self.distance =
                (self.distance * (-scroll_delta * 0.0015).exp()).clamp(0.05, 1_000_000.0);
        }
    }

    #[must_use]
    pub fn project(&self, point: Vec3, width: usize, height: usize) -> Option<ProjectedPoint> {
        if width == 0 || height == 0 || !point.is_finite() {
            return None;
        }
        let basis = self.basis();
        let relative = point - basis.eye;
        let depth = relative.dot(basis.forward);
        if !depth.is_finite() || depth <= 0.01 {
            return None;
        }
        let focal = height as f64 * 0.5 / (self.vertical_fov * 0.5).tan();
        let x = width as f64 * 0.5 + relative.dot(basis.right) * focal / depth;
        let y = height as f64 * 0.5 - relative.dot(basis.up) * focal / depth;
        (x.is_finite() && y.is_finite()).then_some(ProjectedPoint { x, y, depth })
    }

    fn basis(&self) -> CameraBasis {
        let pitch = self.pitch.clamp(-1.48, 1.48);
        let distance = self.distance.max(0.05);
        let horizontal = pitch.cos() * distance;
        let eye = self.target
            + Vec3::new(
                horizontal * self.yaw.sin(),
                -horizontal * self.yaw.cos(),
                pitch.sin() * distance,
            );
        let forward = normalize(self.target - eye).unwrap_or(Vec3::new(0.0, 1.0, 0.0));
        let world_up = Vec3::new(0.0, 0.0, 1.0);
        let right = normalize(forward.cross(world_up)).unwrap_or(Vec3::new(1.0, 0.0, 0.0));
        let up = normalize(right.cross(forward)).unwrap_or(world_up);
        CameraBasis {
            eye,
            forward,
            right,
            up,
        }
    }
}

impl Default for Camera {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectedPoint {
    pub x: f64,
    pub y: f64,
    pub depth: f64,
}

#[derive(Clone, Copy)]
struct CameraBasis {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ViewMode {
    #[default]
    Solid,
    Wireframe,
    Normals,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportSettings {
    pub width: usize,
    pub height: usize,
    pub mode: ViewMode,
    pub selected: Option<EntityId>,
    pub show_grid: bool,
}

impl ViewportSettings {
    #[must_use]
    pub const fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            mode: ViewMode::Solid,
            selected: None,
            show_grid: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RenderStats {
    pub node_count: usize,
    pub mesh_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub covered_pixels: usize,
}

#[derive(Clone, Debug)]
pub struct ViewportFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pick_ids: Vec<Option<EntityId>>,
    pub stats: RenderStats,
}

impl ViewportFrame {
    #[must_use]
    pub fn entity_at(&self, x: usize, y: usize) -> Option<EntityId> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.pick_ids[y * self.width + x]
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RenderError {
    InvalidDimensions,
    ViewportTooLarge,
    InvalidScene(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions => {
                f.write_str("viewport dimensions must be positive and supported")
            }
            Self::ViewportTooLarge => {
                write!(f, "viewport exceeds the {MAX_VIEWPORT_PIXELS}-pixel limit")
            }
            Self::InvalidScene(message) => write!(f, "cannot render invalid scene: {message}"),
        }
    }
}
impl std::error::Error for RenderError {}

#[derive(Clone, Copy)]
struct RasterVertex {
    x: f64,
    y: f64,
    depth: f64,
}

/// Renders a scene to RGBA8 pixels with a depth buffer and component picking.
/// This is a reference backend for small and medium scenes, not the final GPU renderer.
pub fn render_scene(
    scene: &Scene,
    camera: &Camera,
    settings: ViewportSettings,
) -> Result<ViewportFrame, RenderError> {
    let (width, height) = (settings.width, settings.height);
    if width == 0
        || height == 0
        || width > MAX_VIEWPORT_DIMENSION
        || height > MAX_VIEWPORT_DIMENSION
    {
        return Err(RenderError::InvalidDimensions);
    }
    let pixels = width
        .checked_mul(height)
        .ok_or(RenderError::ViewportTooLarge)?;
    if pixels > MAX_VIEWPORT_PIXELS {
        return Err(RenderError::ViewportTooLarge);
    }
    scene
        .validate()
        .map_err(|e| RenderError::InvalidScene(e.to_string()))?;

    let mut rgba = vec![17_u8; pixels * 4];
    for alpha in rgba.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    let mut depth = vec![f64::INFINITY; pixels];
    let mut pick_ids = vec![None; pixels];
    let mut stats = RenderStats {
        node_count: scene.node_count(),
        ..RenderStats::default()
    };
    let covered_pixels;
    {
        let mut target = RenderTarget {
            width,
            height,
            rgba: &mut rgba,
            depth: &mut depth,
            pick_ids: &mut pick_ids,
        };
        if settings.show_grid {
            target.draw_grid(camera);
        }

        let light = normalize(Vec3::new(-0.45, -0.55, 0.72)).unwrap_or(Vec3::new(0.0, 0.0, 1.0));

        for node in scene.nodes() {
            let Some(mesh) = node.mesh() else { continue };
            let world: Mat4 = scene
                .world_transform(node.id())
                .map_err(|e| RenderError::InvalidScene(e.to_string()))?;
            stats.mesh_count += 1;
            stats.vertex_count += mesh.vertices().len();
            stats.triangle_count += mesh.triangles().len();

            let world_vertices: Vec<Vec3> = mesh
                .vertices()
                .iter()
                .map(|v| world.transform_point(*v))
                .collect();
            let projected: Vec<Option<RasterVertex>> = world_vertices
                .iter()
                .map(|v| {
                    camera.project(*v, width, height).map(|p| RasterVertex {
                        x: p.x,
                        y: p.y,
                        depth: p.depth,
                    })
                })
                .collect();

            let base = component_color(node.id().get());
            let selected = settings.selected == Some(node.id());
            for tri in mesh.triangles() {
                let (Some(a), Some(b), Some(c)) = (
                    projected[tri[0] as usize],
                    projected[tri[1] as usize],
                    projected[tri[2] as usize],
                ) else {
                    continue;
                };
                let pa = world_vertices[tri[0] as usize];
                let pb = world_vertices[tri[1] as usize];
                let pc = world_vertices[tri[2] as usize];
                let normal =
                    normalize((pb - pa).cross(pc - pa)).unwrap_or(Vec3::new(0.0, 0.0, 1.0));
                let color = match settings.mode {
                    ViewMode::Normals => normal_color(normal),
                    ViewMode::Wireframe => [36, 43, 54, 255],
                    ViewMode::Solid if selected => [229, 151, 77, 255],
                    ViewMode::Solid => lit_color(base, normal, light),
                };
                target.rasterize_triangle([a, b, c], color, node.id());
            }

            if settings.mode == ViewMode::Wireframe {
                let edge_color = if selected {
                    [255, 177, 88, 255]
                } else {
                    [177, 194, 211, 255]
                };
                for tri in mesh.triangles() {
                    let (Some(a), Some(b), Some(c)) = (
                        projected[tri[0] as usize],
                        projected[tri[1] as usize],
                        projected[tri[2] as usize],
                    ) else {
                        continue;
                    };
                    target.draw_depth_line(a, b, edge_color);
                    target.draw_depth_line(b, c, edge_color);
                    target.draw_depth_line(c, a, edge_color);
                }
            }
        }

        covered_pixels = target
            .pick_ids
            .iter()
            .filter(|entity| entity.is_some())
            .count();
    }
    stats.covered_pixels = covered_pixels;
    Ok(ViewportFrame {
        width,
        height,
        rgba,
        pick_ids,
        stats,
    })
}

fn normalize(v: Vec3) -> Option<Vec3> {
    if !v.is_finite() {
        return None;
    }
    let length = v.length_squared().sqrt();
    if !length.is_finite() || length <= 1.0e-12 {
        None
    } else {
        Some(v * (1.0 / length))
    }
}

fn component_color(id: u64) -> [u8; 3] {
    const COLORS: [[u8; 3]; 8] = [
        [151, 178, 202],
        [190, 145, 91],
        [124, 164, 146],
        [159, 143, 185],
        [190, 167, 119],
        [111, 153, 183],
        [188, 126, 111],
        [144, 168, 126],
    ];
    COLORS[(id as usize) % COLORS.len()]
}

fn lit_color(base: [u8; 3], normal: Vec3, light: Vec3) -> [u8; 4] {
    let factor = 0.28 + 0.72 * normal.dot(light).max(0.0);
    [
        (f64::from(base[0]) * factor).round().clamp(0.0, 255.0) as u8,
        (f64::from(base[1]) * factor).round().clamp(0.0, 255.0) as u8,
        (f64::from(base[2]) * factor).round().clamp(0.0, 255.0) as u8,
        255,
    ]
}

fn normal_color(n: Vec3) -> [u8; 4] {
    [
        ((n.x * 0.5 + 0.5) * 255.0).round() as u8,
        ((n.y * 0.5 + 0.5) * 255.0).round() as u8,
        ((n.z * 0.5 + 0.5) * 255.0).round() as u8,
        255,
    ]
}

fn edge(a: RasterVertex, b: RasterVertex, x: f64, y: f64) -> f64 {
    (x - a.x) * (b.y - a.y) - (y - a.y) * (b.x - a.x)
}

struct RenderTarget<'a> {
    width: usize,
    height: usize,
    rgba: &'a mut [u8],
    depth: &'a mut [f64],
    pick_ids: &'a mut [Option<EntityId>],
}

impl RenderTarget<'_> {
    fn rasterize_triangle(&mut self, vertices: [RasterVertex; 3], color: [u8; 4], id: EntityId) {
        let [a, b, c] = vertices;
        let area = edge(a, b, c.x, c.y);
        if !area.is_finite() || area.abs() < 1.0e-10 {
            return;
        }
        let min_x = a.x.min(b.x).min(c.x).floor().max(0.0) as usize;
        let max_x = a.x.max(b.x).max(c.x).ceil().min((self.width - 1) as f64) as usize;
        let min_y = a.y.min(b.y).min(c.y).floor().max(0.0) as usize;
        let max_y = a.y.max(b.y).max(c.y).ceil().min((self.height - 1) as f64) as usize;
        if min_x > max_x || min_y > max_y {
            return;
        }

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let sx = x as f64 + 0.5;
                let sy = y as f64 + 0.5;
                let w0 = edge(b, c, sx, sy) / area;
                let w1 = edge(c, a, sx, sy) / area;
                let w2 = edge(a, b, sx, sy) / area;
                if w0 < -1.0e-9 || w1 < -1.0e-9 || w2 < -1.0e-9 {
                    continue;
                }
                let reciprocal = w0 / a.depth + w1 / b.depth + w2 / c.depth;
                if reciprocal <= 0.0 || !reciprocal.is_finite() {
                    continue;
                }
                let z = 1.0 / reciprocal;
                let index = y * self.width + x;
                if z < self.depth[index] {
                    self.depth[index] = z;
                    self.pick_ids[index] = Some(id);
                    self.rgba[index * 4..index * 4 + 4].copy_from_slice(&color);
                }
            }
        }
    }

    fn draw_depth_line(&mut self, a: RasterVertex, b: RasterVertex, color: [u8; 4]) {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let steps = dx.abs().max(dy.abs()).ceil() as usize;
        if steps == 0 || steps > (self.width + self.height) * 4 {
            return;
        }
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let x = (a.x + dx * t).round() as isize;
            let y = (a.y + dy * t).round() as isize;
            if x < 0 || y < 0 || x >= self.width as isize || y >= self.height as isize {
                continue;
            }
            let reciprocal = (1.0 - t) / a.depth + t / b.depth;
            if reciprocal <= 0.0 {
                continue;
            }
            let z = 1.0 / reciprocal;
            let index = y as usize * self.width + x as usize;
            if z <= self.depth[index] + 0.002 {
                self.rgba[index * 4..index * 4 + 4].copy_from_slice(&color);
            }
        }
    }

    fn draw_grid(&mut self, camera: &Camera) {
        for tick in -12..=12 {
            let coordinate = f64::from(tick);
            let color = if tick == 0 {
                [57, 91, 112, 255]
            } else {
                [37, 45, 57, 255]
            };
            for axis in 0..2 {
                let (start, end) = if axis == 0 {
                    (
                        Vec3::new(coordinate, -12.0, 0.0),
                        Vec3::new(coordinate, 12.0, 0.0),
                    )
                } else {
                    (
                        Vec3::new(-12.0, coordinate, 0.0),
                        Vec3::new(12.0, coordinate, 0.0),
                    )
                };
                let (Some(a), Some(b)) = (
                    camera.project(start, self.width, self.height),
                    camera.project(end, self.width, self.height),
                ) else {
                    continue;
                };
                self.draw_grid_line(
                    RasterVertex {
                        x: a.x,
                        y: a.y,
                        depth: a.depth,
                    },
                    RasterVertex {
                        x: b.x,
                        y: b.y,
                        depth: b.depth,
                    },
                    color,
                );
            }
        }
    }

    fn draw_grid_line(&mut self, a: RasterVertex, b: RasterVertex, color: [u8; 4]) {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let steps = dx.abs().max(dy.abs()).ceil() as usize;
        if steps == 0 || steps > (self.width + self.height) * 4 {
            return;
        }
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let x = (a.x + dx * t).round() as isize;
            let y = (a.y + dy * t).round() as isize;
            if x < 0 || y < 0 || x >= self.width as isize || y >= self.height as isize {
                continue;
            }
            let reciprocal = (1.0 - t) / a.depth + t / b.depth;
            if reciprocal <= 0.0 {
                continue;
            }
            let z = 1.0 / reciprocal;
            let index = y as usize * self.width + x as usize;
            if z < self.depth[index] {
                self.depth[index] = z;
                self.rgba[index * 4..index * 4 + 4].copy_from_slice(&color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::Transform;
    use vre_geometry::Mesh;
    use vre_scene::Scene;

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero identifier")
    }

    fn sample_scene() -> Scene {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(id(2), "test asset", Transform::IDENTITY)
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "test mesh",
                Transform::IDENTITY,
                Mesh::cuboid(Vec3::new(1.0, 1.0, 1.0)).expect("mesh"),
            )
            .expect("component");
        scene
    }

    #[test]
    fn projection_places_target_at_viewport_center() {
        let camera = Camera {
            target: Vec3::new(2.0, 3.0, 4.0),
            ..Camera::default()
        };
        let p = camera.project(camera.target, 320, 200).expect("visible");
        assert!((p.x - 160.0).abs() < 1.0e-10);
        assert!((p.y - 100.0).abs() < 1.0e-10);
        assert!(p.depth > 0.0);
    }

    #[test]
    fn zoom_is_finite_and_clamped() {
        let mut camera = Camera::default();
        camera.zoom(1.0e9);
        assert!((camera.distance - 0.05).abs() < 1.0e-12);
        camera.zoom(-1.0e9);
        assert!(camera.distance <= 1_000_000.0);
    }

    #[test]
    fn rendering_produces_pixels_and_component_picking() {
        let scene = sample_scene();
        let mut camera = Camera::default();
        camera.frame_scene(&scene);
        let frame = render_scene(&scene, &camera, ViewportSettings::new(160, 120)).expect("render");
        assert_eq!(frame.rgba.len(), 160 * 120 * 4);
        assert_eq!(frame.stats.mesh_count, 1);
        assert_eq!(frame.stats.triangle_count, 12);
        assert!(frame.stats.covered_pixels > 0);
        assert!(frame.pick_ids.iter().any(|entity| *entity == Some(id(3))));
    }

    #[test]
    fn invalid_viewport_size_is_rejected() {
        let scene = sample_scene();
        assert!(matches!(
            render_scene(&scene, &Camera::default(), ViewportSettings::new(0, 120)),
            Err(RenderError::InvalidDimensions)
        ));
    }

    #[test]
    fn normal_mode_is_renderable() {
        let scene = sample_scene();
        let frame = render_scene(
            &scene,
            &Camera::default(),
            ViewportSettings {
                mode: ViewMode::Normals,
                ..ViewportSettings::new(96, 96)
            },
        )
        .expect("normal frame");
        assert!(frame.stats.covered_pixels > 0);
    }
}
