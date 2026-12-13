//! Reviews recorded with a project: located critiques graded against a
//! standard, the baseline of the last accepted review, and the repair passes
//! that answer a review.
//!
//! Grades are judgments supplied by an agent or an artist. The project
//! stores them, compares them with the baseline and bounds the passes that
//! follow; it never computes a grade.
use crate::{Camera, Document, Error, Operation, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Features per review, the first covering the whole object.
pub const MAX_FEATURES: usize = 16;
/// Mesh parts named by one feature.
pub const MAX_FEATURE_PARTS: usize = 32;
/// Repair passes a review may allow before the next review.
pub const MAX_PASSES_PER_REVIEW: u8 = 8;
const MAX_NAME: usize = 80;
const MAX_OBSERVATION: usize = 1024;
const MAX_NOTE: usize = 512;
const MAX_REFERENCE_ID: usize = 256;

/// One of the five review criteria.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Criterion {
    /// Silhouette, proportions, pose and openings at delivery size.
    Composition,
    /// Defining shapes, anatomy, landmarks and visible joints.
    Identity,
    /// Distribution of hues and contrast at the focal feature.
    Color,
    /// Thickness, overlap and form from the alternate camera.
    Volume,
    /// Rhythm, purposeful variation and the motif that carries the design.
    Detail,
}

impl Criterion {
    pub const ALL: [Criterion; 5] = [
        Criterion::Composition,
        Criterion::Identity,
        Criterion::Color,
        Criterion::Volume,
        Criterion::Detail,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Criterion::Composition => "composition",
            Criterion::Identity => "identity",
            Criterion::Color => "color",
            Criterion::Volume => "volume",
            Criterion::Detail => "detail",
        }
    }
}

/// The threshold a review is checked against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Standard {
    /// At least 2 in every cell.
    Delivery,
    /// 3 in composition, identity, color and volume; at least 2 in detail,
    /// or 3 for a feature whose detail defines it.
    Benchmark,
}

impl Standard {
    /// The lowest passing grade of a criterion.
    pub fn required(self, criterion: Criterion, defining_detail: bool) -> u8 {
        match self {
            Standard::Delivery => 2,
            Standard::Benchmark if criterion == Criterion::Detail && !defining_detail => 2,
            Standard::Benchmark => 3,
        }
    }
}

/// A rectangle in one of a review's two views where a critique applies.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Region {
    /// 0 for the primary view, 1 for the second view.
    #[schemars(range(min = 0, max = 1))]
    pub view: u8,
    /// `[left, top, right, bottom]` in pixels from the upper left. Right and
    /// bottom are exclusive.
    pub bounds_px: [u32; 4],
}

/// A grade with its evidence. A grade below the standard is a located
/// critique: it names a region, the reference fact, the visible difference
/// (the observation) and the next edit.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Judgment {
    #[schemars(range(min = 0, max = 3))]
    pub grade: u8,
    /// Visible evidence in the nominated views, or the visible difference
    /// from the reference.
    pub observation: String,
    /// Grade of the same feature and criterion in the last accepted review.
    /// Filled from the project's accepted review when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<u8>,
    /// Where the observation applies. A stored review needs it for every
    /// grade below the standard or below the previous grade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
    /// What the reference or brief shows there, 1..=512 bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The next edit the reviewer proposes, 1..=512 bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<String>,
}

impl Judgment {
    /// Whether the critique cites a region, a reference fact and a next edit.
    pub fn located(&self) -> bool {
        self.region.is_some() && self.reference.is_some() && self.edit.is_some()
    }
}

#[derive(Clone, Default, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Ratings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub composition: Option<Judgment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<Judgment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Judgment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<Judgment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Judgment>,
}

