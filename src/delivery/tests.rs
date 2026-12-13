use super::*;
use vre_core::Part;

fn sample() -> Scene {
    Scene {
        id: "test".into(),
        name: "Relief".into(),
        brief: String::new(),
        parts: vec![
            Part {
                relations: Vec::new(),
                role: None,
                provenance: None,
                id: "group".into(),
                name: "Group".into(),
                parent: None,
                mesh: None,
                material: Material::default(),
            },
            Part {
                relations: Vec::new(),
                role: None,
                provenance: None,
                id: "face".into(),
                name: "Stone".into(),
                parent: Some("group".into()),
                material: Material {
                    color: [0.5, 0.0, 1.0],
                    metallic: 0.25,
                    roughness: 0.7,
                    ..Material::default()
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
    assert!(
        bake_ao(&scene, 256, 0.1)
            .unwrap_err()
            .message
            .contains("2 pixels")
    );
    scene.parts[1].mesh = None;
    assert!(bake_ao(&scene, 512, 0.1).is_err());
}

#[test]
fn material_finishes_and_smooth_normals_survive_a_round_trip() {
    let mut scene = sample();
    let part = &mut scene.parts[1];
    let material = &mut part.material;
    material.smooth = true;
    material.double_sided = true;
    material.emission = 0.6;
    material.grain = 0.25;
    material.transmission = 0.75;
    part.mesh.as_mut().unwrap().positions[3][2] = 1.25;
    let data = glb(&scene).unwrap();
    let end = 20 + u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&data[20..end]).unwrap();
    assert_eq!(doc["extensionsUsed"], json!(["KHR_materials_transmission"]));
    let mat = &doc["materials"][0];
    assert_eq!(
        mat["extensions"]["KHR_materials_transmission"]["transmissionFactor"],
        0.75
    );
    assert_eq!(mat["doubleSided"], true);
    assert!((mat["emissiveFactor"][2].as_f64().unwrap() - 0.6).abs() < 1e-6);
    let at = |i: usize| {
        let start = end + 8 + i * STRIDE + 12;
        &data[start..start + 12]
    };
    assert_eq!(at(0), at(3));
    assert_ne!(at(0), at(1));
    let restored = import_glb(&data).unwrap().compile().unwrap();
    assert_eq!(scene, restored);
    assert_eq!(data, glb(&restored).unwrap());

    let plain = glb(&sample()).unwrap();
    let n = 20 + u32::from_le_bytes(plain[12..16].try_into().unwrap()) as usize;
    let legacy: Value = serde_json::from_slice(&plain[20..n]).unwrap();
    assert!(legacy.get("extensionsUsed").is_none());
    assert_eq!(
        legacy["materials"][0]["extras"],
        json!({"vre_srgb":[0.5,0.,1.]})
    );
}

#[test]
fn dense_assemblies_keep_shared_palettes_and_enforce_the_node_limit() {
    let mut scene = sample();
    let template = scene.parts[1].clone();
    for i in 2..1024 {
        let mut part = template.clone();
        part.id = format!("leaf_{i}");
        scene.parts.push(part);
    }
    let doc = import_glb(&glb(&scene).unwrap()).unwrap();
    assert_eq!(doc.materials.len(), 1);
    assert_eq!(doc.compile().unwrap(), scene);
    let mut extra = template;
    extra.id = "one_too_many".into();
    scene.parts.push(extra);
    assert!(glb(&scene).is_err());
    let mut invalid = doc;
    let mut extra = invalid.parts[1].clone();
    extra.id = "one_too_many".into();
    invalid.parts.push(extra);
    assert!(invalid.compile().is_err());
}

#[test]
fn finish_channels_are_bounded_on_both_entry_points() {
    for value in [-0.01, 1.01, f32::NAN] {
        for key in ["emission", "transmission", "grain"] {
            let mut s = sample();
            let mut doc = import_glb(&glb(&s).unwrap()).unwrap();
            let m = &mut s.parts[1].material;
            match key {
                "emission" => m.emission = value,
                "transmission" => m.transmission = value,
                _ => m.grain = value,
            }
            doc.materials.insert("face".into(), m.clone());
            assert!(glb(&s).is_err());
            assert!(doc.compile().is_err());
        }
    }
}

#[test]
fn static_profile_preserves_vcl4_intent_and_revalidates_its_targets() {
    let mut scene = sample();
    let part = &mut scene.parts[1];
    part.role = Some("bead".into());
    part.provenance = Some(vre_core::PartProvenance {
        kind: vre_core::Origin::Completed,
        evidence: "Back reconstructed by symmetry".into(),
    });
    part.relations.push(vre_core::Relation::Free {});
    let data = glb(&scene).unwrap();
    let doc = import_glb(&data).unwrap();
    assert_eq!(doc.version, 4);
    let restored = doc.compile().unwrap();
    assert_eq!(restored, scene);
    assert_eq!(glb(&restored).unwrap(), data);
    scene.parts[1].relations = vec![vre_core::Relation::InsetInto {
        target: "missing".into(),
    }];
    assert!(import_glb(&glb(&scene).unwrap()).is_err());
}

#[test]
fn indexed_profile_shares_smooth_corners_but_respects_creases_and_indices() {
    let mut scene = sample();
    let encode = |scene: &Scene| {
        let (data, n) = super::encode(scene, Profile::Indexed).unwrap();
        let recovered = import_glb(&data).unwrap().compile().unwrap();
        assert_eq!(recovered, *scene);
        assert_eq!(
            glb_with_profile(&recovered, Profile::Indexed).unwrap(),
            data
        );
        (data, n)
    };
    let (mut bytes, n) = encode(&scene);
    assert_eq!(n, 4);
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
    let primitive = &doc["meshes"][0]["primitives"][0];
    assert!(primitive["attributes"].get("TEXCOORD_0").is_none());
    assert_eq!(primitive["indices"], 3);
    assert_eq!(doc["accessors"][3]["count"], 6);
    assert_eq!(doc["accessors"][3]["componentType"], 5123);
    let end = bytes.len();
    bytes[end - 2..].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(import_glb(&bytes).is_err());
    scene.parts[1].mesh.as_mut().unwrap().positions[3][2] += 0.1;
    assert_eq!(encode(&scene).1, 6);
    scene.parts[1].material.smooth = true;
    assert_eq!(encode(&scene).1, 4);
    scene.parts[1].mesh.as_mut().unwrap().indices.pop();
    scene.parts[1].mesh.as_mut().unwrap().positions.pop();
    assert_eq!(encode(&scene).1, 3);
}

#[test]
fn indexed_large_mesh_uses_u32_without_the_restart_index() {
    let mut scene = sample();
    let mesh = scene.parts[1].mesh.as_mut().unwrap();
    mesh.positions.clear();
    mesh.indices.clear();
    for i in 0..21846 {
        let x = i as f32 * 0.01;
        mesh.positions
            .extend([[x, 0., 0.], [x + 1., 0., 0.], [x, 1., 0.]]);
        mesh.indices.push([i * 3, i * 3 + 1, i * 3 + 2]);
    }
    let bytes = glb_with_profile(&scene, Profile::Indexed).unwrap();
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&bytes[20..20 + len]).unwrap();
    assert_eq!(doc["accessors"][3]["componentType"], 5125);
    assert_eq!(import_glb(&bytes).unwrap().compile().unwrap(), scene);
}

#[test]
fn material_on_a_meshless_group_survives_both_profiles() {
    let mut scene = sample();
    scene.parts[0].material.metallic = 0.7;
    for profile in [Profile::Indexed, Profile::Atlas] {
        let bytes = glb_with_profile(&scene, profile).unwrap();
        let recovered = import_glb(&bytes).unwrap().compile().unwrap();
        assert_eq!(recovered.parts, scene.parts);
    }
}
