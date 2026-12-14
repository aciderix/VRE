//! Metrics of a compiled mesh. Never infer these quantities from reference RGB.
use crate::{delivery, render::View};
use glam::{DVec3, Vec3};
use serde_json::{Value, json};
use vre_core::{Control, Error, Part, Result};

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

pub(super) fn measure(
    part: &Part,
    view: &View,
    origin: [u32; 2],
    control: &Control,
) -> Result<Value> {
    let mesh = part
        .mesh
        .as_ref()
        .ok_or_else(|| Error::precondition("select a mesh, not a group").with_target(&part.id))?;
    let mut parent: Vec<_> = (0..mesh.positions.len()).collect();
    let mut rank = vec![0u8; parent.len()];
    let mut used = vec![false; parent.len()];
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = -lo;
    let mut signed = 0.;
    let anchor = Vec3::from(mesh.positions[0]).as_dvec3();
    for (i, &tri) in mesh.indices.iter().enumerate() {
        if i % 4096 == 0 {
            control.check()?;
        }
        let [a, b, c] = tri.map(|id| {
            let index = id as usize;
            used[index] = true;
            let p = Vec3::from(mesh.positions[index]).as_dvec3();
            lo = lo.min(p);
            hi = hi.max(p);
            p - anchor
        });
        signed += a.dot(b.cross(c)) / 6.;
        for other in [tri[1], tri[2]] {
            let mut u = root(&mut parent, tri[0] as usize);
            let mut v = root(&mut parent, other as usize);
            if u == v {
                continue;
            }
            if rank[u] < rank[v] {
                std::mem::swap(&mut u, &mut v);
            }
            parent[v] = u;
            if rank[u] == rank[v] {
                rank[u] += 1;
            }
        }
    }
    let topology = delivery::topology(mesh);
    let closed = ["boundary_edges", "winding_conflicts", "non_manifold_edges"]
        .iter()
        .all(|k| topology[*k] == 0);
    // Component order is the first referenced vertex, never hash-table order.
    let mut labels = vec![usize::MAX; parent.len()];
    let mut components: Vec<(DVec3, DVec3)> = vec![];
    for (i, &position) in mesh.positions.iter().enumerate() {
        if !used[i] {
            continue;
        }
        let label = &mut labels[root(&mut parent, i)];
        let p = Vec3::from(position).as_dvec3();
        if *label == usize::MAX {
            *label = components.len();
            components.push((p, p));
        }
        let (min, max) = &mut components[*label];
        *min = min.min(p);
        *max = max.max(p);
    }
    let centres: Vec<_> = components
        .iter()
        .take(64)
        .map(|(min, max)| {
            let p = view.project(((*min + *max) * 0.5).as_vec3());
            [p.x + origin[0] as f32, p.y + origin[1] as f32]
        })
        .collect();
    Ok(
        json!({"part":part.id,"material":part.material,"bounds_m":[lo.to_array(),hi.to_array()],
        "size_m":(hi-lo).to_array(),"topology":topology,"signed_volume_m3":closed.then_some(signed),
        "index_components":components.len(),"projected_box_centres_px":centres,
        "centres_truncated":components.len()>64,
        "note":"Whole model part, including occluded triangles. Indexed islands can include seams. Signed volume sums oriented shells and does not resolve overlaps."}),
    )
}