impl Ratings {
    pub fn get(&self, criterion: Criterion) -> Option<&Judgment> {
        match criterion {
            Criterion::Composition => self.composition.as_ref(),
            Criterion::Identity => self.identity.as_ref(),
            Criterion::Color => self.color.as_ref(),
            Criterion::Volume => self.volume.as_ref(),
            Criterion::Detail => self.detail.as_ref(),
        }
    }
    pub fn get_mut(&mut self, criterion: Criterion) -> Option<&mut Judgment> {
        match criterion {
            Criterion::Composition => self.composition.as_mut(),
            Criterion::Identity => self.identity.as_mut(),
            Criterion::Color => self.color.as_mut(),
            Criterion::Volume => self.volume.as_mut(),
            Criterion::Detail => self.detail.as_mut(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    /// Unique within the review, 1..=80 bytes. Later reviews match features by name.
    pub name: String,
    /// Empty only for the first, whole-object feature. Otherwise 1..=32 mesh IDs.
    pub parts: Vec<String>,
    /// A defining motif is as important as the silhouette in benchmark mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub defining_detail: bool,
    #[serde(default)]
    pub ratings: Ratings,
}

impl Feature {
    /// How far a graded cell is below the standard or below its previous
    /// grade. `None` for an unreviewed cell.
    pub fn shortfall(&self, standard: Standard, criterion: Criterion) -> Option<u8> {
        let judgment = self.ratings.get(criterion)?;
        let required = standard.required(criterion, self.defining_detail);
        Some(
            required
                .max(judgment.previous.unwrap_or(0))
                .saturating_sub(judgment.grade),
        )
    }
}

/// The outcome of a review against its standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A grade is below the standard or its previous grade, or a feature is not visible.
    NeedsWork,
    /// Nothing failed, but some cells are unreviewed.
    Incomplete,
    /// Every cell meets the standard. This reflects the submitted critique only.
    MeetsRubric,
}

/// How a review's grades compare with the baseline review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// No accepted review to compare with.
    First,
    /// The document is the baseline's own: the grades revise the baseline's
    /// judgment and nothing counts as a regression.
    Revised,
    /// At least one grade fell below the baseline.
    Regressed,
    /// At least one grade rose and none fell.
    Improved,
    /// No compared grade changed.
    Unchanged,
}

/// One grade that differs from the baseline.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shift {
    pub feature: String,
    pub criterion: Criterion,
    pub from: u8,
    pub to: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    /// Number of the accepted review compared with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<u64>,
    pub verdict: Verdict,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regressions: Vec<Shift>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub improvements: Vec<Shift>,
}

/// What a reviewer submits for the current revision. The project numbers
/// it, fills previous grades from the baseline and derives its status.
#[derive(Clone, Debug)]
pub struct Submission {
    pub revision: u64,
    pub reference_id: String,
    pub standard: Standard,
    /// Primary view and a second view at least 15 degrees away, with framing fixed.
    pub cameras: [Camera; 2],
    pub features: Vec<Feature>,
    /// Features the two views do not show well enough to judge.
    pub unseen: Vec<String>,
    /// Make the review the baseline. Refused when it regresses.
    pub accept: bool,
    /// Repair passes allowed before the next review, 1..=8.
    pub passes: u8,
}

/// A review stored with the project.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Review {
    /// 1, 2, 3… in recording order. Never reused.
    pub number: u64,
    /// Project revision reviewed.
    pub revision: u64,
    pub reference_id: String,
    pub standard: Standard,
    /// The two views the grades and regions refer to, with framing fixed.
    pub cameras: [Camera; 2],
    pub features: Vec<Feature>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unseen: Vec<String>,
    pub status: Status,
    pub comparison: Comparison,
    /// Whether this review became the baseline.
    pub accepted: bool,
    /// Repair passes allowed before the next review.
    pub passes: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    /// Seconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<u64>,
}

/// The last accepted review's state: what repair passes are measured
/// against and what `revert` restores.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Baseline {
    pub review: u64,
    pub revision: u64,
    pub document: Document,
}

/// A repair pass: a hypothesis and one or two changes addressing one blocked
/// cell of a review, with the checks that failed if it was not applied.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pass {
    pub number: u64,
    /// The review whose critique the pass addresses.
    pub review: u64,
    pub feature: String,
    pub criterion: Criterion,
    pub hypothesis: String,
    pub operations: Vec<Operation>,
    /// Revision the pass was measured against.
    pub base: u64,
    /// Revision the pass created. Absent when a check failed and nothing changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    /// Names of the checks that failed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<u64>,
}

/// A repair pass to record. Checks are measured by the caller; with none
/// failed the project commits the changes.
#[derive(Clone, Debug)]
pub struct Attempt {
    pub expected: u64,
    pub label: String,
    pub feature: String,
    pub criterion: Criterion,
    pub hypothesis: String,
    pub changes: Vec<crate::Change>,
    pub failed: Vec<String>,
}

pub(crate) fn text_ok(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max
}

fn cell(feature: &str, criterion: Criterion) -> String {
    format!("{feature}/{}", criterion.name())
}

