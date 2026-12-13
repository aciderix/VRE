//! Derive a lighter VCL source by retessellating editable shapes.
//! Keep authored silhouettes, repetition counts, recipe references and controls.
use serde_json::Value;
use std::collections::BTreeSet;
use vre_core::{Document, Result};

/// Ratio is the target fraction of triangles retained, strictly between 0 and 1.
/// Fixed geometry and minimum counts can keep the result above the target.
pub fn lod(doc: &Document, ratio: f32) -> Result<Document> {
    if !(ratio > 0. && ratio < 1.) {
        return Err("LOD ratio must be a finite fraction between 0 and 1, exclusive".into());
    }
    let before = triangles(doc)?;
    let mut derived = doc.clone();
    let mut visited = BTreeSet::new();
    for part in &mut derived.parts {
        let Some(shape) = part.shape.as_mut() else {
            continue;
        };
        // Resolve only the active template. Shared definitions change once,
        // and calls (including expressions in their arguments) stay intact.
        let mut call = shape.get("recipe").and_then(Value::as_str);
        while let Some(id) = call {
            if !visited.insert(id.to_owned()) {
                break;
            }
            let source = &doc
                .recipes
                .get(id)
                .ok_or_else(|| vre_core::Error::not_found("recipe", id))?
                .shape;
            call = source.get("recipe").and_then(Value::as_str);
        }
        reduce(shape, ratio);
    }
    for (name, recipe) in &mut derived.recipes {
        if visited.contains(name.as_str()) {
            reduce(&mut recipe.shape, ratio);
        }
    }
    let after = triangles(&derived)?;
    if after >= before {
        return Err(vre_core::Error::precondition(format!(
            "LOD produced no triangle reduction ({before} to {after})"
        )));
    }
    Ok(derived)
}

fn triangles(doc: &Document) -> Result<usize> {
    Ok(doc
        .compile()?
        .parts
        .iter()
        .filter_map(|p| p.mesh.as_ref())
        .map(|m| m.indices.len())
        .sum())
}

/// Update only integer tessellation fields. Never replace a parameter binding.
/// Return the retained fraction of samples on this axis.
fn scale_count(shape: &mut Value, key: &str, default: u64, min: u64, ratio: f32) -> f32 {
    let old = match shape.get(key) {
        None => default,
        Some(value) => match value.as_u64() {
            Some(n) => n,
            None => return 1.,
        },
    };
    let new = ((old as f32 * ratio).round() as u64).clamp(min, old);
    if new != old {
        shape[key] = new.into()
    }
    new as f32 / old as f32
}

