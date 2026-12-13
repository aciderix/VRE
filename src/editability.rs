//! How much of an asset an agent can change through its declared controls,
//! measured on the source rather than judged.
//!
//! ADR 0007 calls this the editability budget, the 3D counterpart of the
//! rule that an editable SVG must not be larger than its PNG: a source made
//! of explicit triangles, copied shapes and a handful of controls produces
//! the same picture as a parametric one, but an agent cannot redesign it.
//! Each measure is checked against its own limit; there is no overall score.
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use vre_core::Control;
use vre_core::{Document, Error, Result, Scene};

/// Limits for the budget. The defaults are the benchmark limits.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Budget {
    /// Largest share of source bytes spent on explicit triangles (`surface` shapes).
    pub raw_share_max: f64,
    /// Smallest share of mesh parts that at least one control moves or reshapes.
    pub driven_share_min: f64,
    /// Largest share of mesh parts whose literal shape repeats another part's.
    /// Repetition belongs in recipes, `radial` shapes or `array` modifiers.
    pub duplicate_share_max: f64,
    /// Largest number of controls that change nothing.
    pub inert_controls_max: usize,
    /// Smallest share of controls declared with unit, range and description.
    pub declared_share_min: f64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            raw_share_max: 0.05,
            driven_share_min: 0.25,
            duplicate_share_max: 0.10,
            inert_controls_max: 0,
            declared_share_min: 1.0,
        }
    }
}

/// Arguments of the `editability` tool.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// Also build every control at both ends of its declared range, or 10 %
    /// either side of an undeclared value, and report controls that change
    /// no part. Costs two compilations per control.
    #[serde(default)]
    pub probe: bool,
    #[serde(default)]
    pub budget: Budget,
}

fn compact_len(value: &Value) -> usize {
    serde_json::to_vec(value).map_or(0, |b| b.len())
}

/// Bytes of every `surface` object nested in `value`.
fn surface_bytes(value: &Value) -> usize {
    match value {
        Value::Object(map) if map.get("kind").and_then(Value::as_str) == Some("surface") => {
            compact_len(value)
        }
        Value::Object(map) => map.values().map(surface_bytes).sum(),
        Value::Array(items) => items.iter().map(surface_bytes).sum(),
        _ => 0,
    }
}

/// Whether a node's geometry includes explicit triangles, directly, nested
/// in a repetition or through the recipes it calls.
fn has_surface(doc: &Document, shape: &Value, depth: usize) -> bool {
    if depth > 32 {
        return false;
    }
    if let Some(name) = shape.get("recipe").and_then(Value::as_str) {
        return doc
            .recipes
            .get(name)
            .is_some_and(|r| has_surface(doc, &r.shape, depth + 1));
    }
    surface_bytes(shape) > 0
}

fn shape_counts(value: &Value, counts: &mut BTreeMap<&'static str, usize>) {
    match value {
        Value::Object(map) => {
            match map.get("kind").and_then(Value::as_str) {
                Some("radial") => *counts.entry("radial").or_default() += 1,
                Some("path_array") => *counts.entry("path_array").or_default() += 1,
                _ => (),
            }
            if map.get("recipe").is_some() {
                *counts.entry("recipe_calls").or_default() += 1;
            }
            map.values().for_each(|v| shape_counts(v, counts));
        }
        Value::Array(items) => items.iter().for_each(|v| shape_counts(v, counts)),
        _ => {}
    }
}

fn share(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}

/// Values tried when probing one control.
fn probes(doc: &Document, key: &str) -> Vec<f32> {
    let p = &doc.parameters[key];
    match (p.min, p.max) {
        (Some(min), Some(max)) => [min, max].into_iter().filter(|v| *v != p.value).collect(),
        _ => {
            let step = (p.value.abs() * 0.1).max(0.001);
            [p.value - step, p.value + step]
                .into_iter()
                .filter(|v| p.check(key, *v).is_ok())
                .collect()
        }
    }
}

/// Parts changed, added or removed.
fn changed_parts(base: &Scene, other: &Scene) -> usize {
    let changed = other
        .parts
        .iter()
        .filter(|part| !base.parts.contains(part))
        .count();
    let removed = base
        .parts
        .iter()
        .filter(|part| !other.parts.iter().any(|p| p.id == part.id))
        .count();
    changed + removed
}

/// Measure `doc`, compiled as `scene`, against `query.budget`.
pub fn report(doc: &Document, scene: &Scene, query: &Query) -> Result<Value> {
    report_with(doc, scene, query, &Control::new())
}