/// Check names, parts, grades and texts. Pixel regions must lie inside
/// their camera; whether they show the feature is checked by the renderer.
pub fn validate_features(features: &[Feature], cameras: &[Camera; 2]) -> Result<()> {
    if !(1..=MAX_FEATURES).contains(&features.len()) {
        return Err(Error::range("a review needs 1..=16 features"));
    }
    let mut names = BTreeSet::new();
    for (i, f) in features.iter().enumerate() {
        if !text_ok(&f.name, MAX_NAME) || !names.insert(f.name.as_str()) {
            return Err(
                Error::invalid("feature names must be unique and 1..=80 bytes")
                    .with_target(&f.name),
            );
        }
        if f.parts.is_empty() != (i == 0) || f.parts.len() > MAX_FEATURE_PARTS {
            return Err(Error::invalid(
                "the first feature covers the whole object with no parts; later features name 1..=32 mesh IDs",
            )
            .with_target(&f.name));
        }
        let mut ids = BTreeSet::new();
        if let Some(id) = f.parts.iter().find(|id| !ids.insert(id.as_str())) {
            return Err(
                Error::invalid(format!("duplicate feature target {id}")).with_target(&f.name)
            );
        }
        for criterion in Criterion::ALL {
            let Some(j) = f.ratings.get(criterion) else {
                continue;
            };
            let at = cell(&f.name, criterion);
            if j.grade > 3 || j.previous.is_some_and(|g| g > 3) {
                return Err(Error::range("grades must be 0..=3").with_target(at));
            }
            if !text_ok(&j.observation, MAX_OBSERVATION) {
                return Err(
                    Error::invalid("each grade needs an observation of 1..=1024 bytes")
                        .with_target(at),
                );
            }
            if [&j.reference, &j.edit]
                .into_iter()
                .flatten()
                .any(|t| !text_ok(t, MAX_NOTE))
            {
                return Err(
                    Error::invalid("reference and edit must be 1..=512 bytes").with_target(at)
                );
            }
            if let Some(Region {
                view,
                bounds_px: [left, top, right, bottom],
            }) = j.region
            {
                let camera = cameras.get(view as usize).ok_or_else(|| {
                    Error::range("region view must be 0 or 1").with_target(at.clone())
                })?;
                if left >= right || top >= bottom || right > camera.width || bottom > camera.height
                {
                    return Err(Error::range(format!(
                        "region bounds must be [left, top, right, bottom] inside the {}×{} view",
                        camera.width, camera.height
                    ))
                    .with_target(at));
                }
            }
        }
    }
    Ok(())
}

/// Fill omitted previous grades from the baseline and report grades that
/// moved. When `same_document` is true the baseline document is under
/// review again: grades are revised, not compared.
pub fn compare(
    baseline: Option<&Review>,
    same_document: bool,
    features: &mut [Feature],
) -> Result<Comparison> {
    let Some(base) = baseline else {
        return Ok(Comparison {
            baseline: None,
            verdict: Verdict::First,
            regressions: Vec::new(),
            improvements: Vec::new(),
        });
    };
    let mut regressions = Vec::new();
    let mut improvements = Vec::new();
    for feature in features.iter_mut() {
        let Some(old) = base.features.iter().find(|f| f.name == feature.name) else {
            continue;
        };
        for criterion in Criterion::ALL {
            let (Some(before), Some(now)) = (
                old.ratings.get(criterion),
                feature.ratings.get_mut(criterion),
            ) else {
                continue;
            };
            if same_document {
                continue;
            }
            match now.previous {
                Some(given) if given != before.grade => {
                    return Err(Error::invalid(format!(
                        "previous grade {given} differs from accepted review {}, which gave {}; omit previous",
                        base.number, before.grade
                    ))
                    .with_target(cell(&feature.name, criterion)));
                }
                _ => now.previous = Some(before.grade),
            }
            let shift = Shift {
                feature: feature.name.clone(),
                criterion,
                from: before.grade,
                to: now.grade,
            };
            if now.grade < before.grade {
                regressions.push(shift);
            } else if now.grade > before.grade {
                improvements.push(shift);
            }
        }
    }
    let verdict = if same_document {
        Verdict::Revised
    } else if !regressions.is_empty() {
        Verdict::Regressed
    } else if !improvements.is_empty() {
        Verdict::Improved
    } else {
        Verdict::Unchanged
    };
    Ok(Comparison {
        baseline: Some(base.number),
        verdict,
        regressions,
        improvements,
    })
}

