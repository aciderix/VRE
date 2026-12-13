//! Static GLB 2.0 delivery of a compiled scene, in metres with +Y up.
//! Compiled vertices already include ancestor transforms. Nodes retain their
//! hierarchy but use identity transforms to avoid applying placement twice.
use vre_core::{Error, Material, Mesh, Result, Scene, err};

use glam::DVec3;
use serde_json::{Value, json};

mod ao;
mod import;
mod indexed;
mod inspection;
mod report;
pub use ao::bake_ao;
pub use import::import_glb;
pub use report::{Export, Package, Request, prepare};

// Position (3), normal (3), UV (2) and source vertex ID (1), all float32.
const STRIDE: usize = 9 * 4;
pub use inspection::inspect;
pub(crate) use inspection::topology;

#[cfg(test)]
mod tests;

fn triangle(mesh: &Mesh, indices: [u32; 3]) -> [DVec3; 3] {
    indices.map(|i| DVec3::from_array(mesh.positions[i as usize].map(f64::from)))
}

#[derive(Clone, Copy)]
struct Bounds {
    min: DVec3,
    max: DVec3,
}

impl Bounds {
    fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }
}

struct Layout {
    roots: Vec<usize>,
    children: Vec<Vec<usize>>,
    bounds: Vec<Option<Bounds>>,
    triangles: usize,
}

// The SDK also accepts manually assembled scenes. Check the same invariants
// before indexing into a scene for either an inspection or a binary export.
fn layout(scene: &Scene) -> Result<Layout> {
    let n = scene.parts.len();
    if n > 1024 {
        return Err(Error::limit("scene exceeds 1024 parts"));
    }
    let mut result = Layout {
        roots: Vec::new(),
        children: vec![Vec::new(); n],
        bounds: vec![None; n],
        triangles: 0,
    };
    let mut vertices = 0;
    for (i, part) in scene.parts.iter().enumerate() {
        let id = &part.id;
        if id.is_empty() || scene.parts[..i].iter().any(|other| other.id == *id) {
            return Err(err!("empty or duplicate part ID '{id}'"));
        }
        if let Some(parent) = &part.parent {
            let index = scene
                .parts
                .iter()
                .position(|p| p.id == *parent)
                .ok_or_else(|| format!("{id}: parent '{parent}' not found"))?;
            result.children[index].push(i);
        } else {
            result.roots.push(i);
        }

        let mat = &part.material;
        if !mat
            .color
            .into_iter()
            .chain([
                mat.metallic,
                mat.roughness,
                mat.transmission,
                mat.grain,
                mat.emission,
            ])
            .all(|v| (0.0..=1.0).contains(&v))
        {
            return Err(err!("{id}: invalid material channels"));
        }
        let Some(mesh) = &part.mesh else { continue };
        if mesh.indices.is_empty() {
            return Err(err!("{id}: empty mesh"));
        }
        result.triangles += mesh.indices.len();
        if result.triangles > 500_000 {
            return Err(Error::limit("scene exceeds 500000 triangles"));
        }
        vertices += mesh.positions.len();
        if vertices > 500_000 {
            return Err(Error::limit("scene exceeds 500000 vertices"));
        }
        if mesh.positions.iter().flatten().any(|x| !x.is_finite()) {
            return Err(err!("{id}: non-finite vertex"));
        }
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        for (face, &indices) in mesh.indices.iter().enumerate() {
            if indices.iter().any(|&v| v as usize >= mesh.positions.len()) {
                return Err(err!("{id}: invalid vertex index on face {face}"));
            }
            let [a, b, c] = triangle(mesh, indices);
            if (b - a).cross(c - a).length_squared() == 0.0 {
                return Err(err!("{id}: zero area on face {face}"));
            }
            min = min.min(a).min(b).min(c);
            max = max.max(a).max(b).max(c);
        }
        result.bounds[i] = Some(Bounds { min, max });
    }
    // Each non-root appears exactly once as a child. Unreachable nodes
    // must therefore be in or below a cycle.
    let mut reachable = result.roots.clone();
    let mut count = 0;
    while let Some(i) = reachable.pop() {
        count += 1;
        reachable.extend(&result.children[i]);
    }
    if count != n {
        return Err("cycle in scene hierarchy".into());
    }
    Ok(result)
}

