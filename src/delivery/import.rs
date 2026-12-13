//! Strict round trip for VRE's static GLB profile. Re-encode the recovered
//! scene before accepting it, so hidden transforms, unsupported channels or
//! corrupt offsets cannot be silently ignored.
use vre_core::{Document, Error, Material, Mesh, Part, Result, Scene};

use super::{Profile, STRIDE, glb_with_profile, indexed};
use serde::Deserialize;
use serde_json::{Value, json};

const PROFILE: &str = "expected a static GLB produced by this version of VRE";

#[derive(Deserialize)]
struct Descriptor {
    scenes: [Named; 1],
    nodes: Vec<Named>,
    meshes: Vec<Value>,
    materials: Vec<Value>,
    #[serde(rename = "bufferViews")]
    views: Vec<View>,
}

#[derive(Deserialize)]
struct Named {
    extras: Identity,
    name: String,
    #[serde(default)]
    mesh: Option<usize>,
    #[serde(default)]
    children: Vec<usize>,
}

#[derive(Deserialize)]
struct Identity {
    vre_id: String,
    #[serde(default)]
    vre_relations: Vec<vre_core::Relation>,
    vre_role: Option<String>,
    vre_group_material: Option<Material>,
    vre_provenance: Option<vre_core::PartProvenance>,
}

#[derive(Deserialize)]
struct View {
    #[serde(rename = "byteLength")]
    size: usize,
}

fn chunk<'a>(input: &mut &'a [u8], tag: &[u8; 4]) -> Result<&'a [u8]> {
    let (header, bytes) = input.split_at_checked(8).ok_or("truncated GLB header")?;
    if &header[4..] != tag {
        return Err(PROFILE.into());
    }
    let size = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    let (data, tail) = bytes.split_at_checked(size).ok_or("truncated GLB chunk")?;
    *input = tail;
    Ok(data)
}

fn read_mesh(bytes: &[u8], order: Option<&[u8]>, remaining: &mut usize) -> Result<Mesh> {
    let stride = if order.is_some() {
        indexed::STRIDE
    } else {
        STRIDE
    };
    let count = bytes.len() / stride;
    let width = indexed::index_width(count);
    let corners = order.map_or(count, |data| data.len() / width);
    if !bytes.len().is_multiple_of(stride)
        || order.is_some_and(|o| !o.len().is_multiple_of(width))
        || !corners.is_multiple_of(3)
        || corners / 3 > 150_000
    {
        return Err(Error::limit(
            "unsupported triangle data or part exceeds 150000 faces",
        ));
    }
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for triangle in 0..corners / 3 {
        let mut face = [0; 3];
        for (i, dst) in face.iter_mut().enumerate() {
            let corner = 3 * triangle + i;
            let index = if let Some(data) = order {
                let mut raw = [0; 4];
                raw[..width].copy_from_slice(&data[corner * width..(corner + 1) * width]);
                u32::from_le_bytes(raw) as usize
            } else {
                corner
            };
            if index >= count {
                return Err(Error::invalid("invalid GLB vertex index"));
            }
            let vertex = &bytes[index * stride..(index + 1) * stride];
            let at =
                |offset: usize| f32::from_le_bytes(vertex[offset..offset + 4].try_into().unwrap());
            let id = at(stride - 4);
            if !(0.0..*remaining as f32).contains(&id) || id.fract() != 0.0 {
                return Err(Error::limit(
                    "invalid VRE source vertex or scene exceeds 500000 vertices",
                ));
            }
            let index = id as usize;
            if index >= positions.len() {
                positions.resize(index + 1, None);
            }
            positions[index] = Some([at(0), at(4), at(8)]);
            *dst = index as u32;
        }
        indices.push(face);
    }
    *remaining -= positions.len();
    let positions = positions
        .into_iter()
        .collect::<Option<_>>()
        .ok_or("missing source vertices")?;
    Ok(Mesh { positions, indices })
}

