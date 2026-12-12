//! Face-averaged diffuse ambient accessibility in the static GLB UV atlas.
use super::{Bounds, chart_side, layout, triangle};
use glam::DVec3;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use vre_core::{Result, Scene};

const RAYS: usize = 16;
// Bound traversal costs per spatially adjacent batch, including internal
// nodes. A pathological patch cannot spend the rest of the scene's budget.
const BATCH: usize = 512;
const TESTS_PER_RAY: usize = 256;
const COST_LIMIT: &str =
    "AO traversal budget exceeded; reduce overlapping geometry or ray distance";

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

// A binned surface-area heuristic separates large sheets from dense
// ornamentation. A strict depth cap falls back to median splits for extreme
// distributions, including coincident triangles.
#[derive(Clone, Copy)]
struct Bin {
    bounds: Bounds,
    count: usize,
}

impl Bin {
    const EMPTY: Self = Self {
        bounds: Bounds {
            min: DVec3::splat(f64::INFINITY),
            max: DVec3::splat(f64::NEG_INFINITY),
        },
        count: 0,
    };

    fn merge(self, other: Self) -> Self {
        Self {
            bounds: self.bounds.union(other.bounds),
            count: self.count + other.count,
        }
    }

    fn cost(self) -> f64 {
        let d = self.bounds.max - self.bounds.min;
        (d.x * d.y + d.y * d.z + d.z * d.x) * self.count as f64
    }
}

fn partition(faces: &[Face], bounds: Bounds, depth: usize) -> (usize, usize) {
    const N: usize = 8;
    let mut best = ((bounds.max - bounds.min).max_position(), faces.len() / 2);
    if depth >= 24 || faces.len() < 12 {
        return best;
    }
    let mut bins = [[Bin::EMPTY; N]; 3];
    let span = bounds.max - bounds.min;
    for face in faces {
        let middle = (face.bounds.min + face.bounds.max) * 0.5;
        for axis in 0..3 {
            if span[axis] == 0. {
                continue;
            }
            let t = (middle[axis] - bounds.min[axis]) / span[axis];
            let idx = ((t * N as f64) as usize).min(N - 1);
            let bin = &mut bins[axis][idx];
            bin.bounds = bin.bounds.union(face.bounds);
            bin.count += 1;
        }
    }

    let mut min_cost = f64::INFINITY;
    for (axis, bins) in bins.iter().enumerate() {
        let mut suffix = [Bin::EMPTY; N];
        for i in (0..N - 1).rev() {
            suffix[i] = suffix[i + 1].merge(bins[i + 1]);
        }
        let mut left = Bin::EMPTY;
        for (i, &right) in suffix.iter().enumerate() {
            left = left.merge(bins[i]);
            if left.count == 0 || right.count == 0 {
                continue;
            }
            let cost = left.cost() + right.cost();
            if cost < min_cost {
                best = (axis, left.count);
                min_cost = cost;
            }
        }
    }
    best
}

struct Tree {
    bounds: Bounds,
    children: Option<(usize, Box<[Tree; 2]>)>,
}

impl Tree {
    fn build(faces: &mut [Face], depth: usize) -> Self {
        let bounds = faces.iter().fold(faces[0].bounds, |b, f| b.union(f.bounds));
        let children = (faces.len() > 6).then(|| {
            let (axis, mid) = partition(faces, bounds, depth);
            let key = |f: &Face| f.bounds.min[axis] + f.bounds.max[axis];
            faces.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (left, right) = faces.split_at_mut(mid);
            (
                mid,
                Box::new([Self::build(left, depth + 1), Self::build(right, depth + 1)]),
            )
        });
        Self { bounds, children }
    }

    fn blocked(&self, faces: &[Face], tile: usize, ray: &Ray, budget: &mut usize) -> Result<bool> {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| vre_core::Error::limit(COST_LIMIT))?;
        if !ray.intersects(self.bounds) {
            return Ok(false);
        }
        if let Some((mid, children)) = &self.children {
            let (left, right) = faces.split_at(*mid);
            return Ok(children[0].blocked(left, tile, ray, budget)?
                || children[1].blocked(right, tile, ray, budget)?);
        }
        *budget = budget
            .checked_sub(faces.len())
            .ok_or_else(|| vre_core::Error::limit(COST_LIMIT))?;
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

fn estimate(
    face: &Face,
    faces: &[Face],
    tree: &Tree,
    directions: &[DVec3; RAYS],
    distance: f32,
    budget: &mut usize,
) -> Result<u8> {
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
        if !tree.blocked(faces, face.tile, &ray, budget)? {
            visible += 1
        }
    }
    Ok(((visible * 255 + RAYS / 2) / RAYS) as u8)
}

