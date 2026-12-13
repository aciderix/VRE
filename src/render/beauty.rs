//! Presentation pass. Shade subpixel samples in linear light and keep the
//! original center raster for picking. No meshes, lights or backdrops are
//! injected into the editable scene or its export.
use super::{Camera, Raster, View, crystal::Crystal, rgb};
use glam::{Vec2, Vec3, Vec4};
use vre_core::{Material, Result, Scene};

struct Finish<'a> {
    base: Vec3,
    crystal: Option<Crystal>,
    material: &'a Material,
    normals: Option<Vec<[Vec3; 3]>>,
}

struct Rig<'a> {
    finishes: Vec<Finish<'a>>,
    key: Vec3,
    shadow: Raster,
    disk: [Vec2; 32],
    extent: f32,
    ground: Option<f32>,
}

impl<'a> Rig<'a> {
    fn new(scene: &'a Scene, view: View, settings: &Camera) -> Result<Self> {
        let key = Vec3::from(settings.key_light).normalize();
        let direction = view.to_world(key);
        let resolution = (2 * view.width.max(view.height)).clamp(128, 2048);
        let camera = Camera {
            yaw: direction.x.atan2(direction.z).to_degrees(),
            pitch: direction.y.clamp(-1., 1.).asin().to_degrees(),
            width: resolution,
            height: resolution,
            ..Default::default()
        };
        let light = View::new(scene, &camera)?;
        let mut shadow = Raster::new(scene, light)?;
        shadow.faces = vec![];
        let extent = resolution as f32 / light.scale;
        let finishes = scene
            .parts
            .iter()
            .map(|p| Finish {
                base: Vec3::from(p.material.color).powf(2.2),
                crystal: p
                    .mesh
                    .as_ref()
                    .filter(|_| p.material.transmission > 0.)
                    .map(Crystal::new),
                material: &p.material,
                normals: p
                    .mesh
                    .as_ref()
                    .filter(|_| p.material.smooth)
                    .map(crate::normals::smooth),
            })
            .collect();
        let disk = std::array::from_fn(|i| {
            let r = (i as f32 + 0.5) / 32.;
            Vec2::from_angle(i as f32 * 2.3999631) * (r * r)
        });
        let ground = (settings.ground_shadow
            && !settings.transparent
            && direction.y > 0.02
            && view.eye.y > 0.005)
            .then(|| {
                scene
                    .parts
                    .iter()
                    .filter_map(|p| p.mesh.as_ref())
                    .flat_map(|m| m.positions.iter())
                    .map(|p| p[1])
                    .fold(f32::INFINITY, f32::min)
            });
        Ok(Self {
            finishes,
            key,
            shadow,
            disk,
            extent,
            ground,
        })
    }

    // Compare each tap against the projected triangle plane, so oblique
    // polygons can receive contact shadows without striping.
    fn visibility(&self, point: Vec3, normal: Vec3) -> f32 {
        let view = self.shadow.view;
        let p = view.project(point);
        let n = view.to_view(normal);
        let slope = if n.z.abs() < 0.07 {
            Vec2::ZERO
        } else {
            -n.truncate() / n.z
        };
        let radius = 0.0016 * view.width as f32 + 0.75;
        let mut sum = 0.;
        let mut weight = 0.;
        let ix = p.x.floor() as i32;
        let iy = p.y.floor() as i32;
        let r = radius.ceil() as i32;
        for y in (iy - r).max(0)..=(iy + r).min(view.height as i32 - 1) {
            for x in (ix - r).max(0)..=(ix + r).min(view.width as i32 - 1) {
                let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - p.truncate();
                let w = (1. - d.length_squared() / (radius * radius)).max(0.);
                let delta = Vec2::new(d.x, -d.y).dot(slope);
                let z = p.z + (delta + 0.16) / view.scale;
                let sample = self.shadow.hits[(y as u32 * view.width + x as u32) as usize];
                weight += w;
                if sample.depth <= z {
                    sum += w;
                }
            }
        }
        if weight > 0. { sum / weight } else { 1. }
    }