impl Descriptor {
    fn decode(self, mut binary: &[u8], profile: Profile) -> Result<Scene> {
        if self.nodes.len() > 1024 || self.materials.len() > 256 {
            return Err(Error::limit("too many GLB nodes or materials"));
        }
        let mut parents = vec![None; self.nodes.len()];
        for node in &self.nodes {
            for &i in &node.children {
                let parent = parents.get_mut(i).ok_or("invalid child node")?;
                if parent.is_some() {
                    return Err("GLB node has multiple parents".into());
                }
                *parent = Some(node.extras.vre_id.clone());
            }
        }
        let mut remaining = 500_000;
        let mut parts = Vec::new();
        for (node, parent) in self.nodes.into_iter().zip(parents) {
            let mut part = Part {
                relations: node.extras.vre_relations,
                role: node.extras.vre_role,
                provenance: node.extras.vre_provenance,
                id: node.extras.vre_id,
                name: node.name,
                parent,
                material: node.extras.vre_group_material.unwrap_or_default(),
                mesh: None,
            };
            if let Some(i) = node.mesh {
                let view = if profile == Profile::Indexed {
                    i.checked_mul(2).ok_or(PROFILE)?
                } else {
                    i
                };
                let size = self.views.get(view).ok_or(PROFILE)?.size;
                let (data, rest) = binary.split_at_checked(size).ok_or("truncated GLB mesh")?;
                binary = rest;
                let order = if profile == Profile::Indexed {
                    let len = self.views.get(view + 1).ok_or(PROFILE)?.size;
                    let padded = len.checked_next_multiple_of(4).ok_or(PROFILE)?;
                    let (data, rest) = binary
                        .split_at_checked(padded)
                        .ok_or("truncated GLB indices")?;
                    binary = rest;
                    Some(&data[..len])
                } else {
                    None
                };
                part.mesh = Some(read_mesh(data, order, &mut remaining)?);
                let primitive = &self.meshes.get(i).ok_or(PROFILE)?["primitives"][0];
                let key = primitive["material"].as_u64().ok_or(PROFILE)? as usize;
                let mat = self.materials.get(key).ok_or(PROFILE)?;
                let pbr = &mat["pbrMetallicRoughness"];
                part.material = Material {
                    color: serde_json::from_value(mat["extras"]["vre_srgb"].clone())
                        .map_err(|_| PROFILE)?,
                    metallic: pbr["metallicFactor"].as_f64().ok_or(PROFILE)? as f32,
                    roughness: pbr["roughnessFactor"].as_f64().ok_or(PROFILE)? as f32,
                    transmission:
                        mat["extensions"]["KHR_materials_transmission"]["transmissionFactor"]
                            .as_f64()
                            .unwrap_or_default() as f32,
                    double_sided: mat["doubleSided"].as_bool().unwrap_or_default(),
                    smooth: mat["extras"]["vre_smooth"].as_bool().unwrap_or_default(),
                    grain: mat["extras"]["vre_grain"].as_f64().unwrap_or_default() as f32,
                    emission: mat["extras"]["vre_emission"].as_f64().unwrap_or_default() as f32,
                };
            }
            parts.push(part);
        }
        let [scene] = self.scenes;
        Ok(Scene {
            id: scene.extras.vre_id,
            name: scene.name,
            brief: String::new(),
            parts,
        })
    }
}

/// Restore a new editable document with one static surface per delivered mesh.
/// This profile intentionally has no external references, animation or scripts.
pub fn import_glb(bytes: &[u8]) -> Result<Document> {
    Ok(reopen(bytes)?.0)
}

pub(super) fn reopen(bytes: &[u8]) -> Result<(Document, Scene)> {
    if bytes.len() > 64 * 1024 * 1024 || bytes.get(..8) != Some(b"glTF\x02\0\0\0") {
        return Err("expected GLB 2.0, up to 64 MiB".into());
    }
    let mut body = bytes.get(12..).ok_or(PROFILE)?;
    let json = chunk(&mut body, b"JSON")?;
    let binary = chunk(&mut body, b"BIN\0")?;
    if !body.is_empty() || json.len() > 2 * 1024 * 1024 {
        return Err(PROFILE.into());
    }
    let descriptor: Descriptor =
        serde_json::from_slice(json).map_err(|e| format!("{PROFILE}: {e}"))?;
    let profile = if descriptor
        .meshes
        .first()
        .is_some_and(|m| m["primitives"][0].get("indices").is_some())
    {
        Profile::Indexed
    } else {
        Profile::Atlas
    };
    let scene = descriptor.decode(binary, profile)?;
    if glb_with_profile(&scene, profile)? != bytes {
        return Err(vre_core::Error::unsupported(format!(
            "{PROFILE}, file changed or corrupt"
        )));
    }

    let mut document = Document {
        version: 1,
        requirements: None,
        id: scene.id,
        name: scene.name,
        brief: String::new(),
        provenance: Some(json!({"kind":"imported", "format":"VRE GLB 2.0"})),
        parameters: Default::default(),
        derived: Default::default(),
        materials: Default::default(),
        recipes: Default::default(),
        parts: Vec::new(),
    };
    for part in scene.parts {
        let mut node = json!({"id":part.id,"name":part.name,"parent":part.parent,
            "role":part.role, "provenance":part.provenance, "relations":part.relations});
        if part.mesh.is_some() || part.material != Material::default() {
            let key = document
                .materials
                .iter()
                .find(|(_, m)| **m == part.material)
                .map(|(key, _)| key.clone())
                .unwrap_or_else(|| part.id.clone());
            document
                .materials
                .entry(key.clone())
                .or_insert(part.material);
            node["material"] = json!(key);
        }
        if let Some(mesh) = part.mesh {
            node["shape"] =
                json!({"kind":"surface","positions":mesh.positions,"indices":mesh.indices});
        }
        document
            .parts
            .push(serde_json::from_value(node).map_err(|e| e.to_string())?);
    }
    document.version = document.required_version();
    let restored = document.compile()?;
    Ok((document, restored))
}
