//! Compare registered reference pixels with current or proposed VRE geometry.
//! Measurements are camera dependent. The editable source and history stay intact.
use vre_core::Control;
use vre_core::{Change, Error, Project, Result, Scene};
mod contours;
mod image;
mod metrics;
mod registration;
pub(crate) use registration::landmark_camera;
pub use registration::{
    Alignment, Diagnostic, Landmark, LensTrial, Registration, Residual, SpanMeasurement, Tracking,
    diagnose, register,
};
mod spaces;
#[cfg(test)]
mod tests;

use crate::{
    Edit,
    render::{self, Camera, Mode},
};
use image::{Picture, Target};
use metrics::Metrics;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(hash, "{byte:02x}").expect("writing to a String");
    }
    hash
}

pub const MAX_PNG_BYTES: usize = 16 * 1024 * 1024;

/// Segmentation is an explicit authoring choice. VRE never guesses a cutout
/// from the corners of a photograph.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Mask {
    /// Foreground at or above the specified alpha, in 1..=255.
    Alpha { threshold: u8 },
    /// Exclude colors within this Euclidean distance of the sRGB key.
    Key { color: [u8; 3], tolerance: u16 },
    /// Even-odd fill of implicitly closed polygons in original PNG pixels.
    Contours {
        /// At least three points per loop, at most 1024 total.
        #[schemars(length(min = 1, max = 32))]
        contours: Vec<Vec<[f64; 2]>>,
    },
    /// Compare the entire frame, including its backdrop. No segmentation.
    Frame,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub name: String,
    /// Half-open pixel crop `[left, top, right, bottom)` from the upper left.
    pub bounds_px: [usize; 4],
    /// Relative to the full-frame weight of 1.
    pub weight: f64,
    /// Reject changes to any visible pixel in this crop, including lighting.
    #[serde(default)]
    pub protect: bool,
}

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Objective {
    /// Measure overlap only, ignoring color and internal shading.
    Silhouette,
    /// Combine foreground coverage, color and internal contrast.
    #[default]
    Balanced,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Review {
    /// Caller-provided source identity, retained in the report.
    pub reference_id: String,
    /// Expected SHA-256 of the original PNG bytes. Required for registration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Optional identity guard for replaying a registered comparison on later revisions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Pixel dimensions must match the PNG. The current framing is locked for trials.
    pub camera: Camera,
    pub mask: Mask,
    /// Re-evaluate the annotated features under this fixed camera on each edit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking: Option<Tracking>,
    #[serde(default)]
    pub objective: Objective,
    /// Up to eight named details with optional protection.
    #[serde(default)]
    #[schemars(length(max = 8))]
    pub regions: Vec<Region>,
    /// Each pair must be within tolerance and have no witnessed crossing.
    #[serde(default)]
    #[schemars(length(max = 4))]
    pub contacts: Vec<crate::clearance::Clearance>,
    /// Ignore smaller components in the opening report only.
    #[serde(default = "minimum")]
    pub min_area_px: usize,
    /// Optional maximum worsening in absolute width error on each sampled
    /// row of the largest expected opening. A missing match blocks the trial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 2048))]
    pub max_opening_error_increase_px: Option<u32>,
    /// Test a revision-bound edit against the current scene.
    #[serde(default)]
    pub preview: Option<Edit>,
    /// Alternative parameter sets, each from the current revision, in declared units.
    #[serde(default)]
    #[schemars(length(max = 8))]
    pub candidates: Vec<BTreeMap<String, f32>>,
}
fn minimum() -> usize {
    4
}

impl Review {
    fn verify(&self, project: &Project, png: &[u8]) -> Result<String> {
        self.validate()?;
        if self
            .asset
            .as_ref()
            .is_some_and(|id| id != &project.document().id)
        {
            return Err("reference asset does not match the project".into());
        }
        if png.len() > MAX_PNG_BYTES {
            return Err(Error::limit("reference PNG exceeds 16 MiB"));
        }
        let hash = sha256(png);
        if self
            .sha256
            .as_ref()
            .is_some_and(|expected| expected != &hash)
        {
            return Err(Error::integrity(
                "reference SHA-256 mismatch, check the original PNG",
            ));
        }
        Ok(hash)
    }

    fn validate(&self) -> Result<()> {
        let w = self.camera.width as usize;
        let h = self.camera.height as usize;
        if !(16..=2048).contains(&w) || !(16..=2048).contains(&h) || w * h > 2_097_152 {
            return Err(
                "comparison requires 16..=2048 pixels per axis and at most 2097152 pixels".into(),
            );
        }
        if self.reference_id.trim().is_empty() || self.reference_id.len() > 256 {
            return Err("reference_id must contain 1..=256 bytes of nonblank text".into());
        }
        if !matches!(self.camera.mode, Mode::Beauty | Mode::Shaded | Mode::Clay) {
            return Err("use a shaded, beauty or clay camera for comparison".into());
        }
        if let Some(tracking) = &self.tracking {
            if self.camera.target.is_none()
                || self.camera.span.is_none()
                || self.sha256.is_none()
                || self.asset.is_none()
            {
                return Err(
                    Error::invalid("tracking requires a fixed camera, asset and SHA-256")
                        .with_target("tracking"),
                );
            }
            tracking.validate()?;
        }
        if let Some(limit) = self.max_opening_error_increase_px
            && (matches!(self.mask, Mask::Frame) || limit > self.camera.width)
        {
            return Err(Error::invalid("opening guard requires segmentation and a tolerance no greater than the image width").with_target("max_opening_error_increase_px"));
        }
        match self.mask {
            Mask::Alpha { threshold: 0 } => return Err("alpha threshold must be positive".into()),
            Mask::Key {
                tolerance: 442.., ..
            } => return Err("key tolerance must be 0..=441".into()),
            Mask::Frame
                if self.camera.transparent || matches!(self.objective, Objective::Silhouette) =>
            {
                return Err(
                    "frame comparison requires an opaque camera and the balanced objective".into(),
                );
            }
            _ => (),
        }
        if self.contacts.len() > 4 {
            return Err(Error::limit(
                "at most four contact constraints per comparison",
            ));
        }
        if !(1..=w * h).contains(&self.min_area_px) || self.regions.len() > 8 {
            return Err(
                "expected at most eight regions and min_area_px from one to the image area".into(),
            );
        }
        let mut names = BTreeSet::new();
        let mut area = w * h;
        for region in &self.regions {
            let [l, t, r, b] = region.bounds_px;
            if l >= r
                || t >= b
                || r > w
                || b > h
                || region.name.trim().is_empty()
                || region.name.len() > 80
                || !names.insert(&region.name)
                || !(region.weight > 0. && region.weight <= 100.)
            {
                return Err("regions need unique nonblank names up to 80 bytes, in-frame half-open bounds and weight in (0,100]".into());
            }
            area += (r - l) * (b - t);
        }
        let trials = self.candidates.len() + usize::from(self.preview.is_some());
        if trials > 8
            || self.candidates.iter().any(|c| !(1..=8).contains(&c.len()))
            || area * (trials + 1) > 12_582_912
        {
            return Err(Error::limit(
                "limit comparison to 8 trials, 1..8 controls per candidate and 12,582,912 total pixels including crops",
            ));
        }
        Ok(())
    }

    fn loss(&self, m: &Metrics) -> f64 {
        // With no shared pixels, a zero color difference is not a match.
        // Overlap gates the appearance terms and prevents a disappearing
        // object from winning by avoiding the hard areas of a reference.
        match self.objective {
            Objective::Silhouette => 1. - m.iou,
            Objective::Balanced => 1. - m.iou * (1. - 0.45 * m.color_error - 0.25 * m.edge_error),
        }
    }

    fn evaluate(
        &self,
        target: &Target,
        picture: &Picture,
        baseline: &Picture,
        scene: &Scene,
    ) -> Result<Evaluation> {
        let width = self.camera.width as usize;
        let measure = |bounds| {
            metrics::measure(
                width,
                &target.rgb,
                &picture.rgb,
                &target.mask,
                &picture.mask,
                bounds,
            )
        };
        let full = measure([0, 0, width, self.camera.height as usize]);
        let mut total = self.loss(&full);
        let mut priority = (
            total,
            "whole",
            [0, 0, width, self.camera.height as usize],
            full.clone(),
        );
        let mut weight = 1.;
        let mut blocked = Vec::new();
        let mut regions = Vec::new();
        for region in &self.regions {
            let m = measure(region.bounds_px);
            let loss = self.loss(&m);
            total += region.weight * loss;
            if region.weight * loss > priority.0 {
                priority = (
                    region.weight * loss,
                    &region.name,
                    region.bounds_px,
                    m.clone(),
                );
            }
            weight += region.weight;
            let [l, t, r, b] = region.bounds_px;
            let mut changed = 0;
            let mut owners = BTreeMap::<usize, usize>::new();
            for y in t..b {
                for x in l..r {
                    let i = y * width + x;
                    if baseline.mask[i] != picture.mask[i]
                        || baseline.alpha[i] != picture.alpha[i]
                        || picture.rgb[i] != baseline.rgb[i]
                    {
                        changed += 1;
                    }
                    if let Some(owner) = picture.owner[i] {
                        *owners.entry(owner).or_default() += 1;
                    }
                }
            }
            if region.protect && changed > 0 {
                blocked.push(region.name.clone());
            }
            let mut parts: Vec<_> = owners.into_iter().collect();
            parts.sort_unstable_by_key(|&(i, n)| (std::cmp::Reverse(n), i));
            let parts: Vec<_> = parts
                .iter()
                .take(6)
                .map(|(i, n)| json!({"id":picture.ids[*i],"pixels":n}))
                .collect();
            regions.push(json!({"name":region.name,"bounds_px":region.bounds_px,"weight":region.weight,
                "protected":region.protect,"changed_pixels":changed,"loss":loss,"metrics":m,"visible_parts":parts}));
        }
        let mut contacts = Vec::new();
        for pair in &self.contacts {
            let result = crate::clearance::measure(scene, pair)?;
            if result["relation"] != "near" || !result["crossing"].is_null() {
                blocked.push(format!("contact({},{})", pair.a, pair.b));
            }
            contacts.push(result);
        }
        let first_check = if let Some(contact) = contacts
            .iter()
            .find(|c| c["relation"] != "near" || !c["crossing"].is_null())
        {
            json!({"kind":"contact","a":contact["a"],"b":contact["b"],
                "action":"Inspect the two witness points in profile. Check seating and clearance before adjusting the finish."})
        } else if priority.0 > 0. {
            attention(
                priority.1,
                priority.2,
                &priority.3,
                width,
                target,
                picture,
                self.objective,
            )
        } else {
            Value::Null
        };
        let tracking = self
            .tracking
            .as_ref()
            .map(|t| t.measure(scene, &self.camera, &picture.owner))
            .transpose()?;
        Ok(Evaluation {
            opening_sections: Vec::new(),
            tracking,
            first_check,
            loss: total / weight,
            full,
            regions,
            blocked,
            contacts,
        })
    }
}

#[derive(Serialize)]
struct Evaluation {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    opening_sections: Vec<spaces::Section>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tracking: Option<registration::Tracked>,
    first_check: Value,
    loss: f64,
    full: Metrics,
    regions: Vec<Value>,
    blocked: Vec<String>,
    contacts: Vec<Value>,
}

// Localization is evidence for the next inspection, not a causal diagnosis.
// An occluding part can own the discrepant pixels of a missing neighbor.
fn attention(
    name: &str,
    bounds: [usize; 4],
    m: &Metrics,
    width: usize,
    target: &Target,
    picture: &Picture,
    objective: Objective,
) -> Value {
    let contour = 1. - m.iou;
    let color = m.iou * 0.45 * m.color_error;
    let edges = m.iou * 0.25 * m.edge_error;
    let silhouette = matches!(objective, Objective::Silhouette) || contour >= color.max(edges);
    let (kind, action) = if silhouette {
        (
            "outline",
            "Compare the silhouette and openings in a locked view. Recheck proportions before adding detail.",
        )
    } else if color >= edges {
        (
            "color",
            "Compare the palette at the same light angle, then rotate the key to isolate the material response.",
        )
    } else {
        (
            "internal_edges",
            "Inspect joins, highlights and relief in a clay close-up before changing texture.",
        )
    };
    let [l, t, r, b] = bounds;
    let mut peaks = vec![(0u64, 0u8, 0usize); picture.ids.len() + 1];
    let mut sum = 0;
    for y in t..b {
        for x in l..r {
            let i = y * width + x;
            let delta = if silhouette {
                u8::from(target.mask[i] != picture.mask[i]) * 255
            } else if target.mask[i] && picture.mask[i] {
                target.rgb[i]
                    .into_iter()
                    .zip(picture.rgb[i])
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap_or(0)
            } else {
                0
            };
            let index = picture.owner[i].unwrap_or(picture.ids.len());
            let (total, maximum, pixel) = &mut peaks[index];
            *total += u64::from(delta);
            sum += u64::from(delta);
            if delta > *maximum {
                *maximum = delta;
                *pixel = i
            }
        }
    }
    let mut ranked: Vec<_> = peaks
        .into_iter()
        .enumerate()
        .filter(|(_, p)| p.0 > 0)
        .collect();
    ranked.sort_by_key(|(_, p)| std::cmp::Reverse(p.0));
    let witnesses:Vec<_>=ranked.iter().take(4).map(|(j,(v,_,i))|json!({
        "part_id":picture.ids.get(*j),"pixel":[i%width,i/width],"residual_share":*v as f64/sum as f64
    })).collect();
    json!({"region":name,"bounds_px":bounds,"kind":kind,"action":action,"witnesses":witnesses})
}

/// The report carries a proposed edit only when it improves the measured
/// objective and leaves all protected regions intact.
pub struct Comparison {
    pub report: Value,
    pub sheet_png: Option<Vec<u8>>,
}

/// Render from one registered camera, compare against PNG bytes supplied by
/// the caller, and optionally return a visual diagnostic. Never writes files.
pub fn compare(project: &Project, png: &[u8], spec: &Review, sheet: bool) -> Result<Comparison> {
    compare_with(project, png, spec, sheet, &Control::new())
}

/// [`compare`], reporting the baseline and each trial to `control` and
/// stopping between renders once it is cancelled.
pub fn compare_with(
    project: &Project,
    png: &[u8],
    spec: &Review,
    sheet: bool,
    control: &Control,
) -> Result<Comparison> {
    let renders = 1 + spec.candidates.len() as u64 + u64::from(spec.preview.is_some());
    control.step("baseline render", 0, Some(renders))?;
    let hash = spec.verify(project, png)?;
    let target = Target::read(png, spec)?;
    let scene = project.scene()?;
    let mut camera = spec.camera.clone();
    // Fit on the current document once. Float re-rounding must be identical
    // for the original scene and a geometrically identical candidate.
    if camera.target.is_none() || camera.span.is_none() {
        let fast = Camera {
            mode: Mode::Ids,
            ..camera.clone()
        };
        let fixed = render::render(&scene, &fast)?.fixed_camera();
        camera.target = fixed.target;
        camera.span = fixed.span;
    }
    let capture = |scene: &Scene| Picture::capture(scene, &camera, &spec.mask);
    let baseline = capture(&scene)?;
    let initial = spec.evaluate(&target, &baseline, &baseline, &scene)?;
    let spaces = |p: &Picture| {
        if matches!(spec.mask, Mask::Frame) {
            return (Value::Null, Vec::new());
        }
        let ids = p.ids.iter().map(String::as_str).collect::<Vec<_>>();
        spaces::analyze(
            camera.width as usize,
            &target.mask,
            &p.mask,
            &p.owner,
            &ids,
            spec.min_area_px,
        )
    };
    let (baseline_spaces, probes) = spaces(&baseline);
    if spec.max_opening_error_increase_px.is_some() && probes.is_empty() {
        return Err(Error::invalid("no reference opening meets min_area_px")
            .with_target("max_opening_error_increase_px"));
    }
    let mut best_loss = initial.loss;
    let mut best = None;
    let mut trials = Vec::new();
    let mut edits = Vec::new();
    if let Some(edit) = &spec.preview {
        // Reject stale previews before ranking. Invalid parameter trials
        // below are independent and are instead reported individually.
        if edit.revision != project.revision() {
            return Err(vre_core::Error::stale(edit.revision, project.revision()));
        }
        edits.push(edit.clone());
    }
    for (i, candidate) in spec.candidates.iter().enumerate() {
        edits.push(Edit {
            revision: project.revision(),
            label: format!("Reference trial {}", i + 1),
            changes: candidate
                .iter()
                .map(|(key, &value)| Change::Set {
                    key: key.clone(),
                    value,
                })
                .collect(),
        });
    }
    for (index, edit) in edits.iter().enumerate() {
        control.step(
            format!("trial {} of {}", index + 1, edits.len()),
            index as u64 + 1,
            Some(renders),
        )?;
        let trial = edit.preview(project).and_then(|next| {
            let p = capture(&next)?;
            let mut eval = spec.evaluate(&target, &p, &baseline, &next)?;
            if let (Some(limit), Some(before), Some(after)) = (
                spec.tracking.as_ref().and_then(|t| t.max_span_increase_px),
                &initial.tracking,
                &eval.tracking,
            ) {
                for (a, b) in before.spans.iter().zip(&after.spans) {
                    if b.delta_px.abs() > a.delta_px.abs() + limit {
                        eval.blocked
                            .push(format!("span({},{})", a.landmarks[0], a.landmarks[1]));
                    }
                }
            }
            if let Some(limit) = spec.max_opening_error_increase_px {
                eval.opening_sections = spaces::remeasure(camera.width as usize, &p, &probes);
                for (before, after) in probes.iter().zip(&eval.opening_sections) {
                    if after.regressed(before, limit) {
                        eval.blocked.push(format!("opening(y={})", before.y_px));
                    }
                }
            }
            Ok((p, crate::diff(&scene, &next), eval))
        });
        let (p, diff, eval) = match trial {
            Ok(valid) => valid,
            Err(error) if index == 0 && spec.preview.is_some() => return Err(error),
            Err(error) => {
                trials.push(json!({"index":index,"error":error}));
                continue;
            }
        };

        trials.push(json!({"index":index,"evaluation":eval,"diff":diff}));
        if eval.blocked.is_empty() && eval.loss < best_loss {
            best_loss = eval.loss;
            best = Some((index, p));
        }
    }
    let chosen = best.as_ref().map(|item| item.0);
    let selected = best.as_ref().map_or(&baseline, |(_, p)| p);
    let mask = match &spec.mask {
        Mask::Contours { contours } => {
            json!({"kind":"contours","loops":contours.len(),"points":contours.iter().map(Vec::len).sum::<usize>()})
        }
        other => json!(other),
    };
    let report = json!({
        "reference_id":spec.reference_id,"sha256":hash,"asset":scene.id,"revision":project.revision(),
        "camera":camera,"mask":mask,"objective":spec.objective,
        "baseline":initial,"baseline_spaces":baseline_spaces,"trials":trials,
        "selected_trial":chosen,"selected_loss":best_loss,
        "selected_spaces":chosen.map(|_| spaces(selected).0),
        "proposed_edit":chosen.map(|i| &edits[i]),
        "limitations":"Registered image evidence only. Inspect depth, materials, contacts and hidden surfaces from other angles before applying."
    });
    let sheet_png = sheet
        .then(|| image::sheet(&target, &baseline, selected, &camera))
        .transpose()?;
    Ok(Comparison { report, sheet_png })
}