    // Screen-space near-field visibility. Depth discontinuities further
    // than the local sampling radius cannot cast a dark fringe.
    fn accessibility(&self, raster: &Raster, x: i32, y: i32, depth: f32, n: Vec3) -> f32 {
        let v = raster.view;
        let scale = v.scale_at(depth);
        let radius = (self.extent * scale * 0.055).clamp(6., 180.);
        let center = v.unproject(x as u32, y as u32, depth);
        let mut sum = 0.;
        for (i, d) in self.disk.iter().enumerate() {
            let [dx, dy] = (*d * radius + d.normalize() * 1.4)
                .round()
                .as_ivec2()
                .to_array();
            let (sx, sy) = ((x + dx) as u32, (y + dy) as u32);
            if sx >= v.width || sy >= v.height {
                continue;
            }
            let z = raster.hits[(sy * v.width + sx) as usize].depth;
            if !z.is_finite() {
                continue;
            }
            let p = if v.distance.is_some() {
                v.to_view(v.unproject(sx, sy, z) - center) * scale
            } else {
                Vec3::new(dx as f32, -(dy as f32), (z - depth) * scale)
            };
            let d2 = p.length_squared();
            if d2 < radius * radius && d2 > 0. {
                let cos = n.dot(p) / d2.sqrt();
                let falloff = 1. - d2 / (radius * radius);
                sum += (cos - 0.055).max(0.) * falloff * (1. - i as f32 / 64.);
            }
        }
        (1. - sum * (2.6 / 32.)).clamp(0.10, 1.).powi(2)
    }

