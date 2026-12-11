//! glTF/GLB interchange export.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Value, json};
use vre_core::{EntityId, Vec3};
use vre_scene::{NodeKind, Scene};

const GLB_MAGIC: &[u8; 4] = b"glTF";
const GLB_VERSION: u32 = 2;
const JSON_CHUNK_TYPE: u32 = 0x4E4F534A;
const BIN_CHUNK_TYPE: u32 = 0x004E4942;
const ARRAY_BUFFER_TARGET: u32 = 34962;
const ELEMENT_ARRAY_BUFFER_TARGET: u32 = 34963;
const FLOAT_COMPONENT_TYPE: u32 = 5126;
const UNSIGNED_INT_COMPONENT_TYPE: u32 = 5125;
const TRIANGLES_MODE: u32 = 4;

/// Failure while validating or encoding an interchange asset.
#[derive(Clone, Debug, PartialEq)]
pub enum ExportError {
    /// The scene failed structural validation.
    InvalidScene(String),
    /// A valid export requires at least one mesh-backed component.
    NoGeometry,
    /// Geometry cannot be represented safely using glTF 32-bit floats or indices.
    UnsupportedGeometry(String),
    /// Output exceeds the GLB 32-bit container length.
    FileTooLarge,
    /// JSON serialization failed.
    Serialization(String),
}

impl fmt::Display for ExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidScene(message) => write!(formatter, "invalid scene: {message}"),
            Self::NoGeometry => formatter.write_str("scene contains no mesh geometry to export"),
            Self::UnsupportedGeometry(message) => {
                write!(
                    formatter,
                    "geometry cannot be represented in GLB: {message}"
                )
            }
            Self::FileTooLarge => {
                formatter.write_str("GLB output exceeds the 32-bit container size")
            }
            Self::Serialization(message) => {
                write!(formatter, "GLB JSON serialization failed: {message}")
            }
        }
    }
}

impl std::error::Error for ExportError {}

