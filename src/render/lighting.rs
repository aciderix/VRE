//! A camera-relative studio rig for judging form under repeatable lighting.
//! Orthographic viewing and directional lights keep the BRDF constant per
//! flat face. A pinhole camera needs a separate reflection at each pixel.
use super::{Camera, Mode, Raster, View, rgb};
use glam::Vec3;
use vre_core::{Material, Result, Scene};

pub(super) struct Studio<'a> {
    scene: &'a Scene,
    key: Vec3,
    faces: Vec<Lighting>,
    shadow: Raster,
    clay: bool,
}

struct Lighting {
    key: Vec3,
    ambient: Vec3,
    bias: f32,
}

impl Lighting {
    fn new(surface: &Material, normal: Vec3, eye: Vec3, light: Vec3, clay: bool) -> Self {
        let n = if normal.dot(eye) < 0. {
            -normal
        } else {
            normal
        };
        let (color, metal, rough) = if clay {
            (Vec3::splat(0.52), 0., 0.74)
        } else {
            (
                Vec3::from(surface.color).powf(2.2),
                surface.metallic,
                surface.roughness,
            )
        };
        let diffuse = color * (1. - metal);
        let specular = Vec3::splat(0.04).lerp(color, metal);
        let gloss = 1. - rough;
        let cosine = n.dot(eye);
        let reflection = 2. * cosine * n - eye;
        let ndl = n.dot(light).clamp(0., 1.);
        // Broad sky and floor fill plus a pair of tall softboxes. The strip
        // reflections give polished surfaces a readable contour.
        let sky = (0.5 + 0.5 * reflection.y).clamp(0., 1.);
        let strips = (reflection.x.abs().powi(8) + 0.4 * reflection.y.max(0.).powi(6)) * gloss;
        let rim = (1. - cosine).powi(3);
        let env = 0.13 + 0.55 * sky * sky + 1.15 * strips + 0.38 * rim;
        let fill = 0.22 + 0.09 * n.y + 0.18 * n.x.max(0.);
        let cool = if clay {
            Vec3::ONE
        } else {
            Vec3::new(0.82, 0.93, 1.15)
        };
        let ambient = (diffuse * fill + specular * env) * cool + Vec3::splat(0.1 * rim * gloss);
        let exponent = 4. + gloss.powi(3) * 170.;
        let lobe = reflection.dot(light).clamp(0., 1.).powf(exponent);
        let warm = if clay {
            Vec3::ONE
        } else {
            Vec3::new(1.05, 1., 0.94)
        };
        let key = (diffuse + specular * (0.32 + lobe * (1. + 8. * gloss))) * ndl * warm;
        let bias = (1.15 * (1. - ndl * ndl).sqrt() / ndl.max(0.15)) + 0.12;
        Self { key, ambient, bias }
    }
}

impl<'a> Studio<'a> {
    pub fn new(scene: &'a Scene, raster: &Raster, mode: Mode) -> Result<Self> {
        let view = raster.view;
        let clay = mode == Mode::Clay;
        let key = Vec3::new(-0.49, 0.62, 0.66).normalize();
        let direction = view.to_world(key);
        let resolution = view.width.max(view.height).clamp(128, 1024);
        let camera = Camera {
            yaw: direction.x.atan2(direction.z).to_degrees(),
            pitch: direction.y.clamp(-1., 1.).asin().to_degrees(),
            width: resolution,
            height: resolution,
            ..Camera::default()
        };
        let shadow = Raster::new(scene, View::new(scene, &camera)?)?;
        let faces = if view.distance.is_some() {
            Vec::new()
        } else {
            raster
                .faces
                .iter()
                .map(|face| {
                    Lighting::new(
                        &scene.parts[face.part].material,
                        view.to_view(face.normal),
                        Vec3::Z,
                        key,
                        clay,
                    )
                })
                .collect()
        };
        Ok(Self {
            scene,
            key,
            faces,
            shadow,
            clay,
        })
    }

    fn visibility(&self, point: Vec3, bias: f32) -> f32 {
        let view = self.shadow.view;
        let p = view.project(point);
        let x = p.x.floor() as i32;
        let y = p.y.floor() as i32;
        let z = p.z + bias / view.scale;
        let mut visible = 0.;
        for j in y - 1..=y + 1 {
            for i in x - 1..=x + 1 {
                if i < 0
                    || i >= view.width as i32
                    || j < 0
                    || j >= view.height as i32
                    || self.shadow.hits[(j as u32 * view.width + i as u32) as usize].depth <= z
                {
                    visible += 1.;
                }
            }
        }
        visible / 9.
    }

    pub fn shade(&self, raster: &Raster, index: usize) -> [u8; 3] {
        let view = raster.view;
        let x = index as u32 % view.width;
        let y = index as u32 / view.width;
        let sample = raster.hits[index];
        if !sample.visible() {
            if self.clay {
                return [81; 3];
            }
            let u = x as f32 / view.width as f32 - 0.5;
            let v = y as f32 / view.height as f32 - 0.42;
            let t = (1. - 1.65 * (u * u + v * v)).max(0.).powi(2);
            return rgb(Vec3::new(0.032, 0.047, 0.082) + t * Vec3::new(0.125, 0.174, 0.213));
        }
        let point = view.unproject(x, y, sample.depth);
        let lit = if view.distance.is_some() {
            let face = &raster.faces[sample.face as usize];
            &Lighting::new(
                &self.scene.parts[face.part].material,
                view.to_view(face.normal),
                view.toward_eye(x, y, glam::Vec2::ZERO),
                self.key,
                self.clay,
            )
        } else {
            &self.faces[sample.face as usize]
        };
        let linear = lit.ambient + lit.key * self.visibility(point, lit.bias);
        // Roll off high radiance and approximate display gamma.
        let c = linear / (Vec3::splat(0.8) + 0.4 * linear);
        rgb(Vec3::new(c.x.sqrt(), c.y.sqrt(), c.z.sqrt()))
    }
}
