//! Compact, untextured glTF profile. Source indices preserve intentional
//! splits. Incident faces share a vertex only when its normal also matches.
use super::{Bounds, triangle};
use serde_json::{Value, json};
use std::collections::HashMap;
use vre_core::Mesh;

pub(super) const STRIDE: usize = 28;

pub(super) fn index_width(vertices: usize) -> usize {
    // All-ones indices are reserved for primitive restart in glTF.
    if vertices <= u16::MAX as usize { 2 } else { 4 }
}

pub(super) fn write(
    mesh: &Mesh,
    bounds: Bounds,
    smooth: bool,
    bin: &mut Vec<u8>,
    views: &mut Vec<Value>,
    accessors: &mut Vec<Value>,
) -> (Value, usize) {
    let normals = smooth.then(|| crate::normals::smooth(mesh));
    let offset = bin.len();
    let mut keys = HashMap::new();
    let mut order = Vec::with_capacity(mesh.indices.len() * 3);
    for (face, &ids) in mesh.indices.iter().enumerate() {
        let [a, b, c] = triangle(mesh, ids);
        let flat = (b - a).cross(c - a).normalize().as_vec3();
        for (corner, source) in ids.into_iter().enumerate() {
            let normal = normals
                .as_ref()
                .map_or(flat, |n| n[face][corner])
                .to_array()
                .map(|x| if x == 0. { 0. } else { x });
            let key = (source, normal.map(f32::to_bits));
            let next = keys.len() as u32;
            let index = keys.entry(key).or_insert_with(|| {
                for x in mesh.positions[source as usize]
                    .into_iter()
                    .chain(normal)
                    .chain([source as f32])
                {
                    bin.extend(x.to_le_bytes());
                }
                next
            });
            order.push(*index);
        }
    }

    let vertices = keys.len();
    let view = views.len();
    let base = accessors.len();
    views.push(
        json!({"buffer":0, "byteOffset":offset, "byteLength":bin.len()-offset,
        "byteStride":STRIDE,"target":34962}),
    );
    for (byte_offset, format) in [(0, "VEC3"), (12, "VEC3"), (24, "SCALAR")] {
        accessors.push(
            json!({"bufferView":view,"byteOffset":byte_offset,"componentType":5126,
            "count":vertices,"type":format}),
        );
    }
    accessors[base]["min"] = json!(bounds.min.to_array());
    accessors[base]["max"] = json!(bounds.max.to_array());
    let start = bin.len();
    let width = index_width(vertices);
    for i in &order {
        bin.extend_from_slice(&i.to_le_bytes()[..width]);
    }
    views.push(json!({"buffer":0,"byteOffset":start,"byteLength":bin.len()-start,"target":34963}));
    bin.resize(bin.len().next_multiple_of(4), 0);
    accessors.push(
        json!({"bufferView":view+1,"componentType":if width==2 {5123} else {5125},
        "count":order.len(),"type":"SCALAR"}),
    );
    (
        json!({"attributes":{"POSITION":base,"NORMAL":base+1,"_VRE_VERTEX":base+2},
        "indices":base+3}),
        vertices,
    )
}