/// Exports a semantic scene to a binary glTF 2.0 document.
///
/// The exporter preserves scene-node hierarchy and local TRS transforms. Every
/// mesh-backed component becomes one glTF mesh with indexed triangle geometry,
/// float32 positions, and generated area-weighted vertex normals.
///
/// Materials and UVs are not yet part of the current VRE mesh model; glTF readers
/// therefore use their default material behavior.
pub fn export_glb(scene: &Scene) -> Result<Vec<u8>, ExportError> {
    scene
        .validate()
        .map_err(|error| ExportError::InvalidScene(error.to_string()))?;

    let scene_nodes: Vec<_> = scene.nodes().collect();
    let mesh_nodes: Vec<_> = scene_nodes
        .iter()
        .copied()
        .filter(|node| node.mesh().is_some())
        .collect();

    if mesh_nodes.is_empty() {
        return Err(ExportError::NoGeometry);
    }

    let node_indices: BTreeMap<EntityId, usize> = scene_nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.id(), index))
        .collect();

    let mut binary = Vec::new();
    let mut buffer_views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut meshes: Vec<Value> = Vec::new();
    let mut mesh_indices: BTreeMap<EntityId, usize> = BTreeMap::new();

    for node in &mesh_nodes {
        let mesh = node.mesh().expect("mesh node was filtered");
        mesh.validate()
            .map_err(|error| ExportError::UnsupportedGeometry(error.to_string()))?;

        let positions = mesh
            .vertices()
            .iter()
            .map(|vertex| Ok([to_f32(vertex.x)?, to_f32(vertex.y)?, to_f32(vertex.z)?]))
            .collect::<Result<Vec<_>, ExportError>>()?;

        let normals = generate_vertex_normals(mesh.vertices(), mesh.triangles())?;
        let indices: Vec<u32> = mesh.triangles().iter().flatten().copied().collect();

        let (position_offset, position_length) = append_vec3_data(&mut binary, &positions)?;
        let position_view = push_buffer_view(
            &mut buffer_views,
            position_offset,
            position_length,
            ARRAY_BUFFER_TARGET,
        )?;
        let (normal_offset, normal_length) = append_vec3_data(&mut binary, &normals)?;
        let normal_view = push_buffer_view(
            &mut buffer_views,
            normal_offset,
            normal_length,
            ARRAY_BUFFER_TARGET,
        )?;
        let (index_offset, index_length) = append_u32_data(&mut binary, &indices)?;
        let index_view = push_buffer_view(
            &mut buffer_views,
            index_offset,
            index_length,
            ELEMENT_ARRAY_BUFFER_TARGET,
        )?;

        let (minimum, maximum) = position_bounds(&positions)?;
        let index_min = indices
            .iter()
            .copied()
            .min()
            .ok_or(ExportError::NoGeometry)?;
        let index_max = indices
            .iter()
            .copied()
            .max()
            .ok_or(ExportError::NoGeometry)?;

        let position_accessor = accessors.len();
        accessors.push(json!({
            "bufferView": position_view,
            "byteOffset": 0,
            "componentType": FLOAT_COMPONENT_TYPE,
            "count": positions.len(),
            "type": "VEC3",
            "min": minimum,
            "max": maximum
        }));

        let normal_accessor = accessors.len();
        accessors.push(json!({
            "bufferView": normal_view,
            "byteOffset": 0,
            "componentType": FLOAT_COMPONENT_TYPE,
            "count": normals.len(),
            "type": "VEC3"
        }));

        let index_accessor = accessors.len();
        accessors.push(json!({
            "bufferView": index_view,
            "byteOffset": 0,
            "componentType": UNSIGNED_INT_COMPONENT_TYPE,
            "count": indices.len(),
            "type": "SCALAR",
            "min": [index_min],
            "max": [index_max]
        }));

        let mesh_index = meshes.len();
        meshes.push(json!({
            "name": node.name(),
            "primitives": [{
                "attributes": {
                    "POSITION": position_accessor,
                    "NORMAL": normal_accessor
                },
                "indices": index_accessor,
                "mode": TRIANGLES_MODE
            }]
        }));
        mesh_indices.insert(node.id(), mesh_index);
    }

    let mut nodes = Vec::with_capacity(scene_nodes.len());
    for node in &scene_nodes {
        let transform = node.transform();
        let mut gltf_node = json!({
            "name": node.name(),
            "translation": [
                to_f32(transform.translation.x)?,
                to_f32(transform.translation.y)?,
                to_f32(transform.translation.z)?
            ],
            "rotation": [
                to_f32(transform.rotation.x)?,
                to_f32(transform.rotation.y)?,
                to_f32(transform.rotation.z)?,
                to_f32(transform.rotation.w)?
            ],
            "scale": [
                to_f32(transform.scale.x)?,
                to_f32(transform.scale.y)?,
                to_f32(transform.scale.z)?
            ],
            "extras": {
                "vre_entity_id": node.id().get(),
                "vre_semantic_kind": match node.kind() {
                    NodeKind::Asset => "asset",
                    NodeKind::Component => "component"
                }
            }
        });

        if let Some(mesh_index) = mesh_indices.get(&node.id()) {
            gltf_node["mesh"] = json!(mesh_index);
        }

        let children: Vec<usize> = scene
            .children(node.id())
            .filter_map(|child| node_indices.get(&child.id()).copied())
            .collect();
        if !children.is_empty() {
            gltf_node["children"] = json!(children);
        }
        nodes.push(gltf_node);
    }

    let root_nodes: Vec<usize> = scene_nodes
        .iter()
        .filter(|node| node.parent().is_none())
        .filter_map(|node| node_indices.get(&node.id()).copied())
        .collect();

    let document = json!({
        "asset": {
            "version": "2.0",
            "generator": format!("VRE {}", env!("CARGO_PKG_VERSION"))
        },
        "scene": 0,
        "scenes": [{
            "name": format!("VRE Scene {}", scene.id()),
            "nodes": root_nodes
        }],
        "nodes": nodes,
        "meshes": meshes,
        "buffers": [{
            "byteLength": binary.len()
        }],
        "bufferViews": buffer_views,
        "accessors": accessors
    });

    encode_glb(document, binary)
}

