//! Single-control inverse design from an image-space silhouette.
use crate::render::{Camera, Frame, Mode, render};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vre_core::{Change, Document, Result, err};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    /// Existing document parameter to vary. Bounds use the control's own units
    /// and must lie inside its declared range.
    pub key: String,
    pub bounds: [f32; 2],
    /// Evaluate only this part. Omit to evaluate the full assembly.
    pub part: Option<String>,
    /// Normalized (x, y) image coordinates from top left. The loop closes automatically.
    pub outline: Vec<[f32; 2]>,
    /// Width and height must each be 16..=256. Framing freezes before the search.
    pub camera: Camera,
}

impl Goal {
    fn mask(&self) -> Result<Vec<bool>> {
        let Camera { width, height, .. } = self.camera;
        if !(16..=256).contains(&width) || !(16..=256).contains(&height) {
            return Err("fit camera must specify width and height in 16..=256".into());
        }
        let points = &self.outline;
        if !(3..=128).contains(&points.len())
            || points.iter().flatten().any(|v| !(0.0..=1.0).contains(v))
        {
            return Err("expected 3..=128 points in normalized [0,1] coordinates".into());
        }
        // Even-odd fill at the same pixel centers as the diagnostic renderer.
        let mut mask = Vec::with_capacity((width * height) as usize);
        for row in 0..height {
            let y = (row as f32 + 0.5) / height as f32;
            let mut crossings = Vec::new();
            for (&[x0, y0], &[x1, y1]) in points.iter().zip(points.iter().cycle().skip(1)) {
                if (y0 > y) != (y1 > y) {
                    crossings.push(x0 + (x1 - x0) * (y - y0) / (y1 - y0));
                }
            }
            for column in 0..width {
                let x = (column as f32 + 0.5) / width as f32;
                mask.push(crossings.iter().filter(|&&c| x < c).count() % 2 == 1);
            }
        }
        if !mask.contains(&true) {
            return Err("the outline covers no pixel centers".into());
        }
        Ok(mask)
    }

    fn frame(&self, doc: &Document, camera: &Camera) -> Result<Frame> {
        let mut scene = doc.compile()?;
        if let Some(id) = &self.part {
            scene.parts.retain(|p| p.id == *id && p.mesh.is_some());
            if scene.parts.is_empty() {
                return Err(err!("expected a part with geometry, found none for {id}"));
            }
        }
        render(&scene, camera)
    }
}

fn intersection_over_union(frame: &Frame, target: &[bool]) -> f64 {
    let (mut intersection, mut union) = (0, 0);
    for (hit, &inside) in frame.silhouette().zip(target) {
        intersection += u32::from(hit && inside);
        union += u32::from(hit || inside);
    }
    f64::from(intersection) / f64::from(union)
}

/// Propose a reversible operation. No mutations, file writes or model calls.
/// Coarse-to-fine sampling handles discontinuities and invalid candidate meshes.
pub fn solve(doc: &Document, goal: &Goal) -> Result<Value> {
    let initial = doc
        .parameters
        .get(&goal.key)
        .ok_or_else(|| vre_core::Error::not_found("parameter", &goal.key))?
        .value;
    let [low, high] = goal.bounds;
    if !(high - low).is_finite() || low >= high || !(low..=high).contains(&initial) {
        return Err("fit requires finite increasing bounds containing the starting value".into());
    }
    doc.check_value(&goal.key, low)?;
    doc.check_value(&goal.key, high)?;
    let mask = goal.mask()?;
    let mut camera = goal.camera.clone();
    camera.mode = Mode::Silhouette;
    let baseline = goal.frame(doc, &camera)?;
    camera = baseline.fixed_camera();
    let before = intersection_over_union(&baseline, &mask);

    let (mut best, mut score) = (initial, before);
    let mut candidate = doc.clone();
    let mut tried = vec![initial];
    let mut rejected = 0;
    let mut first_error = None;
    let (mut left, mut right) = (low, high);
    for _ in 0..3 {
        if score == 1.0 {
            break;
        }
        let step = (right - left) / 8.;
        for i in 0..=8 {
            let value = if i == 8 {
                right
            } else {
                left + step * i as f32
            };
            if tried.contains(&value) {
                continue;
            }
            tried.push(value);
            if let Some(parameter) = candidate.parameters.get_mut(&goal.key) {
                parameter.value = value;
            }
            match goal.frame(&candidate, &camera) {
                Ok(frame) => {
                    let iou = intersection_over_union(&frame, &mask);
                    if iou > score
                        || (iou == score && (value - initial).abs() < (best - initial).abs())
                    {
                        best = value;
                        score = iou;
                    }
                }
                Err(error) => {
                    rejected += 1;
                    first_error.get_or_insert(error);
                }
            }
        }
        left = low.max(best - step);
        right = high.min(best + step);
    }
    let mut changes = Vec::new();
    if score > before {
        changes.push(Change::Set {
            key: goal.key.clone(),
            value: best,
        });
    }
    Ok(json!({
        "key":goal.key, "from":initial, "to":best, "part":goal.part, "camera":camera,
        "iou_before":before, "iou_after":score, "evaluations": tried.len(),
        "rejected": rejected, "first_error":first_error, "changes":changes
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::Project;

    fn fixture() -> (Document, Goal) {
        let doc = serde_json::from_value(json!({
            "version":1,"id":"panel","name":"Panel","brief":"Square panel",
            "parameters":{"right":0.0},
            "parts":[{"id":"plate","name":"Plate",
                "shape":{"kind":"extrude","depth":0.1,
                    "profile":[[-0.5,-0.5],["$right",-0.5],["$right",0.5],[-0.5,0.5]]}}]
        }))
        .unwrap();
        let goal = serde_json::from_value(json!({
            "key":"right","bounds":[-1,1],
            "camera":{"width":128,"height":128,"span":2,"target":[0,0,0]},
            "outline":[[0.25,0.25],[0.75,0.25],[0.75,0.75],[0.25,0.75]]
        }))
        .unwrap();
        (doc, goal)
    }

    #[test]
    fn solves_a_control_skipping_degenerate_geometry_and_preserving_original() {
        let (doc, goal) = fixture();
        let result = solve(&doc, &goal).unwrap();
        assert_eq!(doc.parameters["right"].value, 0.);
        assert_eq!(result["iou_before"], 0.5);
        assert_eq!(result["iou_after"], 1.0);
        assert_eq!(result["rejected"], 1);
        let changes: Vec<Change> = serde_json::from_value(result["changes"].clone()).unwrap();
        let proposed = Project::new(doc).unwrap().preview(&changes).unwrap();
        assert_eq!(proposed.parameters["right"].value, 0.5);
        assert_eq!(solve(&proposed, &goal).unwrap()["changes"], json!([]));
    }

    #[test]
    fn rejects_expensive_invalid_and_ambiguous_goals() {
        let (doc, mut goal) = fixture();
        goal.part = Some("missing".into());
        assert!(solve(&doc, &goal).is_err());
        goal.part = None;
        goal.camera.width = u32::MAX;
        assert!(solve(&doc, &goal).is_err());
        goal.camera.width = 64;
        goal.outline.fill([0.0, 0.0]);
        assert!(solve(&doc, &goal).is_err());
    }
}