fn material_json(material: &Material, name: &str) -> Value {
    // glTF baseColorFactor is linear, whereas the VCL palette is sRGB.
    let [r, g, b] = material.color.map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let mut data = json!({
        "name": name,
        "extras":{"vre_srgb":material.color},
        "pbrMetallicRoughness": {
            "baseColorFactor": [r, g, b, 1.0],
            "metallicFactor": material.metallic,
            "roughnessFactor": material.roughness
        }
    });
    if material.double_sided {
        data["doubleSided"] = json!(true);
    }
    if material.smooth {
        data["extras"]["vre_smooth"] = json!(true);
    }
    if material.grain > 0. {
        data["extras"]["vre_grain"] = json!(material.grain);
    }
    if material.transmission > 0. {
        data["extensions"] =
            json!({"KHR_materials_transmission":{"transmissionFactor":material.transmission}});
    }
    if material.emission > 0. {
        data["extras"]["vre_emission"] = json!(material.emission);
        data["emissiveFactor"] = json!([r, g, b].map(|x| x * material.emission));
    }
    data
}

fn chart_side(count: usize) -> usize {
    (count as f64).sqrt().ceil() as usize
}

// An isolated UV chart per face guarantees no overlap across the asset.
// Flatten on the longest edge so both axes fit one tile without stretching.
fn write_triangle(
    bin: &mut Vec<u8>,
    points: [DVec3; 3],
    indices: [u32; 3],
    normals: Option<&[glam::Vec3; 3]>,
    tile: usize,
    side: usize,
) {
    let mut first = 0;
    let length = |i: usize| points[i].distance_squared(points[(i + 1) % 3]);
    for i in 1..3 {
        if length(i) > length(first) {
            first = i;
        }
    }
    let edge = points[(first + 1) % 3] - points[first];
    let other = points[(first + 2) % 3] - points[first];
    let cross = edge.cross(other);
    let normal = cross.normalize().as_vec3().to_array();
    let u = edge.dot(other) / length(first);
    let v = cross.length() / length(first);
    let uv = [[0.0, v], [1.0, v], [u, 0.0]];
    for (i, point) in points.iter().enumerate() {
        let [x, y] = uv[(i + 3 - first) % 3];
        let uv = [
            (tile % side) as f64 + 0.05 + 0.9 * x,
            (tile / side) as f64 + 0.05 + 0.9 * y,
        ]
        .map(|x| (x / side as f64) as f32);
        for value in point
            .as_vec3()
            .to_array()
            .into_iter()
            .chain(normals.map_or(normal, |n| n[i].to_array()))
            .chain(uv)
        {
            bin.extend(value.to_le_bytes());
        }
        // Keep authored seams, including when coincident vertices are intentional.
        // Our vertex budget is below the exact integer limit of float32.
        bin.extend((indices[i] as f32).to_le_bytes());
    }
}

/// Produce a self-contained glTF 2.0 binary. No files are touched.
pub fn glb(scene: &Scene) -> Result<Vec<u8>> {
    glb_with_profile(scene, Profile::Atlas)
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    /// Isolated triangle UV charts for the ambient occlusion atlas.
    #[default]
    Atlas,
    /// Reuse vertices across matching normals. No texture coordinates.
    Indexed,
}

pub fn glb_with_profile(scene: &Scene, profile: Profile) -> Result<Vec<u8>> {
    Ok(encode(scene, profile)?.0)
}