    fn shade(&self, raster: &Raster, index: usize) -> Vec3 {
        let v = raster.view;
        let x = index as u32 % v.width;
        let y = index as u32 / v.width;
        let hit = raster.hits[index];
        if !hit.visible() {
            let d = Vec2::new(
                x as f32 / v.width as f32 - 0.5,
                y as f32 / v.height as f32 - 0.52,
            );
            let t = (-4.2 * d.length_squared()).exp();
            let backdrop = Vec3::new(0.005, 0.007, 0.012) + t * Vec3::new(0.041, 0.048, 0.066);
            if let Some(y0) = self.ground {
                let p = v.unproject(x, y, 0.);
                let ray = v.to_world(v.toward_eye(x, y, Vec2::ZERO));
                if ray.y <= 0.0001 || v.distance.is_some_and(|d| v.center.y + v.eye.y * d <= y0) {
                    return backdrop;
                }
                let floor = p + ray * ((y0 - p.y) / ray.y);
                let d2 = (floor - v.center).length_squared() / self.extent.powi(2);
                if d2 < 3. {
                    let distance = self.shadow.view.project(floor);
                    let light = self.shadow.view;
                    let radius = 0.013 * self.extent;
                    let mut blocked = 0.;
                    for d in self.disk {
                        let shift = (light.right * d.x + light.up * d.y) * radius;
                        let q = distance.truncate() + Vec2::new(d.x, -d.y) * (light.scale * radius);
                        if q.x >= 0.
                            && q.y >= 0.
                            && q.x < light.width as f32
                            && q.y < light.height as f32
                        {
                            let depth = self.shadow.hits
                                [(q.y as u32 * light.width + q.x as u32) as usize]
                                .depth;
                            let delta = depth - distance.z + shift.y / light.eye.y;
                            if delta > 0. {
                                blocked += 1. / (1. + delta * 4. / self.extent);
                            }
                        }
                    }
                    return backdrop
                        * (1. + (0.25 - 0.98 * blocked / 32.) * (1. - d2 / 3.).powi(3));
                }
            }
            return backdrop;
        }
        let point = v.unproject(x, y, hit.depth);
        let face = &raster.faces[hit.face as usize];
        let finish = &self.finishes[face.part];
        let mat = finish.material;
        let world_normal = match &finish.normals {
            Some(ns) => {
                let [b, c] = hit.uv.map(|i| i as f32 / 65535.);
                let [n0, n1, n2] = ns[face.triangle];
                (n0 * (1. - b - c) + n1 * b + n2 * c).normalize_or(face.normal)
            }
            None => face.normal,
        };
        let eye = v.toward_eye(x, y, Vec2::ZERO);
        let mut n = v.to_view(world_normal);
        if n.dot(eye) < 0. {
            n = -n;
        }
        let ao = self.accessibility(raster, x as i32, y as i32, hit.depth, n);
        let mut base = finish.base;
        let mut rough = mat.roughness;
        if mat.grain > 0. {
            // Fixed metre frequencies across zooms, rotations and crops.
            let p = point * 110.;
            let mottling = noise(p * 0.31) * 0.45 + noise(p * 1.7) * 0.35 + noise(p * 6.8) * 0.2;
            let fine = noise(p * 23.);
            let wear = (mottling + 0.34 * fine) * mat.grain;
            base *= (1. + 0.95 * wear).clamp(0.3, 1.6);
            rough = (rough + 0.31 * wear).clamp(0.025, 1.);
            let variation = Vec3::new(fine, noise(p * 19.), noise(p * 15.));
            n = (n + v.to_view(variation) * mat.grain * 0.115).normalize_or(n);
        }
        let ndl = n.dot(self.key).max(0.);
        let visibility = if ndl > 0. {
            self.visibility(point, face.normal)
        } else {
            0.
        };
        let direct = ndl * visibility;
        let gloss = 1. - rough;
        let cosine = n.dot(eye);
        let edge = (1. - cosine.clamp(0., 1.)).powi(4);
        let r = 2. * cosine * n - eye;
        let warm = Vec3::new(1.11, 0.99, 0.87);
        let cool = Vec3::new(0.64, 0.81, 1.1);
        let fresnel = Vec3::splat(0.042)
            .lerp(base, mat.metallic)
            .lerp(Vec3::ONE, edge * gloss);
        let fill =
            cool * (0.118 + 0.073 * n.y + 0.095 * n.x.max(0.)) + warm * (0.04 - 0.08 * n.y).max(0.);
        let diffuse = base * (1. - mat.metallic) * (fill * ao + warm * direct * 1.18);
        let rim = n.dot(Vec3::new(0.82, 0.52, -0.23)).max(0.).powi(3);
        let env = studio(r, rough, self.key, visibility);
        let spec = fresnel * env * (0.06 + 0.94 * ao);
        let bounce = base * mat.metallic * (0.075 * direct * warm + fill * 0.14 * ao);
        let reflection = spec + cool * rim * (0.085 + 0.58 * gloss * gloss);
        let mut light = (diffuse + bounce) * (0.48 + 0.52 * ao);
        if let Some(crystal) = &finish.crystal {
            // Trace through the same component. Open sheets and rays that
            // exceed the internal reflection budget fall back to the far dome.
            let ray = crystal.exit(point, -v.to_world(eye), v.to_world(n), face.triangle);
            let transmitted = ray.map(|d| v.to_view(d)).unwrap_or(-r);
            let back = studio(transmitted, rough * 0.65, self.key, 1.);
            let scatter = base
                * (0.028
                    + 2.4 * (-n.y + 0.035).max(0.).powi(2)
                    + 0.64 * back
                    + 0.12 * studio(-r, rough, self.key, 1.));
            light = light.lerp(scatter * (0.36 + 0.64 * ao), mat.transmission.sqrt());
        }
        light + reflection + finish.base * mat.emission * 2.2
    }
}

// A neutral overhead panel and two narrower strip lights, separated by
// dark flags. Roughness widens the reflections and softens their edges.
fn studio(r: Vec3, rough: f32, key: Vec3, visibility: f32) -> Vec3 {
    let gloss = 1. - rough;
    let soft = rough * rough;
    let panel = |direction: Vec3, spread: f32| {
        let width = spread + soft * 0.29;
        let x = (1. - r.dot(direction).min(1.)) / width;
        (spread / width) / (1. + x * x)
    };
    let top = panel(key, 0.023) * 13. * visibility;
    let rim = panel(Vec3::new(0.78, 0.42, -0.46), 0.018) * 10.;
    let strip = |x: f32, z: f32| {
        let width = 0.044 + soft * 0.41;
        let d = (r.x * z - r.z * x).abs() / width;
        (0.044 / width) * (r.x * x + r.z * z).max(0.) / (1. + d.powi(4))
    };
    let side = strip(-0.97, -0.24) * 5.5 + strip(0.91, 0.414) * 3.1;
    let sky = 0.024 + 0.23 * (r.y + 0.08).max(0.) + 0.13 * (-r.y - 0.5).max(0.);
    let floor = panel(Vec3::new(-0.31, -0.89, 0.33), 0.043) * 1.5;
    let cards =
        Vec3::new(1.04, 1., 0.92) * (top + floor) + Vec3::new(0.82, 0.91, 1.08) * (side + rim);
    Vec3::splat(sky + 0.09 * rough) + cards * (0.23 + 0.77 * gloss)
}

