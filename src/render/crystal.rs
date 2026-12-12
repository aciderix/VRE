//! Single-part dielectric transport for the studio environment. The primary
//! raster fixes the entrance facet. Only the interior path needs ray queries.
use glam::Vec3;
use vre_core::Mesh;

const IOR: f32 = 1.55;
const MAX_REFLECTIONS: usize = 2;
const MAX_TESTS: usize = 384;

struct Facet {
    id: usize,
    origin: Vec3,
    e: Vec3,
    f: Vec3,
    normal: Vec3,
}

struct Ray {
    start: Vec3,
    dir: Vec3,
    inverse: Vec3,
    from: usize,
}

impl Ray {
    fn intersects(&self, lo: Vec3, hi: Vec3, mut far: f32) -> bool {
        let mut near = 0f32;
        for i in 0..3 {
            if self.dir[i] == 0. {
                if self.start[i] < lo[i] || self.start[i] > hi[i] {
                    return false;
                }
                continue;
            }
            let a = (lo[i] - self.start[i]) * self.inverse[i];
            let b = (hi[i] - self.start[i]) * self.inverse[i];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return false;
            }
        }
        true
    }

    fn distance(&self, facet: &Facet) -> Option<f32> {
        if facet.id == self.from {
            return None;
        }
        let p = self.dir.cross(facet.f);
        let det = facet.e.dot(p);
        if det == 0. {
            return None;
        }
        let offset = self.start - facet.origin;
        let u = offset.dot(p) / det;
        if !(-1e-6..=1.000001).contains(&u) {
            return None;
        }
        let q = offset.cross(facet.e);
        let v = self.dir.dot(q) / det;
        if v < -1e-6 || u + v > 1.000001 {
            return None;
        }
        let t = facet.f.dot(q) / det;
        (t > 0. && t.is_finite()).then_some(t)
    }
}

// Flat preorder BVH. Missing a box skips its entire subtree. Median splits
// keep construction depth logarithmic, even for coincident faces.
struct Node {
    lo: Vec3,
    hi: Vec3,
    skip: usize,
    first: usize,
    count: usize,
}

fn build(nodes: &mut Vec<Node>, facets: &mut [Facet], first: usize) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for face in facets.iter() {
        let a = face.origin;
        lo = lo.min(a).min(a + face.e).min(a + face.f);
        hi = hi.max(a).max(a + face.e).max(a + face.f);
    }
    let index = nodes.len();
    let leaf = facets.len() <= 4;
    nodes.push(Node {
        lo,
        hi,
        first,
        count: if leaf { facets.len() } else { 0 },
        skip: 0,
    });
    if !leaf {
        let axis = (hi - lo).max_position();
        let key = |f: &Facet| f.origin[axis] + (f.e[axis] + f.f[axis]) / 3.;
        let mid = facets.len() / 2;
        facets.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)).then(a.id.cmp(&b.id)));
        let (left, right) = facets.split_at_mut(mid);
        build(nodes, left, first);
        build(nodes, right, first + mid);
    }
    nodes[index].skip = nodes.len();
}

#[derive(Default)]
pub(super) struct Crystal {
    nodes: Vec<Node>,
    facets: Vec<Facet>,
}