fn generate_vertex_normals(
    vertices: &[Vec3],
    triangles: &[[u32; 3]],
) -> Result<Vec<[f32; 3]>, ExportError> {
    let mut accumulated = vec![Vec3::ZERO; vertices.len()];

    for triangle in triangles {
        let a = vertices[triangle[0] as usize];
        let b = vertices[triangle[1] as usize];
        let c = vertices[triangle[2] as usize];
        let face_normal = (b - a).cross(c - a);

        if !face_normal.is_finite() || face_normal.length_squared() <= 1.0e-20 {
            return Err(ExportError::UnsupportedGeometry(
                "mesh contains a face with an unusable normal".to_owned(),
            ));
        }

        for vertex_index in triangle {
            accumulated[*vertex_index as usize] += face_normal;
        }
    }

    accumulated
        .into_iter()
        .map(|normal| {
            let length = normal.length_squared().sqrt();
            if !length.is_finite() || length <= 1.0e-15 {
                return Err(ExportError::UnsupportedGeometry(
                    "mesh contains a vertex with an undefined averaged normal".to_owned(),
                ));
            }
            Ok([
                to_f32(normal.x / length)?,
                to_f32(normal.y / length)?,
                to_f32(normal.z / length)?,
            ])
        })
        .collect()
}

fn to_f32(value: f64) -> Result<f32, ExportError> {
    let converted = value as f32;
    if converted.is_finite() {
        Ok(converted)
    } else {
        Err(ExportError::UnsupportedGeometry(
            "a coordinate or transform value exceeds the float32 range".to_owned(),
        ))
    }
}

fn position_bounds(positions: &[[f32; 3]]) -> Result<([f32; 3], [f32; 3]), ExportError> {
    let first = *positions.first().ok_or(ExportError::NoGeometry)?;
    let mut minimum = first;
    let mut maximum = first;

    for position in positions.iter().skip(1) {
        for (axis, component) in position.iter().enumerate() {
            minimum[axis] = minimum[axis].min(*component);
            maximum[axis] = maximum[axis].max(*component);
        }
    }
    Ok((minimum, maximum))
}

fn append_vec3_data(
    binary: &mut Vec<u8>,
    values: &[[f32; 3]],
) -> Result<(usize, usize), ExportError> {
    align_binary(binary);
    let offset = binary.len();
    for value in values {
        for component in value {
            binary.extend_from_slice(&component.to_le_bytes());
        }
    }
    checked_view_range(offset, binary.len() - offset)
}

fn append_u32_data(binary: &mut Vec<u8>, values: &[u32]) -> Result<(usize, usize), ExportError> {
    align_binary(binary);
    let offset = binary.len();
    for value in values {
        binary.extend_from_slice(&value.to_le_bytes());
    }
    checked_view_range(offset, binary.len() - offset)
}

fn align_binary(binary: &mut Vec<u8>) {
    while !binary.len().is_multiple_of(4) {
        binary.push(0);
    }
}

fn checked_view_range(offset: usize, length: usize) -> Result<(usize, usize), ExportError> {
    u32::try_from(offset).map_err(|_| ExportError::FileTooLarge)?;
    u32::try_from(length).map_err(|_| ExportError::FileTooLarge)?;
    Ok((offset, length))
}

fn push_buffer_view(
    views: &mut Vec<Value>,
    offset: usize,
    length: usize,
    target: u32,
) -> Result<usize, ExportError> {
    let offset = u32::try_from(offset).map_err(|_| ExportError::FileTooLarge)?;
    let length = u32::try_from(length).map_err(|_| ExportError::FileTooLarge)?;
    let index = views.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": length,
        "target": target
    }));
    Ok(index)
}