/// [`report`], reporting each probed control to `control` and stopping
/// between builds once it is cancelled.
pub fn report_with(
    doc: &Document,
    scene: &Scene,
    query: &Query,
    control: &Control,
) -> Result<Value> {
    let source = serde_json::to_value(doc).map_err(|e| Error::internal(e.to_string()))?;
    let source_bytes = compact_len(&source);
    let triangles_of: BTreeMap<&str, usize> = scene
        .parts
        .iter()
        .filter_map(|p| p.mesh.as_ref().map(|m| (p.id.as_str(), m.indices.len())))
        .collect();
    let triangles: usize = triangles_of.values().sum();
    let mesh_parts = triangles_of.len();

    // Explicit triangles in node shapes and in recipe bodies, each counted once.
    let mut raw_bytes: usize = doc
        .parts
        .iter()
        .filter_map(|n| n.shape.as_ref())
        .filter(|s| s.get("recipe").is_none())
        .map(surface_bytes)
        .sum();
    raw_bytes += doc
        .recipes
        .values()
        .map(|r| surface_bytes(&r.shape))
        .sum::<usize>();
    let raw_parts: Vec<&str> = doc
        .parts
        .iter()
        .filter(|n| n.shape.as_ref().is_some_and(|s| has_surface(doc, s, 0)))
        .map(|n| n.id.as_str())
        .collect();
    // Scene parts generated from each declaration by repetition and mirroring.
    let instances = doc.instances(&doc.values()?)?;
    let raw_triangles: usize = instances
        .iter()
        .filter(|i| raw_parts.contains(&i.node.id.as_str()))
        .filter_map(|i| triangles_of.get(i.id.as_str()))
        .sum();
    let generated = instances.iter().filter(|i| i.id != i.node.id).count();

    // Controls: declared, unused and, when probed, inert.
    let dependencies = doc.dependencies();
    let declared = doc
        .parameters
        .values()
        .filter(|p| {
            p.unit.is_some() && p.min.is_some() && p.max.is_some() && p.description.is_some()
        })
        .count();
    let unused: Vec<&String> = dependencies
        .iter()
        .filter(|(_, parts)| parts.is_empty())
        .map(|(key, _)| key)
        .collect();
    let driving: Map<String, Value> = dependencies
        .iter()
        .map(|(key, parts)| {
            let meshes = parts
                .iter()
                .filter(|id| triangles_of.contains_key(id.as_str()))
                .count();
            (key.clone(), json!(meshes))
        })
        .collect();
    let driven: BTreeSet<&str> = dependencies
        .values()
        .flatten()
        .map(String::as_str)
        .filter(|id| triangles_of.contains_key(id))
        .collect();
    let driven_triangles: usize = driven.iter().filter_map(|id| triangles_of.get(id)).sum();

    let mut inert: Vec<String> = unused.iter().map(|k| (*k).clone()).collect();
    let mut probed = Vec::new();
    if query.probe {
        let total = doc.parameters.len() as u64;
        for (index, key) in doc.parameters.keys().enumerate() {
            control.step(format!("probe {key}"), index as u64, Some(total))?;
            if dependencies[key].is_empty() {
                continue;
            }
            let mut changed = 0;
            let mut errors = Vec::new();
            let values = probes(doc, key);
            for &value in &values {
                let mut trial = doc.clone();
                if let Some(p) = trial.parameters.get_mut(key) {
                    p.value = value;
                }
                match trial.compile() {
                    Ok(other) => changed = changed.max(changed_parts(scene, &other)),
                    Err(error) => errors.push(json!({"value": value, "code": error.code})),
                }
            }
            if changed == 0 && errors.is_empty() {
                inert.push(key.clone());
            }
            probed.push(
                json!({"key": key, "values": values, "changed_parts": changed, "errors": errors}),
            );
        }
    }

    // Literal shapes repeated verbatim instead of reused.
    let mut groups: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for node in &doc.parts {
        if let Some(shape) = &node.shape
            && shape.get("recipe").is_none()
        {
            groups.entry(shape.to_string()).or_default().push(&node.id);
        }
    }
    let duplicate_groups: Vec<&Vec<&str>> = groups.values().filter(|g| g.len() > 1).collect();
    let duplicates: usize = duplicate_groups.iter().map(|g| g.len() - 1).sum();
    let mut counts = BTreeMap::new();
    for node in &doc.parts {
        if let Some(shape) = &node.shape {
            shape_counts(shape, &mut counts);
        }
    }
    let arrays = doc
        .parts
        .iter()
        .flat_map(|n| &n.modifiers)
        .filter(|m| matches!(m, vre_core::Modifier::Array { .. }))
        .count();

    let controls = doc.parameters.len();
    let b = &query.budget;
    let checks = [
        (
            "raw_share",
            share(raw_bytes, source_bytes),
            "max",
            b.raw_share_max,
        ),
        (
            "driven_share",
            share(driven.len(), mesh_parts),
            "min",
            b.driven_share_min,
        ),
        (
            "duplicate_share",
            share(duplicates, mesh_parts),
            "max",
            b.duplicate_share_max,
        ),
        (
            "inert_controls",
            inert.len() as f64,
            "max",
            b.inert_controls_max as f64,
        ),
        (
            "declared_share",
            if controls == 0 {
                1.0
            } else {
                share(declared, controls)
            },
            "min",
            b.declared_share_min,
        ),
    ];
    let mut budget = Map::new();
    let mut failed = Vec::new();
    for (name, value, kind, limit) in checks {
        let pass = if kind == "max" {
            value <= limit
        } else {
            value >= limit
        };
        if !pass {
            failed.push(name);
        }
        budget.insert(
            name.into(),
            json!({"value": value, kind: limit, "pass": pass}),
        );
    }
    Ok(json!({
        "asset": doc.id,
        "source_bytes": source_bytes,
        "triangles": triangles,
        "bytes_per_triangle": share(source_bytes, triangles),
        "parts": {"total": scene.parts.len(), "declared": doc.parts.len(), "mesh": mesh_parts},
        "raw": {
            "parts": raw_parts.len(), "bytes": raw_bytes, "triangles": raw_triangles,
            "examples": raw_parts.iter().take(8).collect::<Vec<_>>()
        },
        "controls": {
            "count": controls, "declared": declared, "derived": doc.derived.len(),
            "unused": unused, "inert": if query.probe { json!(inert) } else { Value::Null },
            "mesh_parts_driven": driving, "probes": if query.probe { json!(probed) } else { Value::Null }
        },
        "driven": {"parts": driven.len(), "triangle_share": share(driven_triangles, triangles)},
        "repetition": {
            "recipe_calls": counts.get("recipe_calls").copied().unwrap_or(0),
            "radial_shapes": counts.get("radial").copied().unwrap_or(0),
            "path_arrays": counts.get("path_array").copied().unwrap_or(0),
            "array_modifiers": arrays,
            "repeated_nodes": doc.parts.iter().filter(|n| n.repeat.is_some()).count(),
            "mirrored_nodes": doc.parts.iter().filter(|n| n.mirror.is_some()).count(),
            "generated_parts": generated,
            "duplicated_parts": duplicates,
            "duplicate_examples": duplicate_groups.iter().take(5).map(|g| g.iter().take(4).collect::<Vec<_>>()).collect::<Vec<_>>()
        },
        "budget": budget,
        "failed": failed,
        "note": "Measures of the source, not of artistic quality. Probing compiles every control at its bounds."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Document {
        serde_json::from_value(json!({
            "version":1,"id":"set","name":"Set","brief":"",
            "parameters":{
                "height":{"value":0.3,"unit":"m","min":0.2,"max":0.4,"description":"Height of the pole."},
                "spare":0.5,
                "flat":{"value":1,"unit":"ratio","min":1,"max":2,"description":"Multiplies a zero offset."}
            },
            "parts":[
                {"id":"pole","name":"Pole","shape":{"kind":"sweep","path":[[0,0,0],[0,{"param":"height"},0]],"radius":0.01}},
                {"id":"peg_a","name":"Peg A","position":[{"param":"flat","scale":0},0,0],"shape":{"kind":"gem","radius":0.02,"depth":0.02}},
                {"id":"peg_b","name":"Peg B","position":[0.1,0,0],"shape":{"kind":"gem","radius":0.02,"depth":0.02}},
                {"id":"plate","name":"Plate","shape":{"kind":"surface",
                    "positions":[[0,0,0],[1,0,0],[0,1,0]],"indices":[[0,1,2]]}}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn measures_raw_driven_duplicated_and_inert_parts() {
        let doc = doc();
        let scene = doc.compile().unwrap();
        let report = report(
            &doc,
            &scene,
            &Query {
                probe: true,
                budget: Budget::default(),
            },
        )
        .unwrap();
        assert_eq!(report["raw"]["parts"], 1);
        assert_eq!(report["raw"]["examples"], json!(["plate"]));
        assert!(report["budget"]["raw_share"]["value"].as_f64().unwrap() > 0.05);
        assert_eq!(report["repetition"]["duplicated_parts"], 1);
        assert_eq!(report["controls"]["unused"], json!(["spare"]));
        // `flat` is referenced but its zero scale makes it change nothing.
        assert_eq!(report["controls"]["inert"], json!(["spare", "flat"]));
        assert_eq!(report["driven"]["parts"], 2);
        assert_eq!(report["budget"]["declared_share"]["pass"], false);
        let failed: Vec<_> = report["failed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(failed.contains(&"raw_share") && failed.contains(&"inert_controls"));
        // Without probing, only unreferenced controls count as inert.
        let quick = super::report(&doc, &scene, &Query::default()).unwrap();
        assert!(quick["controls"]["inert"].is_null());
        assert_eq!(quick["budget"]["inert_controls"]["value"], 1.0);
    }
}
