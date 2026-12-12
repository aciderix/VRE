use super::*;
use vre_core::Part;

fn sample() -> Scene {
    Scene {
        id: "test".into(),
        name: "Relief".into(),
        brief: String::new(),
        parts: vec![
            Part {
                id: "group".into(),
                name: "Group".into(),
                parent: None,
                mesh: None,
                material: Material::default(),
            },
            Part {
                id: "face".into(),
                name: "Stone".into(),
                parent: Some("group".into()),
                material: Material {
                    color: [0.5, 0.0, 1.0],
                    metallic: 0.25,
                    roughness: 0.7,
                },
                mesh: Some(Mesh {
                    positions: vec![[1., 0., 1.], [2., 0., 1.], [2., 1., 1.], [1., 1., 1.]],
                    indices: vec![[0, 1, 2], [0, 2, 3]],
                }),
            },
        ],
    }
}

#[test]
fn glb_layout_normals_and_uvs() {
    let source = sample();
    let data = glb(&source).unwrap();
    let word = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
    assert_eq!(&data[0..4], b"glTF");
    assert_eq!((word(4), word(8)), (2, data.len()));
    let start = 20 + word(12);
    assert_eq!(start % 4, 0);
    assert_eq!(&data[16..20], b"JSON");
    let doc: Value = serde_json::from_slice(&data[20..start]).unwrap();
    assert_eq!(doc["scenes"][0]["nodes"], json!([0]));
    assert_eq!(doc["nodes"][0]["children"], json!([1]));
    assert_eq!(doc["nodes"][1]["mesh"], 0);
    assert_eq!(doc["accessors"][0]["count"], 6);
    assert_eq!(doc["accessors"][0]["min"], json!([1., 0., 1.]));
    assert_eq!(doc["accessors"][0]["max"], json!([2., 1., 1.]));
    assert_eq!(doc["bufferViews"][0]["byteStride"], STRIDE);
    let pbr = &doc["materials"][0]["pbrMetallicRoughness"];
    assert_eq!(pbr["metallicFactor"], 0.25);
    assert!((pbr["baseColorFactor"][0].as_f64().unwrap() - 0.214041).abs() < 1e-6);
    assert_eq!(word(start), 6 * STRIDE);
    assert_eq!(&data[start + 4..start + 8], b"BIN\0");
    for (i, v) in data[start + 8..].as_chunks::<STRIDE>().0.iter().enumerate() {
        let f = |i: usize| f32::from_le_bytes(v[i * 4..i * 4 + 4].try_into().unwrap());
        assert_eq!([f(3), f(4), f(5)], [0., 0., 1.]);
        assert!((0.0..1.0).contains(&f(6)));
        assert!((0.0..1.0).contains(&f(7)));
        assert_eq!(f(6) < 0.5, i < 3);
    }
    let document = import_glb(&data).unwrap();
    assert_eq!(document.compile().unwrap(), source);
    assert_eq!(document.provenance.unwrap()["kind"], "imported");
}

#[test]
fn invalid_sources_and_altered_archives_are_rejected() {
    let mut scene = sample();
    let mut bytes = glb(&scene).unwrap();
    for end in 0..bytes.len() {
        assert!(import_glb(&bytes[..end]).is_err());
    }
    let len = bytes.len();
    bytes[len - 4..].copy_from_slice(&f32::INFINITY.to_le_bytes());
    assert!(import_glb(&bytes).is_err());
    scene.parts[0].parent = Some("face".into());
    assert!(glb(&scene).is_err());
    scene.parts[0].parent = None;
    scene.parts[1].mesh.as_mut().unwrap().indices[0][0] = 42;
    assert_eq!(inspect(&scene)["valid"], false);
    assert!(glb(&scene).is_err());
    scene.parts.pop();
    assert!(glb(&scene).is_err());
    assert!(inspect(&scene)["bounds"].is_null());
}

#[test]
fn spatial_queries_and_topology_detect_winding_errors() {
    let mut scene = sample();
    let mut other = scene.parts[1].clone();
    other.id = "second".into();
    other.mesh.as_mut().unwrap().indices[0].reverse();
    for p in &mut other.mesh.as_mut().unwrap().positions {
        p[0] += 1.5;
    }
    scene.parts.push(other);
    let report = inspect(&scene);
    assert_eq!(report["contact_count"], 0);
    assert_eq!(report["parts"][1]["nearest_bounds"]["distance"], 0.5);
    assert_eq!(report["parts"][1]["topology"]["area_m2"], 1.);
    assert_eq!(report["parts"][1]["topology"]["boundary_edges"], 4);
    assert_eq!(report["parts"][1]["topology"]["winding_conflicts"], 0);
    assert_eq!(report["parts"][2]["topology"]["winding_conflicts"], 1);
    for p in &mut scene.parts[2].mesh.as_mut().unwrap().positions {
        p[0] -= 0.5;
    }
    assert_eq!(inspect(&scene)["contacts"][0]["kind"], "touch");
}

fn grayscale(png: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(png).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type, info.bit_depth),
        (256, 256, png::ColorType::Grayscale, png::BitDepth::Eight)
    );
    pixels
}

#[test]
fn ambient_accessibility_matches_exported_tiles_and_world_distance() {
    // Eight triangles exercise the BVH split and a 3x3 atlas. Deliberately
    // order meshes by neither height nor adjacency to catch tile permutations.
    let mut scene = sample();
    for (name, z) in [("roof", 1.01), ("lower", 0.0), ("floor", -0.01)] {
        let mut part = scene.parts[1].clone();
        part.id = name.into();
        for p in &mut part.mesh.as_mut().unwrap().positions {
            p[2] = z
        }
        scene.parts.push(part);
    }
    let unobstructed = bake_ao(&scene, 256, 0.001).unwrap();
    assert!(grayscale(&unobstructed).iter().all(|&a| a == 255));
    let bytes = bake_ao(&scene, 256, 0.1).unwrap();
    assert_eq!(bytes, bake_ao(&scene, 256, 0.1).unwrap());
    let texels = grayscale(&bytes);
    let data = glb(&scene).unwrap();
    let json_size = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let binary = &data[20 + json_size + 8..];
    for (face, vertices) in binary.as_chunks::<{ 3 * STRIDE }>().0.iter().enumerate() {
        let center = |offset: usize| {
            let sum: f32 = vertices
                .as_chunks::<STRIDE>()
                .0
                .iter()
                .map(|p| f32::from_le_bytes(p[offset..offset + 4].try_into().unwrap()))
                .sum();
            (sum / 3.0 * 256.0) as usize
        };
        let expected = if matches!(face, 0 | 1 | 6 | 7) {
            0
        } else {
            255
        };
        assert_eq!(
            texels[center(28) * 256 + center(24)],
            expected,
            "face {face}"
        );
    }
}

#[test]
fn bake_rejects_bad_requests_before_tracing() {
    let mut scene = sample();
    for bad in [0, 64, 255, 257, 8192, u32::MAX] {
        assert!(bake_ao(&scene, bad, 0.1).is_err())
    }
    for bad in [-0.5, 0., f32::INFINITY, f32::NAN] {
        assert!(bake_ao(&scene, 256, bad).is_err())
    }
    scene.parts[1].mesh.as_mut().unwrap().indices = vec![[0, 1, 2]; 16_385];
    assert!(bake_ao(&scene, 256, 0.1).unwrap_err().contains("2 pixels"));
    scene.parts[1].mesh = None;
    assert!(bake_ao(&scene, 512, 0.1).is_err());
}