fn encode_glb(document: Value, mut binary: Vec<u8>) -> Result<Vec<u8>, ExportError> {
    let mut json_chunk = serde_json::to_vec(&document)
        .map_err(|error| ExportError::Serialization(error.to_string()))?;
    while json_chunk.len() % 4 != 0 {
        json_chunk.push(b' ');
    }

    while !binary.len().is_multiple_of(4) {
        binary.push(0);
    }

    let json_length = u32::try_from(json_chunk.len()).map_err(|_| ExportError::FileTooLarge)?;
    let binary_length = u32::try_from(binary.len()).map_err(|_| ExportError::FileTooLarge)?;
    let total_length = 12_usize
        .checked_add(8)
        .and_then(|length| length.checked_add(json_chunk.len()))
        .and_then(|length| length.checked_add(8))
        .and_then(|length| length.checked_add(binary.len()))
        .ok_or(ExportError::FileTooLarge)?;
    let total_length = u32::try_from(total_length).map_err(|_| ExportError::FileTooLarge)?;

    let mut glb = Vec::with_capacity(total_length as usize);
    glb.extend_from_slice(GLB_MAGIC);
    glb.extend_from_slice(&GLB_VERSION.to_le_bytes());
    glb.extend_from_slice(&total_length.to_le_bytes());

    glb.extend_from_slice(&json_length.to_le_bytes());
    glb.extend_from_slice(&JSON_CHUNK_TYPE.to_le_bytes());
    glb.extend_from_slice(&json_chunk);

    glb.extend_from_slice(&binary_length.to_le_bytes());
    glb.extend_from_slice(&BIN_CHUNK_TYPE.to_le_bytes());
    glb.extend_from_slice(&binary);

    Ok(glb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::{Transform, Vec3};
    use vre_geometry::Mesh;
    use vre_scene::Scene;

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero identifier")
    }

    fn sample_scene() -> Scene {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(id(2), "Aether Relic", Transform::IDENTITY)
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "blade",
                Transform::IDENTITY,
                Mesh::cuboid(Vec3::new(0.2, 1.0, 0.04)).expect("mesh"),
            )
            .expect("component");
        scene
    }

    #[test]
    fn exports_a_valid_glb_container_with_scene_hierarchy() {
        let scene = sample_scene();
        let glb = export_glb(&scene).expect("GLB export");

        assert_eq!(&glb[0..4], GLB_MAGIC);
        assert_eq!(
            u32::from_le_bytes(glb[4..8].try_into().expect("version bytes")),
            2
        );
        assert_eq!(
            u32::from_le_bytes(glb[8..12].try_into().expect("length bytes")) as usize,
            glb.len()
        );

        let json_length = u32::from_le_bytes(glb[12..16].try_into().expect("JSON length")) as usize;
        let json_type = u32::from_le_bytes(glb[16..20].try_into().expect("JSON type"));
        assert_eq!(json_type, JSON_CHUNK_TYPE);

        let json_end = 20 + json_length;
        let document: Value = serde_json::from_slice(&glb[20..json_end]).expect("GLB JSON");
        assert_eq!(document["asset"]["version"], "2.0");
        assert_eq!(document["nodes"].as_array().expect("nodes").len(), 2);
        assert_eq!(document["nodes"][0]["children"][0], 1);
        assert_eq!(document["nodes"][1]["name"], "blade");
        assert_eq!(document["nodes"][1]["mesh"], 0);
        assert_eq!(document["meshes"].as_array().expect("meshes").len(), 1);
        assert_eq!(
            document["accessors"].as_array().expect("accessors").len(),
            3
        );

        let bin_header_end = json_end.checked_add(8).expect("binary header end");
        assert!(
            bin_header_end <= glb.len(),
            "GLB binary header is truncated"
        );
        let bin_length = u32::from_le_bytes(
            glb[json_end..json_end + 4]
                .try_into()
                .expect("binary length"),
        ) as usize;
        let bin_type = u32::from_le_bytes(
            glb[json_end + 4..bin_header_end]
                .try_into()
                .expect("binary type"),
        );
        assert_eq!(bin_type, BIN_CHUNK_TYPE);
        assert_eq!(bin_header_end + bin_length, glb.len());
    }

    #[test]
    fn rejects_transform_values_outside_the_glb_float32_range() {
        let mut scene = sample_scene();
        scene
            .node_mut(id(3))
            .expect("component")
            .transform_mut()
            .translation = Vec3::new(f64::MAX, 0.0, 0.0);

        assert!(matches!(
            export_glb(&scene),
            Err(ExportError::UnsupportedGeometry(_))
        ));
    }

    #[test]
    fn rejects_scenes_without_mesh_geometry() {
        let scene = Scene::new(id(1));
        assert_eq!(export_glb(&scene), Err(ExportError::NoGeometry));
    }

    #[test]
    fn preserves_local_component_transform() {
        let mut scene = sample_scene();
        scene
            .node_mut(id(3))
            .expect("component")
            .transform_mut()
            .translation = Vec3::new(1.0, 2.0, 3.0);

        let glb = export_glb(&scene).expect("GLB export");
        let json_length = u32::from_le_bytes(glb[12..16].try_into().expect("JSON length")) as usize;
        let document: Value = serde_json::from_slice(&glb[20..20 + json_length]).expect("GLB JSON");
        assert_eq!(document["nodes"][1]["translation"], json!([1.0, 2.0, 3.0]));
    }
}
