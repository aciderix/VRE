//! Reproducible, read-only visual evidence for critique and variant selection.
use crate::{
    delivery,
    render::{self, Camera, Mode},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use vre_core::{Change, Document, Result, Scene};

#[cfg(test)]
mod tests;

const SIZE: usize = 192;
const ANGLES: [(f32, f32); 4] = [(0., 0.), (35., 12.), (90., 0.), (180., 0.)];

fn cameras(scene: &Scene) -> Result<Vec<Camera>> {
    ANGLES
        .iter()
        .map(|&(yaw, pitch)| {
            let camera = Camera {
                width: SIZE as u32,
                height: SIZE as u32,
                yaw,
                pitch,
                mode: Mode::Ids,
                ..Camera::default()
            };
            Ok(render::render(scene, &camera)?.fixed_camera())
        })
        .collect()
}

type Color = [u8; 3];
const EMPTY: Color = [0; 3];

fn mask(frame: &render::Frame) -> Vec<Color> {
    frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| [r, g, b])
        .collect()
}

/// Count the pixels with support from the same component in all four axial
/// directions. This detects hairline motifs even when many copies fill the frame.
fn coverage(mask: &[Color]) -> HashMap<Color, (usize, usize)> {
    let mut counts = HashMap::new();
    for (i, &id) in mask.iter().enumerate() {
        if id == EMPTY {
            continue;
        }
        let (total, core) = counts.entry(id).or_insert((0, 0));
        *total += 1;
        if i >= SIZE
            && i + SIZE < mask.len()
            && !i.is_multiple_of(SIZE)
            && !(i + 1).is_multiple_of(SIZE)
            && [i - 1, i + 1, i - SIZE, i + SIZE]
                .iter()
                .all(|&j| mask[j] == id)
        {
            *core += 1;
        }
    }
    counts
}

fn issue(visible: usize, core: usize) -> Option<(&'static str, &'static str)> {
    if visible == 0 {
        Some((
            "unseen",
            "Check an isolated view and a new camera angle for occlusion before changing the part.",
        ))
    } else if visible < 25 {
        Some((
            "small_projection",
            "Inspect a close-up. If this detail matters at thumbnail size, enlarge it or separate it from its neighbors.",
        ))
    } else if core == 0 {
        Some((
            "thin_projection",
            "Inspect in clay at full resolution. Consider widening the motif or increasing spacing while preserving the outer contour.",
        ))
    } else {
        None
    }
}

/// Separate measured technical concerns, camera-dependent observations and human judgments.
pub fn critique(doc: &Document) -> Result<Value> {
    let scene = doc.compile()?;
    let geometry = delivery::inspect(&scene);
    let cameras = cameras(&scene)?;
    let mut coverage_by_view = Vec::new();
    let mut colors = BTreeMap::new();
    for camera in &cameras {
        let frame = render::render(&scene, camera)?;
        if colors.is_empty() {
            for p in frame.report()["parts"].as_array().ok_or("missing parts")? {
                let rgb: Color =
                    serde_json::from_value(p["id_rgb"].clone()).map_err(|e| e.to_string())?;
                colors.insert(p["id"].as_str().ok_or("missing ID")?.to_owned(), rgb);
            }
        }
        coverage_by_view.push(coverage(&mask(&frame)));
    }
    let mut technical = Vec::new();
    let mut visual = Vec::new();
    for item in geometry["parts"]
        .as_array()
        .ok_or("missing geometry report")?
    {
        let id = item["id"].as_str().ok_or("missing ID")?;
        let topology = &item["topology"];
        if topology.is_null() {
            continue;
        } // organizational group
        if topology["winding_conflicts"] != 0 || topology["non_manifold_edges"] != 0 {
            technical.push(json!({"id":id,"kind":"edge_conflict","evidence":topology,
                "suggestion":"Inspect shared edge orientation and separate overlapping face fans."}));
        } else if topology["boundary_edges"] != 0 {
            technical.push(json!({"id":id,"kind":"open_surface","evidence":topology,
                "suggestion":"Verify whether an open boundary is intentional, especially on partially observed geometry."}));
        }
        let color = colors.get(id).ok_or("missing color for component")?;
        let counts: Vec<_> = coverage_by_view
            .iter()
            .map(|map| map.get(color).copied().unwrap_or_default())
            .collect();
        let best = (0..counts.len()).max_by_key(|&i| counts[i]).unwrap();
        if let Some((kind, suggestion)) = issue(counts[best].0, counts[best].1) {
            visual.push(json!({"id":id,"kind":kind,
                "visible_pixels":counts.iter().map(|v|v.0).collect::<Vec<_>>(),
                "best_camera":(counts[best].0>0).then_some(best),
                "best_view_interior_pixels":counts[best].1,"suggestion":suggestion}));
        }
    }
    Ok(json!({
        "asset":doc.id,"brief":doc.brief,"cameras":cameras,
        "technical":{"triangles":geometry["triangles"],"vertices":geometry["vertices"],
                      "findings":technical,"limitations":geometry["limitations"]},
        "visibility":{"findings":visual,"scope":"Opaque thumbnail projections from the listed cameras only."},
        "human_review":{
            "status":"pending",
            "checks":[
                {"role":"art_direction","question":"Does the silhouette express the brief and preserve the intended negative spaces?"},
                {"role":"construction","question":"Under neutral clay lighting, do joints, relief and part transitions read clearly?"},
                {"role":"materials","question":"Do materials separate focal shapes under different lights?"}
            ],
            "record":["part_id","camera_index","observation","protected_feature","edit","comparison","keep_or_undo"]
        }
    }))
}