// Thread boundaries always align with whole batches. In particular neither
// floating point reductions nor budget decisions depend on the CPU count.
fn trace(faces: &[Face], tree: &Tree, distance: f32, workers: usize) -> Result<Vec<u8>> {
    let directions = &hemisphere();
    let mut estimates = vec![0; faces.len()];
    let span = faces.len().div_ceil(BATCH * workers) * BATCH;
    let failed = &AtomicBool::new(false);
    thread::scope(|scope| {
        let mut jobs = Vec::new();
        for (src, dst) in faces.chunks(span).zip(estimates.chunks_mut(span)) {
            jobs.push(scope.spawn(move || {
                for (group, output) in src.chunks(BATCH).zip(dst.chunks_mut(BATCH)) {
                    if failed.load(Ordering::Relaxed) {
                        break;
                    }
                    // Round up tiny tails so one surface at a batch boundary
                    // has some headroom for local concentrations of triangles.
                    let mut budget = group.len().max(64) * RAYS * TESTS_PER_RAY;
                    for (face, value) in group.iter().zip(output) {
                        *value = estimate(face, faces, tree, directions, distance, &mut budget)
                            .inspect_err(|_| failed.store(true, Ordering::Relaxed))?;
                    }
                }
                Ok::<_, vre_core::Error>(())
            }));
        }
        for job in jobs {
            job.join()
                .map_err(|_| vre_core::Error::internal("AO worker failed"))??;
        }
        Ok::<_, vre_core::Error>(())
    })?;
    Ok(estimates)
}

fn atlas_side(count: usize, width: usize) -> Result<usize> {
    if count == 0 {
        return Err(vre_core::Error::precondition(
            "AO requires at least one triangle",
        ));
    }
    let side = chart_side(count);
    if width < 2 * side {
        let minimum = (2 * side).next_power_of_two();
        return Err(vre_core::Error::range(format!(
            "increase AO size to {minimum} or more to allow at least 2 pixels per UV tile for {count} triangles"
        ))
        .with_details(serde_json::json!({"minimum_size": minimum})));
    }
    Ok(side)
}

/// Produce a linear 8-bit grayscale PNG for the same evaluated scene as
/// [super::glb]. Each UV tile contains its triangle's accessibility estimate.
/// White is fully exposed. Distance is a finite positive cutoff in metres.
pub fn bake_ao(scene: &Scene, size: u32, distance: f32) -> Result<Vec<u8>> {
    if !size.is_power_of_two() || !(256..=4096).contains(&size) {
        return Err("AO size must be a power of two from 256 through 4096".into());
    }
    if !distance.is_finite() || distance <= 0.0 {
        return Err("AO distance must be a finite positive metre value".into());
    }
    let count = layout(scene)?.triangles;
    let width = size as usize;
    let side = atlas_side(count, width)?;
    let mut faces = Vec::with_capacity(count);
    for mesh in scene.parts.iter().filter_map(|p| p.mesh.as_ref()) {
        for &face in &mesh.indices {
            faces.push(Face::new(faces.len(), triangle(mesh, face)));
        }
    }
    let tree = Tree::build(&mut faces, 0);
    let mut tiles = vec![255; side * side];
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    let estimates = trace(&faces, &tree, distance, workers)?;
    for (face, value) in faces.iter().zip(estimates) {
        tiles[face.tile] = value;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_atlases_report_the_smallest_usable_size() {
        for width in [256, 512, 1024] {
            let capacity = width * width / 4;
            assert_eq!(atlas_side(capacity, width).unwrap(), width / 2);
            assert!(
                atlas_side(capacity + 1, width)
                    .unwrap_err()
                    .message
                    .contains(&(width * 2).to_string())
            );
        }
        assert_eq!(atlas_side(500_000, 2048).unwrap(), 708);
    }

    fn patch(index: usize, p: DVec3) -> Face {
        Face::new(index, [p, p + DVec3::X, p + DVec3::Y])
    }

    #[test]
    fn parallel_batches_match_the_single_worker_even_with_a_short_tail() {
        let mut faces: Vec<_> = (0..BATCH * 3 + 2)
            .map(|i| {
                let origin = DVec3::new(3.0 * (i / 2) as f64, 0., 0.01 * (i % 2) as f64);
                patch(i, origin)
            })
            .collect();
        let tree = Tree::build(&mut faces, 0);
        let reference = trace(&faces, &tree, 0.2, 1).unwrap();
        assert_eq!(trace(&faces, &tree, 0.2, 4).unwrap(), reference);
        for (face, value) in faces.iter().zip(reference) {
            assert_eq!(value, if face.tile % 2 == 0 { 0 } else { 255 });
        }
    }

    #[test]
    fn traversal_counts_misses_and_aborts_pathological_overlap() {
        // Tilt the overlapping planes so every ray starts inside their box.
        let mut faces: Vec<_> = (0..256)
            .map(|i| Face::new(i, [DVec3::ZERO, DVec3::X, DVec3::Y + DVec3::Z]))
            .collect();
        let tree = Tree::build(&mut faces, 0);
        let ray = Ray {
            start: DVec3::splat(2.),
            direction: DVec3::Z,
            inverse: DVec3::Z.recip(),
            distance: 1.,
            bias: 0.,
        };
        let mut budget = 1;
        assert!(!tree.blocked(&faces, 0, &ray, &mut budget).unwrap());
        assert_eq!(budget, 0);
        let error = trace(&faces, &tree, 0.2, 1).unwrap_err();
        assert_eq!(error.message, COST_LIMIT);
        assert_eq!(error.code, vre_core::ErrorCode::LimitExceeded);
    }
}
