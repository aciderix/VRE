//! Angle-weighted normals on connected fans of faces. Indexed seams, boundaries,
//! non-manifold edges and folds sharper than 40 degrees remain independent.
use glam::{DVec3, Vec3};
use vre_core::Mesh;

fn root(set: &mut [usize], mut i: usize) -> usize {
    while set[i] != i {
        set[i] = set[set[i]];
        i = set[i];
    }
    i
}

fn next(i: usize) -> usize {
    if i % 3 == 2 { i - 2 } else { i + 1 }
}

/// The caller must validate indices before constructing the fans.
pub(crate) fn smooth(mesh: &Mesh) -> Vec<[Vec3; 3]> {
    let count = mesh.indices.len();
    let mut edges = Vec::with_capacity(3 * count);
    let mut faces = Vec::with_capacity(count);
    let mut weighted = Vec::with_capacity(3 * count);
    for (f, ids) in mesh.indices.iter().enumerate() {
        let p = ids.map(|id| DVec3::from_array(mesh.positions[id as usize].map(f64::from)));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        faces.push(n);
        for i in 0..3 {
            let j = (i + 1) % 3;
            let (a, b) = (ids[i], ids[j]);
            edges.push(((a.min(b), a.max(b)), f * 3 + i, a < b));
            let x = p[j] - p[i];
            let y = p[(i + 2) % 3] - p[i];
            weighted.push(n * x.cross(y).length().atan2(x.dot(y)));
        }
    }
    // Sort once instead of looking at all pairs of triangles at a pole.
    edges.sort_unstable_by_key(|e| e.0);
    let mut set: Vec<_> = (0..3 * count).collect();
    let threshold = 40f64.to_radians().cos();
    for group in edges.chunk_by(|a, b| a.0 == b.0) {
        let &[(_, i, forward), (_, j, backward)] = group else {
            continue;
        };
        if forward != backward && faces[i / 3].dot(faces[j / 3]) >= threshold {
            for (u, v) in [(i, next(j)), (next(i), j)] {
                let (a, b) = (root(&mut set, u), root(&mut set, v));
                set[a.max(b)] = a.min(b);
            }
        }
    }
    for i in 0..set.len() {
        let k = root(&mut set, i);
        if k != i {
            let value = weighted[i];
            weighted[k] += value;
        }
    }
    (0..count)
        .map(|f| {
            std::array::from_fn(|j| {
                weighted[set[3 * f + j]]
                    .try_normalize()
                    .unwrap_or(faces[f])
                    .as_vec3()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bends_share_normals_but_folds_and_isolated_contacts_do_not() {
        let mut mesh = Mesh {
            positions: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [0., 1., 0.],
                [0., -1., 0.3],
                [0., 0., 1.],
                [0., 1., 0.],
            ],
            indices: vec![[0, 1, 2], [1, 0, 3], [0, 4, 5]],
        };
        let n = smooth(&mesh);
        assert_eq!(n[0][0], n[1][1]);
        assert!(n[0][0].y > 0.1);
        assert_eq!(n[0][2], Vec3::Z);
        assert_eq!(n[2][0], Vec3::NEG_X);
        mesh.positions[3] = [0., 0., 1.];
        assert_eq!(smooth(&mesh)[0], [Vec3::Z; 3]);
    }
}