/// Independent parameter overrides applied to a common baseline, in input order.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Search {
    /// 1..8 variants. Each sets 1..8 existing control names to finite values.
    pub variants: Vec<BTreeMap<String, f32>>,
}

struct Trial {
    changes: Vec<Change>,
    masks: Vec<Color>,
    triangles: usize,
    touches_border: bool,
}

fn sample(scene: &Scene, cameras: &[Camera], changes: Vec<Change>) -> Result<Trial> {
    let mut masks = Vec::new();
    let mut touches_border = false;
    for camera in cameras {
        let frame = mask(&render::render(scene, camera)?);
        touches_border |= frame.iter().enumerate().any(|(i, &pixel)| {
            pixel != EMPTY
                && (i < SIZE
                    || i + SIZE >= frame.len()
                    || i.is_multiple_of(SIZE)
                    || (i + 1).is_multiple_of(SIZE))
        });
        masks.extend(frame);
    }
    let triangles = scene
        .parts
        .iter()
        .filter_map(|p| p.mesh.as_ref())
        .map(|m| m.indices.len())
        .sum();
    Ok(Trial {
        changes,
        masks,
        triangles,
        touches_border,
    })
}

fn trial(doc: &Document, cameras: &[Camera], values: &BTreeMap<String, f32>) -> Result<Trial> {
    let mut branch = doc.clone();
    let mut changes = Vec::new();
    for (key, &value) in values {
        branch.set_value(key, value)?;
        changes.push(Change::Set {
            key: key.clone(),
            value,
        });
    }
    sample(&branch.compile()?, cameras, changes)
}

// A parameter-only branch preserves part IDs and ordering. The renderer's ID
// colors therefore encode the same components in all corresponding pixels.
fn distance(a: &Trial, b: &Trial) -> (usize, usize) {
    let (mut silhouette, mut components) = (0, 0);
    for (&x, &y) in a.masks.iter().zip(&b.masks) {
        if (x == EMPTY) != (y == EMPTY) {
            silhouette += 1
        } else if x != y {
            components += 1
        }
    }
    (silhouette, components)
}

/// Compile independent branches in pairs, preserving the original candidate order.
/// A rejected candidate remains visible alongside the other results.
pub fn explore(doc: &Document, search: &Search) -> Result<Value> {
    explore_with(doc, search, &vre_core::Control::new())
}

/// [`explore`], reporting each pair of variants to `control` and stopping
/// between them once it is cancelled.
pub fn explore_with(doc: &Document, search: &Search, control: &vre_core::Control) -> Result<Value> {
    if !(1..=8).contains(&search.variants.len())
        || search.variants.iter().any(|v| {
            !(1..=8).contains(&v.len()) || v.iter().any(|(k, x)| k.len() > 80 || !x.is_finite())
        })
    {
        return Err("expected 1..8 variants each setting 1..8 finite parameters".into());
    }
    let scene = doc.compile()?;
    let cameras = cameras(&scene)?;
    let baseline = sample(&scene, &cameras, vec![])?;
    let mut trials = Vec::new();
    let total = search.variants.len() as u64;
    for pair in search.variants.chunks(2) {
        control.step(
            format!("variants {} of {}", trials.len() + 1, total),
            trials.len() as u64,
            Some(total),
        )?;
        std::thread::scope(|scope| {
            let other = pair
                .get(1)
                .map(|values| scope.spawn(|| trial(doc, &cameras, values)));
            trials.push(trial(doc, &cameras, &pair[0]));
            if let Some(worker) = other {
                trials.push(
                    worker.join().unwrap_or_else(|_| {
                        Err(vre_core::Error::internal("variant worker failed"))
                    }),
                );
            }
        });
    }
    let mut variants = Vec::new();
    for (i, result) in trials.iter().enumerate() {
        let candidate = match result {
            Ok(t) => t,
            Err(error) => {
                variants.push(json!({"index":i,"error":error}));
                continue;
            }
        };
        let (silhouette, components) = distance(candidate, &baseline);
        let nearest = trials
            .iter()
            .enumerate()
            .filter(|(j, _)| i != *j)
            .filter_map(|(j, r)| {
                let (s, c) = distance(candidate, r.as_ref().ok()?);
                Some((s + c, j))
            })
            .min()
            .map(|(pixels, j)| json!({"index":j,"different_pixels":pixels}));
        variants.push(
            json!({"index":i,"changes":candidate.changes,"triangles":candidate.triangles,
            "touches_border":candidate.touches_border,
            "compared_to_base":{"silhouette_pixels":silhouette,"component_swap_pixels":components},
            "nearest_variant":nearest}),
        );
    }
    Ok(
        json!({"asset":doc.id,"cameras":cameras,"base_parameters":doc.parameters,
        "base_triangles":baseline.triangles,"valid_count":trials.iter().filter(|t|t.is_ok()).count(),
        "sampled_pixels_per_trial":baseline.masks.len(),"variants":variants}),
    )
}