impl Crystal {
    pub(super) fn new(mesh: &Mesh) -> Self {
        // Sheets and inconsistent shells lack a well-defined inside. Let
        // their caller fall back to ordinary surface shading.
        let mut edges = Vec::with_capacity(mesh.indices.len() * 3);
        for &[a, b, c] in &mesh.indices {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                edges.push(((i.min(j), i.max(j)), i < j));
            }
        }
        edges.sort_unstable();
        if edges
            .chunk_by(|a, b| a.0 == b.0)
            .any(|g| g.len() != 2 || g[0].1 == g[1].1)
        {
            return Self::default();
        }
        let mut facets = Vec::with_capacity(mesh.indices.len());
        // Raster::new validates all vertex indices before shading.
        for (id, ids) in mesh.indices.iter().enumerate() {
            let [a, b, c] = ids.map(|i| Vec3::from(mesh.positions[i as usize]));
            let (e, f) = (b - a, c - a);
            let Some(normal) = e.cross(f).try_normalize() else {
                return Self::default();
            };
            facets.push(Facet {
                id,
                origin: a,
                e,
                f,
                normal,
            });
        }
        let mut nodes = Vec::new();
        if !facets.is_empty() {
            build(&mut nodes, &mut facets, 0);
        }
        Self { nodes, facets }
    }

    fn nearest(&self, ray: &Ray) -> Option<(f32, &Facet)> {
        let mut budget = MAX_TESTS;
        let mut next = 0;
        let mut far = f32::INFINITY;
        let mut result = None;
        while next < self.nodes.len() {
            // Never return a possibly non-nearest hit on budget exhaustion.
            budget = budget.checked_sub(1)?;
            let node = &self.nodes[next];
            if !ray.intersects(node.lo, node.hi, far) {
                next = node.skip;
                continue;
            }
            next += 1;
            budget = budget.checked_sub(node.count)?;
            for f in &self.facets[node.first..node.first + node.count] {
                if let Some(t) = ray.distance(f)
                    && t < far
                {
                    far = t;
                    result = Some((t, f));
                }
            }
        }
        result
    }

    /// World-space incident and opposing normal vectors are unit length.
    /// Return the outgoing unit direction after at most two internal bounces.
    pub(super) fn exit(
        &self,
        mut point: Vec3,
        incoming: Vec3,
        normal: Vec3,
        mut triangle: usize,
    ) -> Option<Vec3> {
        if triangle >= self.facets.len()
            || !incoming.is_normalized()
            || !normal.is_normalized()
            || incoming.dot(normal) >= 0.
        {
            return None;
        }
        let mut dir = incoming.refract(normal, 1. / IOR).try_normalize()?;
        for _ in 0..=MAX_REFLECTIONS {
            let ray = Ray {
                start: point,
                dir,
                inverse: dir.recip(),
                from: triangle,
            };
            let (dist, facet) = self.nearest(&ray)?;
            let opposed = if facet.normal.dot(dir) > 0. {
                -facet.normal
            } else {
                facet.normal
            };
            if let Some(out) = dir.refract(opposed, IOR).try_normalize() {
                return Some(out);
            }
            point += dist * dir;
            triangle = facet.id;
            dir = dir.reflect(opposed).try_normalize()?;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cube() -> Mesh {
        Mesh {
            positions: vec![
                [-1., -1., 1.],
                [1., -1., 1.],
                [1., 1., 1.],
                [-1., 1., 1.],
                [-1., -1., -1.],
                [1., -1., -1.],
                [1., 1., -1.],
                [-1., 1., -1.],
            ],
            indices: vec![
                [0, 1, 2],
                [0, 2, 3],
                [4, 6, 5],
                [4, 7, 6],
                [0, 4, 5],
                [0, 5, 1],
                [1, 5, 6],
                [1, 6, 2],
                [2, 6, 7],
                [2, 7, 3],
                [3, 7, 4],
                [3, 4, 0],
            ],
        }
    }

    #[test]
    fn parallel_faces_restore_incidence_and_sides_reflect() {
        let crystal = Crystal::new(&cube());
        let d = Vec3::new(0.6, 0.4, -1.).normalize();
        for (start, expected) in [
            (Vec3::Z, Vec3::NEG_Z),
            (Vec3::Z, d),
            (Vec3::new(0.85, 0., 1.), Vec3::new(-d.x, d.y, d.z)),
            (Vec3::new(0.85, 0.8, 1.), Vec3::new(-d.x, -d.y, d.z)),
        ] {
            let incident = if expected == Vec3::NEG_Z { expected } else { d };
            let out = crystal.exit(start, incident, Vec3::Z, 0).unwrap();
            assert!(out.abs_diff_eq(expected, 1e-5), "{out} vs {expected}");
        }
    }

    #[test]
    fn a_flat_table_reveals_distinct_pavilion_facets() {
        use vre_core::geometry::{Shape, build};
        let mesh = build(&Shape::Gem {
            radius: 0.01,
            depth: 0.01,
            sides: 8,
        })
        .unwrap();
        let crystal = Crystal::new(&mesh);
        let direction = |i: usize| {
            let face = mesh.indices.len() - 1 - i;
            let [a, b, c] = mesh.indices[face].map(|id| Vec3::from(mesh.positions[id as usize]));
            crystal
                .exit((a + b + c) / 3., Vec3::NEG_Z, Vec3::Z, face)
                .unwrap()
        };
        let (a, b) = (direction(0), direction(4));
        assert!(a.z < 0. && a.is_normalized());
        assert!(a.distance(b) > 0.4);
        assert!(a.abs_diff_eq(direction(0), 1e-6));
    }

    #[test]
    fn reject_open_shell_and_invalid_entry() {
        let mut mesh = cube();
        let closed = Crystal::new(&mesh);
        assert!(closed.exit(Vec3::Z, Vec3::NEG_Z, Vec3::ZERO, 0).is_none());
        assert!(closed.exit(Vec3::Z, Vec3::NEG_Z, Vec3::Z, 15).is_none());
        mesh.indices.pop();
        assert!(
            Crystal::new(&mesh)
                .exit(Vec3::Z, Vec3::NEG_Z, Vec3::Z, 0)
                .is_none()
        );
    }
}