fn encode(scene: &Scene, profile: Profile) -> Result<(Vec<u8>, usize)> {
    let mut vertices = 0;
    let layout = layout(scene)?;
    if layout.triangles == 0 {
        return Err(vre_core::Error::precondition(
            "cannot export a scene without triangles",
        ));
    }
    let side = chart_side(layout.triangles);
    let mut tile = 0;
    // Unindexed triangles allow face normals and independent UV seams while
    // keeping the source mesh topology intact in the editable project.
    let mut bin = Vec::with_capacity(layout.triangles * 3 * STRIDE);
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    let mut palette = Vec::new();
    let mut materials = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    for (i, part) in scene.parts.iter().enumerate() {
        let mut node = json!({"name":part.name,"extras":{"vre_id":part.id}});
        if part.mesh.is_none() && part.material != Material::default() {
            node["extras"]["vre_group_material"] = json!(part.material);
        }
        if let Some(role) = &part.role {
            node["extras"]["vre_role"] = json!(role);
        }
        if let Some(origin) = &part.provenance {
            node["extras"]["vre_provenance"] = json!(origin);
        }
        if !part.relations.is_empty() {
            node["extras"]["vre_relations"] = json!(part.relations);
        }
        if !layout.children[i].is_empty() {
            node["children"] = json!(layout.children[i]);
        }
        if let (Some(mesh), Some(bounds)) = (&part.mesh, layout.bounds[i]) {
            let mut primitive = if profile == Profile::Indexed {
                let (primitive, count) = indexed::write(
                    mesh,
                    bounds,
                    part.material.smooth,
                    &mut bin,
                    &mut views,
                    &mut accessors,
                );
                vertices += count;
                primitive
            } else {
                vertices += mesh.indices.len() * 3;
                let offset = bin.len();
                let normals = part.material.smooth.then(|| crate::normals::smooth(mesh));
                for (face, indices) in mesh.indices.iter().enumerate() {
                    write_triangle(
                        &mut bin,
                        triangle(mesh, *indices),
                        *indices,
                        normals.as_ref().map(|n| &n[face]),
                        tile,
                        side,
                    );
                    tile += 1;
                }
                let view = views.len();
                views.push(json!({
                    "buffer":0, "byteOffset":offset, "byteLength":bin.len()-offset,
                    "byteStride":STRIDE, "target":34962
                }));
                let base = accessors.len();
                for (byte_offset, format) in
                    [(0, "VEC3"), (12, "VEC3"), (24, "VEC2"), (32, "SCALAR")]
                {
                    accessors.push(json!({
                        "bufferView":view, "byteOffset":byte_offset, "componentType":5126,
                        "count":mesh.indices.len()*3, "type":format
                    }));
                }
                accessors[base]["min"] = json!(bounds.min.to_array());
                accessors[base]["max"] = json!(bounds.max.to_array());
                json!({"attributes":{"POSITION":base, "NORMAL":base+1, "TEXCOORD_0":base+2, "_VRE_VERTEX":base+3}})
            };
            let material = palette
                .iter()
                .position(|m| *m == &part.material)
                .unwrap_or_else(|| {
                    materials.push(material_json(&part.material, &part.name));
                    palette.push(&part.material);
                    materials.len() - 1
                });
            node["mesh"] = json!(meshes.len());
            primitive["material"] = json!(material);
            meshes.push(json!({"name":part.name,"primitives":[primitive]}));
        }
        nodes.push(node);
    }

    let mut document = json!({
        "asset":{"version":"2.0","generator":"VRE"},
        "scene":0, "scenes":[{"name":scene.name,"nodes":layout.roots,
                             "extras":{"vre_id":scene.id}}],
        "nodes":nodes, "meshes":meshes, "materials":materials,
        "buffers":[{"byteLength":bin.len()}],"bufferViews":views, "accessors":accessors
    });
    if palette.iter().any(|m| m.transmission > 0.) {
        document["extensionsUsed"] = json!(["KHR_materials_transmission"]);
    }
    let mut json = serde_json::to_vec(&document).map_err(|e| e.to_string())?;
    json.resize(json.len().next_multiple_of(4), b' ');
    if json.len() > 2 * 1024 * 1024 {
        return Err(
            vre_core::Error::limit("GLB descriptor exceeds the 2 MiB import limit")
                .with_target("nodes"),
        );
    }
    let total = u32::try_from(12 + 8 + json.len() + 8 + bin.len())
        .map_err(|_| "GLB exceeds 32-bit file size limit")?;
    let mut out = Vec::with_capacity(total as usize);
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend(total.to_le_bytes());
    for (tag, bytes) in [(b"JSON", json), (b"BIN\0", bin)] {
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(tag);
        out.extend(bytes);
    }
    Ok((out, vertices))
}