fn noise(p: Vec3) -> f32 {
    let [x, y, z] = p.floor().as_ivec3().to_array().map(|i| i as u32);
    let cell = |i: u32, j: u32, k: u32| {
        let mut n = x.wrapping_add(i).wrapping_mul(0x9e3779b9)
            ^ y.wrapping_add(j).wrapping_mul(0x1f123bb5)
            ^ z.wrapping_add(k).wrapping_mul(0x5f356495);
        n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
        (n ^ (n >> 15)) as f32 * (2. / u32::MAX as f32) - 1.
    };
    let f = p - p.floor();
    let t = f * f * (Vec3::splat(3.) - 2. * f);
    let plane = |k| {
        let line = |j| cell(0, j, k) * (1. - t.x) + cell(1, j, k) * t.x;
        line(0) * (1. - t.y) + line(1) * t.y
    };
    plane(0) * (1. - t.z) + plane(1) * t.z
}

fn display(value: Vec3) -> [u8; 3] {
    // Smooth highlight rolloff before the display transfer function.
    let x = value.max(Vec3::ZERO) * 0.68;
    let tone = x * (2.51 * x + Vec3::splat(0.03))
        / (x * (2.43 * x + Vec3::splat(0.59)) + Vec3::splat(0.14));
    rgb(tone.clamp(Vec3::ZERO, Vec3::ONE).powf(1. / 2.2))
}

pub(super) fn capture(scene: &Scene, center: &Raster, settings: &Camera) -> Result<Vec<u8>> {
    let rig = Rig::new(scene, center.view, settings)?;
    // Premultiplied linear radiance in xyz, total sample weight in w.
    let mut sum = vec![Vec4::ZERO; center.hits.len()];
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    let size = sum.len().div_ceil(threads);
    const OFFSETS: [(f32, f32); 4] = [
        (-0.375, -0.125),
        (0.125, -0.375),
        (0.375, 0.125),
        (-0.125, 0.375),
    ];
    for (dx, dy) in OFFSETS {
        let mut v = center.view;
        if v.distance.is_some() {
            // Shift the sample on the sensor, keeping a single pinhole.
            v.jitter = Vec2::new(dx, -dy);
        } else {
            v.center += (v.right * dx + v.up * dy) / v.scale;
        }
        let raster = Raster::new(scene, v)?;
        std::thread::scope(|scope| {
            for (i, chunk) in sum.chunks_mut(size).enumerate() {
                let (rig, raster) = (&rig, &raster);
                scope.spawn(move || {
                    for (j, pixel) in chunk.iter_mut().enumerate() {
                        let index = i * size + j;
                        if !settings.transparent || raster.hits[index].visible() {
                            *pixel += rig.shade(raster, index).extend(1.);
                        }
                    }
                });
            }
        });
    }
    let mut rgba = Vec::with_capacity(sum.len() * 4);
    let exposure = settings.exposure_ev.exp2();
    for pixel in sum {
        if pixel.w == 0. {
            rgba.extend_from_slice(&[0; 4]);
        } else {
            // PNG stores straight color. Normalize before applying the nonlinear
            // display curve to keep edge colors independent of the backdrop.
            rgba.extend_from_slice(&display(pixel.truncate() * (exposure / pixel.w)));
            rgba.push((255. * pixel.w / OFFSETS.len() as f32).round() as u8);
        }
    }
    Ok(rgba)
}
