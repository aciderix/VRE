use super::{Bounds, layout, triangle};
use glam::DVec3;
use serde_json::{Value, json};
use std::collections::HashMap;
use vre_core::{Mesh, Scene};

impl Bounds {
    fn report(self) -> Value {
        json!({
            "min": self.min.to_array(), "max": self.max.to_array(),
            "size": (self.max-self.min).to_array()
        })
    }

    fn distance(self, other: Self) -> f64 {
        // Separating distance is zero even when boxes only touch.
        (self.min.max(other.min) - self.max.min(other.max))
            .max(DVec3::ZERO)
            .length()
    }
}

pub(crate) fn topology(mesh: &Mesh) -> Value {
    // Use source indices, never weld by position. This exposes split seams.
    let mut edges = HashMap::<_, (u32, i32)>::new();
    let mut area = 0.0;
    for &face in &mesh.indices {
        let [a, b, c] = triangle(mesh, face);
        area += 0.5 * (b - a).cross(c - a).length();
        let [i, j, k] = face;
        for (u, v) in [(i, j), (j, k), (k, i)] {
            let (count, balance) = edges.entry((u.min(v), u.max(v))).or_default();
            *count += 1;
            *balance += if u < v { 1 } else { -1 };
        }
    }
    let mut boundary = 0;
    let mut orientation = 0;
    let mut non_manifold = 0;
    for (count, balance) in edges.values() {
        match count {
            1 => boundary += 1,
            2 if *balance != 0 => orientation += 1,
            2 => (),
            _ => non_manifold += 1,
        }
    }
    json!({
        "boundary_edges":boundary, "non_manifold_edges":non_manifold,
        "winding_conflicts":orientation, "area_m2":area
    })
}

/// Inspect world-space geometry without rewriting the project or returning
/// raw buffers. An invalid scene produces `{ "valid": false, "error": ... }`.
pub fn inspect(scene: &Scene) -> Value {
    let layout = match layout(scene) {
        Ok(layout) => layout,
        Err(error) => return json!({"valid":false,"error":error}),
    };
    let mut vertices = 0;
    let mut parts = Vec::new();
    let mut contacts = Vec::new();
    let mut contact_count = 0;
    for (i, part) in scene.parts.iter().enumerate() {
        let mut summary = json!({
            "id":part.id, "name":part.name, "parent":part.parent,
            "bounds":layout.bounds[i].map(Bounds::report)
        });
        if let Some(role) = &part.role {
            summary["role"] = json!(role);
        }
        if let Some(origin) = &part.provenance {
            summary["provenance"] = json!(origin);
        }
        if !part.relations.is_empty() {
            summary["relations"] = json!(part.relations);
        }
        if let (Some(mesh), Some(bounds)) = (&part.mesh, layout.bounds[i]) {
            vertices += mesh.positions.len();
            summary["vertices"] = json!(mesh.positions.len());
            summary["triangles"] = json!(mesh.indices.len());
            summary["material"] = json!(part.material);
            summary["topology"] = topology(mesh);
            let mut nearest = None;
            let mut best = f64::INFINITY;
            for (j, other) in layout.bounds.iter().enumerate() {
                let Some(other) = other else { continue };
                if i == j {
                    continue;
                }
                let distance = bounds.distance(*other);
                if distance < best {
                    best = distance;
                    nearest = Some(j);
                }
                if i < j && distance == 0.0 {
                    contact_count += 1;
                    if contacts.len() < 64 {
                        let overlap = bounds.max.min(other.max) - bounds.min.max(other.min);
                        contacts.push(json!({
                            "a":part.id, "b":scene.parts[j].id,
                            "kind":if overlap.min_element() == 0.0 {"touch"} else {"overlap"},
                            "extent":overlap.to_array()
                        }));
                    }
                }
            }
            if let Some(j) = nearest {
                summary["nearest_bounds"] = json!({"id":scene.parts[j].id,"distance":best});
            }
        }
        parts.push(summary);
    }
    let bounds = layout.bounds.into_iter().flatten().reduce(Bounds::union);
    json!({
        "valid":true, "id":scene.id, "name":scene.name, "brief":scene.brief,
        "units":"m", "up":"+Y", "part_count":parts.len(), "parts":parts,
        "vertices":vertices, "triangles":layout.triangles,
        "bounds":bounds.map(Bounds::report), "contacts":contacts,
        "contact_count":contact_count, "contacts_truncated":contact_count>contacts.len(),
        "limitations":[
            "Contacts and distances use axis-aligned bounds. Verify surface contact separately.",
            "Topology counts use source indices and include open seams. Self-intersections are untested."
        ]
    })
}