/// Derive the outcome from the grades and the visibility check.
pub fn status(standard: Standard, features: &[Feature], unseen: &[String]) -> Status {
    let mut pending = false;
    for feature in features {
        for criterion in Criterion::ALL {
            match feature.shortfall(standard, criterion) {
                Some(0) => {}
                Some(_) => return Status::NeedsWork,
                None => pending = true,
            }
        }
    }
    if !unseen.is_empty() {
        Status::NeedsWork
    } else if pending {
        Status::Incomplete
    } else {
        Status::MeetsRubric
    }
}

impl Review {
    pub fn feature(&self, name: &str) -> Result<&Feature> {
        self.features
            .iter()
            .find(|f| f.name == name)
            .ok_or_else(|| Error::not_found("feature", name))
    }

    /// Blocked cells whose critique lacks a region, a reference fact or a next edit.
    pub fn unlocated(&self) -> Vec<String> {
        let mut missing = Vec::new();
        for feature in &self.features {
            for criterion in Criterion::ALL {
                if feature
                    .shortfall(self.standard, criterion)
                    .is_some_and(|gap| gap > 0)
                    && feature.ratings.get(criterion).is_some_and(|j| !j.located())
                {
                    missing.push(cell(&feature.name, criterion));
                }
            }
        }
        missing
    }

    pub(crate) fn validate(&self, revision: u64) -> Result<()> {
        if self.number == 0
            || self.revision > revision
            || !text_ok(&self.reference_id, MAX_REFERENCE_ID)
            || !(1..=MAX_PASSES_PER_REVIEW).contains(&self.passes)
            || self.unseen.len() > MAX_FEATURES
            || self.actor.as_ref().is_some_and(|a| a.len() > 128)
        {
            return Err(Error::document(format!("invalid review {}", self.number)));
        }
        for camera in &self.cameras {
            camera.validate()?;
        }
        validate_features(&self.features, &self.cameras)
    }
}

impl Submission {
    /// Check texts, grades, cameras and regions before anything is rendered.
    pub fn validate(&self) -> Result<()> {
        if !text_ok(&self.reference_id, MAX_REFERENCE_ID) {
            return Err(
                Error::invalid("reference_id must be 1..=256 bytes").with_target("reference_id")
            );
        }
        if !(1..=MAX_PASSES_PER_REVIEW).contains(&self.passes) {
            return Err(Error::range("passes must be 1..=8").with_target("passes"));
        }
        for camera in &self.cameras {
            camera.validate()?;
        }
        if !self.cameras[0].apart_from(&self.cameras[1], 15.) {
            return Err(
                Error::invalid("choose a second view at least 15 degrees from the first")
                    .with_target("cameras"),
            );
        }
        validate_features(&self.features, &self.cameras)?;
        if let Some(name) = self
            .unseen
            .iter()
            .find(|n| !self.features.iter().any(|f| &f.name == *n))
        {
            return Err(Error::not_found("feature", name));
        }
        Ok(())
    }
}

impl Pass {
    pub(crate) fn validate(&self, revision: u64) -> Result<()> {
        if self.number == 0
            || self.base > revision
            || self
                .revision
                .is_some_and(|r| r > revision || r <= self.base)
            || !text_ok(&self.feature, MAX_NAME)
            || !text_ok(&self.hypothesis, MAX_NOTE)
            || !(1..=2).contains(&self.operations.len())
            || self.failed.len() > 16
            || self.failed.iter().any(|f| !text_ok(f, MAX_NAME))
            || self.revision.is_some() != self.failed.is_empty()
            || self.actor.as_ref().is_some_and(|a| a.len() > 128)
        {
            return Err(Error::document(format!(
                "invalid repair pass {}",
                self.number
            )));
        }
        Ok(())
    }
}

impl Attempt {
    pub(crate) fn validate(&self) -> Result<()> {
        if !(1..=2).contains(&self.changes.len()) {
            return Err(Error::range("a repair pass holds one or two changes")
                .with_target("changes")
                .with_hint("split a larger correction into several passes, each reviewed"));
        }
        if !text_ok(&self.hypothesis, MAX_NOTE) {
            return Err(
                Error::invalid("hypothesis must be 1..=512 bytes").with_target("hypothesis")
            );
        }
        if self.failed.len() > 16 || self.failed.iter().any(|f| !text_ok(f, MAX_NAME)) {
            return Err(Error::invalid("at most 16 named failed checks"));
        }
        Ok(())
    }
}