fn reduce(shape: &mut Value, ratio: f32) {
    match shape.get("kind").and_then(Value::as_str) {
        Some("lathe") => {
            scale_count(shape, "segments", 3, 3, ratio);
        }
        Some("vector_wire") => {
            // Preserve the artist's curve tolerance in metres.
            scale_count(shape, "segments", 8, 3, ratio);
        }
        Some("sweep") => {
            // Share the reduction between the path and its cross section.
            let along = scale_count(shape, "subdivisions", 1, 1, ratio.sqrt());
            scale_count(shape, "segments", 8, 3, ratio / along);
        }
        Some("profile_sweep") => {
            scale_count(shape, "subdivisions", 1, 1, ratio);
        }
        Some("bezier_patch") => {
            let u = scale_count(shape, "u_segments", 2, 2, ratio.sqrt());
            scale_count(shape, "v_segments", 2, 2, ratio / u);
        }
        Some("volume") => {
            // Triangles on a sampled surface grow roughly with resolution².
            scale_count(shape, "resolution", 8, 8, ratio.sqrt());
        }
        Some("radial" | "path_array") => reduce(&mut shape["motif"], ratio),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shared_recipes_keep_their_bindings_and_reduce_once() {
        let doc:Document=serde_json::from_value(json!({
            "version":1,"id":"chain","name":"Paper chain","brief":"Nested rings",
            "parameters":{"width":0.02},
            "recipes":{
                "ring":{"parameters":{"r":0.01},"shape":{
                    "kind":"radial","count":3,"offset":[0.4,0.,0.],
                    "motif":{"kind":"sweep","path":[[0.,0.,0.],[0.1,0.,0.],[0.,0.1,0.]],"closed":true,"subdivisions":4,"radius":"$r"}
                }},
                "chain":{"parameters":{"w":0.02},"shape":{"recipe":"ring","args":{"r":"$w"}}},
                "spare":{"parameters":{},"shape":{"kind":"lathe","profile":[[0,0],[1,0],[1,1],[0,1]],"segments":64}}
            },
            "parts":[
                {"id":"a","name":"First","shape":{"recipe":"chain","args":{"w":"$width"}}},
                {"id":"b","name":"Second","shape":{"recipe":"ring","args":{"r":{"param":"width","scale":1.5}}}}
            ]
        })).unwrap();
        let lower = lod(&doc, 0.25).unwrap();
        assert_eq!(lower.parts, doc.parts);
        assert_eq!(lower.parameters, doc.parameters);
        let mut expected = doc.clone();
        let motif = &mut expected.recipes.get_mut("ring").unwrap().shape["motif"];
        motif["subdivisions"] = 2.into();
        motif["segments"] = 4.into();
        assert_eq!(lower, expected);
        assert_eq!(4 * triangles(&lower).unwrap(), triangles(&doc).unwrap());
    }

    #[test]
    fn curved_shapes_retain_profiles_and_control_points() {
        let points: Vec<_> = (0..16).map(|i| [i % 4, i / 4, i % 2]).collect();
        let doc:Document=serde_json::from_value(json!({
            "version":1,"id":"awning","name":"Awning","brief":"Fabric and trim",
            "parts":[
                {"id":"panel","name":"Panel","shape":{"kind":"bezier_patch","control_points":points,"u_segments":16,"v_segments":8}},
                {"id":"trim","name":"Trim","modifiers":[{"kind":"array","count":4,"step":[0,0.2,0]}],
                "shape":{"kind":"profile_sweep","path":[[0,0,0],[1,0,0],[2,1,1]],
                "profile":[[0,0],[0.02,0],[0.02,0.01]],"up":[0,0,1],"subdivisions":8}}
            ]
        })).unwrap();
        let lower = lod(&doc, 0.25).unwrap();
        let start_section = |doc: &Document| {
            let scene = doc.compile().unwrap();
            let trim = scene.parts[1].mesh.as_ref().unwrap();
            trim.positions[..3].to_vec()
        };
        assert_eq!(start_section(&doc), start_section(&lower));
        let mut expected = doc.clone();
        let panel = expected.parts[0].shape.as_mut().unwrap();
        panel["u_segments"] = 8.into();
        panel["v_segments"] = 4.into();
        expected.parts[1].shape.as_mut().unwrap()["subdivisions"] = 2.into();
        assert_eq!(lower, expected);
    }

    #[test]
    fn rejects_invalid_ratio_and_unavailable_reduction() {
        let doc:Document=serde_json::from_value(json!({
            "version":1,"id":"plate","name":"Plate","brief":"",
            "parts":[{"id":"base","name":"Base","shape":{"kind":"extrude","depth":1.,"profile":[[0.,0.],[1.,0.],[1.,1.]]}}]
        })).unwrap();
        for r in [f32::NAN, f32::INFINITY, 0., 1., -0.1, 2.] {
            assert!(lod(&doc, r).unwrap_err().message.contains("ratio"));
        }
        assert!(
            lod(&doc, 0.1)
                .unwrap_err()
                .message
                .contains("no triangle reduction")
        );
    }

    #[test]
    fn delivered_examples_reduce_without_new_boundary_or_winding_errors() {
        for file in [
            include_str!("../examples/relic.json"),
            include_str!("../examples/guardian.json"),
        ] {
            let doc: Document = serde_json::from_str(file).unwrap();
            let lower = lod(&doc, 0.4).unwrap();
            let report = crate::delivery::inspect(&lower.compile().unwrap());
            assert_eq!(report["valid"], true);
            assert_eq!(doc.parameters, lower.parameters);
            assert_eq!(doc.materials, lower.materials);
            assert_eq!(doc.parts.len(), lower.parts.len());
            for (p, q) in doc.parts.iter().zip(&lower.parts) {
                assert_eq!(p.id, q.id);
                assert_eq!(p.parent, q.parent);
            }
            for part in report["parts"].as_array().unwrap() {
                if let Some(topology) = part.get("topology") {
                    for key in ["boundary_edges", "winding_conflicts", "non_manifold_edges"] {
                        assert_eq!(topology[key], 0, "{} / {} / {key}", doc.id, part["id"]);
                    }
                }
            }
        }
    }
}
