//! Face-averaged diffuse ambient accessibility in the static GLB UV atlas.
use super::{Bounds, chart_side, layout, triangle};
use glam::DVec3;
use vre_core::Scene;

const RAYS: usize = 16;
const MAX_FACES: usize = 65_536;

struct Face {
    tile: usize,
    origin: DVec3,
    e1: DVec3,
    e2: DVec3,
    bounds: Bounds,
}

impl Face {
    fn new(tile: usize, [a, b, c]: [DVec3; 3]) -> Self {
        Self {
            tile,
            origin: a,
            e1: b - a,
            e2: c - a,
            bounds: Bounds {
                min: a.min(b).min(c),
                max: a.max(b).max(c),
            },
        }
    }

    // Two-sided Möller–Trumbore test. Open surfaces can cast shadows too.
    fn blocks(&self, ray: &Ray) -> bool {
        let p = ray.direction.cross(self.e2);
        let det = self.e1.dot(p);
        if det == 0.0 {
            return false;
        }
        let offset = ray.start - self.origin;
        let u = offset.dot(p) / det;
        if !(0.0..=1.0).contains(&u) {
            return false;
        }
        let q = offset.cross(self.e1);
        let v = ray.direction.dot(q) / det;
        if v < 0.0 || u + v > 1.0 {
            return false;
        }
        let t = self.e2.dot(q) / det;
        t > ray.bias && t <= ray.distance
    }
}

struct Ray {
    start: DVec3,
    direction: DVec3,
    inverse: DVec3,
    distance: f64,
    bias: f64,
}

impl Ray {
    fn intersects(&self, bounds: Bounds) -> bool {
        let mut near = self.bias;
        let mut far = self.distance;
        for axis in 0..3 {
            let origin = self.start[axis];
            let lo = bounds.min[axis] - origin;
            let hi = bounds.max[axis] - origin;
            if self.direction[axis] == 0.0 {
                if lo > 0.0 || hi < 0.0 {
                    return false;
                }
                continue;
            }
            let a = lo * self.inverse[axis];
            let b = hi * self.inverse[axis];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return false;
            }
        }
        true
    }
}

// Median splits bound depth even on coincident input. Faces are rearranged in
// place during construction but keep their original, scene-wide tile numbers.
struct Tree {
    bounds: Bounds,
    children: Option<Box<[Tree; 2]>>,
}

impl Tree {
    fn build(faces: &mut [Face]) -> Self {
        let bounds = faces.iter().fold(faces[0].bounds, |b, f| b.union(f.bounds));
        let children = (faces.len() > 6).then(|| {
            let axis = (bounds.max - bounds.min).max_position();
            let key = |f: &Face| f.bounds.min[axis] + f.bounds.max[axis];
            let mid = faces.len() / 2;
            faces.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (left, right) = faces.split_at_mut(mid);
            Box::new([Self::build(left), Self::build(right)])
        });
        Self { bounds, children }
    }

    fn blocked(
        &self,
        faces: &[Face],
        tile: usize,
        ray: &Ray,
        budget: &mut usize,
    ) -> Result<bool, String> {
        if !ray.intersects(self.bounds) {
            return Ok(false);
        }
        if let Some(children) = &self.children {
            let (left, right) = faces.split_at(faces.len() / 2);
            return Ok(children[0].blocked(left, tile, ray, budget)?
                || children[1].blocked(right, tile, ray, budget)?);
        }
        *budget = budget
            .checked_sub(faces.len())
            .ok_or("AO traversal budget exceeded; reduce overlapping geometry")?;
        Ok(faces.iter().any(|f| f.tile != tile && f.blocks(ray)))
    }
}

// Equal-area disk samples projected onto the positive hemisphere have cosine
// density. Reuse an identical sequence in each face's local tangent frame.
fn hemisphere() -> [DVec3; RAYS] {
    std::array::from_fn(|i| {
        let r2 = (i as f64 + 0.5) / RAYS as f64;
        let (s, c) = (2.399_963_229_728_653 * i as f64).sin_cos();
        DVec3::new(r2.sqrt() * c, r2.sqrt() * s, (1.0 - r2).sqrt())
    })
}

/// Produce a linear 8-bit grayscale PNG for the same evaluated scene as
/// [super::glb]. Each UV tile contains its triangle's accessibility estimate.
/// White is fully exposed. Distance is a finite positive cutoff in metres.
pub fn bake_ao(scene: &Scene, size: u32, distance: f32) -> Result<Vec<u8>, String> {
    if !size.is_power_of_two() || !(256..=4096).contains(&size) {
        return Err("AO size must be a power of two from 256 through 4096".into());
    }
    if !distance.is_finite() || distance <= 0.0 {
        return Err("AO distance must be a finite positive metre value".into());
    }
    let count = layout(scene)?.triangles;
    if !(1..=MAX_FACES).contains(&count) {
        return Err(format!("AO requires 1..={MAX_FACES} triangles"));
    }
    let side = chart_side(count);
    let width = size as usize;
    if width < 2 * side {
        return Err("increase AO size to allow at least 2 pixels per UV tile".into());
    }
    let mut faces = Vec::with_capacity(count);
    for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
        for &face in &mesh.indices {
            faces.push(Face::new(faces.len(), triangle(mesh, face)));
        }
    }
    let tree = Tree::build(&mut faces);
    let directions = hemisphere();
    let mut tiles = vec![255; side * side];
    // Bound worst-case work for pathological overlapping triangle soups.
    let mut budget = 128_000_000;
    for face in &faces {
        let normal = face.e1.cross(face.e2).normalize();
        let tangent = face.e1.normalize();
        let bitangent = normal.cross(tangent);
        let start = face.origin + (face.e1 + face.e2) / 3.0;
        let bias =
            32.0 * f64::EPSILON * (start.abs().max_element() + face.e1.length() + face.e2.length());
        let mut visible = 0;
        for sample in directions {
            let direction = tangent * sample.x + bitangent * sample.y + normal * sample.z;
            let ray = Ray {
                start,
                direction,
                inverse: direction.recip(),
                distance: distance.into(),
                bias,
            };
            if !tree.blocked(&faces, face.tile, &ray, &mut budget)? {
                visible += 1
            }
        }
        tiles[face.tile] = ((visible * 255 + RAYS / 2) / RAYS) as u8;
    }
    // Sample at pixel centres so non-divisible dimensions still match UVs.
    let coord = |p: usize| (2 * p + 1) * side / (2 * width);
    let mut pixels = vec![0; width * width];
    for (y, row) in pixels.chunks_exact_mut(width).enumerate() {
        let base = coord(y) * side;
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = tiles[base + coord(x)]
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, size, size);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(bytes)
}
