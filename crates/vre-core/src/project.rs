use crate::review::{self, Attempt, Baseline, Criterion, Pass, Review, Submission, text_ok};
use crate::storage::{MAX_BYTES, read_bytes};
use crate::{Derived, Document, Error, Material, Node, Parameter, Recipe, Result, Scene, Unit};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::OnceLock;

/// Version written by this build. Older versions are migrated on load.
pub const FORMAT_VERSION: u32 = 3;
/// Undo window. Older states are dropped and counted in `dropped_states`.
const MAX_STATES: usize = 32;
/// Journal window. Older events are dropped and counted in `dropped_events`.
const MAX_EVENTS: usize = 256;
/// Stored reviews. The oldest ones are dropped, except the accepted baseline.
const MAX_REVIEWS: usize = 32;
/// Stored repair passes.
const MAX_PASSES: usize = 128;
const MAX_LABEL: usize = 256;
const MAX_ACTOR: usize = 128;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Adjust an existing VCL parameter, propagating to all dependent parts.
    /// The value must respect the parameter's declared range.
    Set {
        key: String,
        value: f32,
    },
    /// Declare a new numeric control for use by this edit or a subsequent one,
    /// optionally with its unit, inclusive range and purpose.
    Define {
        key: String,
        value: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<Unit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
    /// Replace the unit, range and purpose of an existing control, keeping its
    /// value, which must lie inside the new range. Omitted fields are cleared.
    Describe {
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<Unit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
    /// Insert or replace a named part or group. Children retain references by ID.
    Put {
        part: Box<Node>,
    },
    /// Remove one part. Reparent or remove its children in the same transaction.
    Remove {
        id: String,
    },
    Material {
        id: String,
        material: Material,
    },
    Recipe {
        id: String,
        recipe: Recipe,
    },
    /// Replace the VCL 5 delivery brief and all its checks.
    Requirements {
        requirements: crate::Requirements,
    },
    ClearRequirements {},
    Brief {
        text: String,
    },
    /// Insert or replace a derived quantity computed from controls and other
    /// derived quantities, such as `opening + 2 * pier`. Needs VCL version 2.
    Derive {
        key: String,
        derived: Derived,
    },
    /// Remove a control or derived quantity that nothing refers to.
    Undefine {
        key: String,
    },
    /// Raise the document to a newer VCL version, at most the newest this
    /// build reads. Version 2 adds expressions and derived quantities,
    /// version 3 repetition, mirroring and counted controls, version 4 joint intent, version 5 delivery checks.
    Upgrade {
        version: u32,
    },
}

impl Change {
    /// A compact description of this change for the journal, without
    /// bulky payloads such as geometry or materials.
    pub fn operation(&self) -> Operation {
        let (op, target, value) = match self {
            Change::Set { key, value } => ("set", Some(key.clone()), Some(*value)),
            Change::Define { key, value, .. } => ("define", Some(key.clone()), Some(*value)),
            Change::Describe { key, .. } => ("describe", Some(key.clone()), None),
            Change::Put { part } => ("put", Some(part.id.clone()), None),
            Change::Remove { id } => ("remove", Some(id.clone()), None),
            Change::Material { id, .. } => ("material", Some(id.clone()), None),
            Change::Recipe { id, .. } => ("recipe", Some(id.clone()), None),
            Change::Requirements { .. } => ("requirements", None, None),
            Change::ClearRequirements {} => ("clear_requirements", None, None),
            Change::Brief { .. } => ("brief", None, None),
            Change::Derive { key, .. } => ("derive", Some(key.clone()), None),
            Change::Undefine { key } => ("undefine", Some(key.clone()), None),
            Change::Upgrade { version } => ("upgrade", None, Some(*version as f32)),
        };
        Operation {
            op: op.into(),
            target,
            value,
        }
    }

    fn apply(&self, doc: &mut Document) -> Result<()> {
        match self {
            Change::Set { key, value } => doc.set_value(key, *value)?,
            Change::Define {
                key,
                value,
                unit,
                min,
                max,
                description,
            } => {
                if doc.parameters.contains_key(key) {
                    return Err(
                        Error::exists(format!("parameter {key} already exists")).with_target(key)
                    );
                }
                let parameter = Parameter {
                    value: *value,
                    unit: *unit,
                    min: *min,
                    max: *max,
                    description: description.clone(),
                };
                parameter.validate_declaration(key)?;
                parameter.check(key, *value)?;
                doc.parameters.insert(key.clone(), parameter);
            }
            Change::Describe {
                key,
                unit,
                min,
                max,
                description,
            } => {
                let current = doc
                    .parameters
                    .get(key)
                    .ok_or_else(|| Error::not_found("parameter", key))?;
                let parameter = Parameter {
                    value: current.value,
                    unit: *unit,
                    min: *min,
                    max: *max,
                    description: description.clone(),
                };
                parameter.validate_declaration(key)?;
                parameter.check(key, parameter.value)?;
                doc.parameters.insert(key.clone(), parameter);
            }
            Change::Put { part } => {
                if let Some(old) = doc.parts.iter_mut().find(|p| p.id == part.id) {
                    *old = (**part).clone()
                } else {
                    doc.parts.push((**part).clone())
                }
            }
            Change::Remove { id } => {
                let index = doc
                    .parts
                    .iter()
                    .position(|p| &p.id == id)
                    .ok_or_else(|| Error::not_found("part", id))?;
                doc.parts.remove(index);
            }
            Change::Material { id, material } => {
                doc.materials.insert(id.clone(), material.clone());
            }
            Change::Recipe { id, recipe } => {
                doc.recipes.insert(id.clone(), recipe.clone());
            }
            Change::Requirements { requirements } => doc.requirements = Some(requirements.clone()),
            Change::ClearRequirements {} => doc.requirements = None,
            Change::Brief { text } => doc.brief = text.clone(),
            Change::Derive { key, derived } => {
                if doc.parameters.contains_key(key) {
                    return Err(Error::exists(format!(
                        "{key} is a control; choose another name for the derived quantity"
                    ))
                    .with_target(key));
                }
                doc.derived.insert(key.clone(), derived.clone());
            }
            Change::Undefine { key } => {
                if !doc.parameters.contains_key(key) && !doc.derived.contains_key(key) {
                    return Err(Error::not_found("parameter", key));
                }
                let mut users: Vec<String> = doc
                    .references()
                    .into_iter()
                    .filter(|(_, keys)| keys.contains(key))
                    .map(|(id, _)| id)
                    .collect();
                users.extend(doc.derived_dependents(key).into_iter().filter(|d| {
                    // Only direct readers block removal; indirect ones read through them.
                    let mut names = std::collections::BTreeSet::new();
                    if let Ok(e) = crate::expr::Expr::parse(&doc.derived[d].expr) {
                        e.names(&mut names);
                    }
                    names.contains(key)
                }));
                if !users.is_empty() {
                    return Err(Error::precondition(format!(
                        "{key} is still used by {}",
                        users.join(", ")
                    ))
                    .with_target(key)
                    .with_details(serde_json::json!({"used_by": users})));
                }
                doc.parameters.remove(key);
                doc.derived.remove(key);
            }
            Change::Upgrade { version } => {
                if *version > crate::VCL_VERSION || doc.version > *version {
                    return Err(Error::unsupported(format!(
                        "cannot change VCL version {} to {version}; this build reads versions up to {}",
                        doc.version,
                        crate::VCL_VERSION
                    )));
                }
                doc.version = *version;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    number: u64,
    label: String,
    document: Document,
}

/// What a journal entry records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// An edit created a new state.
    Commit,
    /// The active state moved back one step.
    Undo,
    /// The active state moved forward one step.
    Redo,
    /// The stored format was upgraded.
    Migrate,
    /// A review was recorded. The document is unchanged.
    Review,
    /// A repair pass was applied as a new state, or recorded as rejected
    /// with the document unchanged.
    Repair,
    /// The accepted review's state was restored as a new state.
    Revert,
}

/// One change of a commit, as the journal records it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// The change's `op`: set, define, put, remove, material, recipe or brief.
    pub op: String,
    /// The parameter, part, material or recipe it addressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// The new value of a numeric control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f32>,
}

/// An entry of the append-only journal: what changed the project, who did
/// it and when. Snapshots support undo; the journal explains the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// Project revision after the event.
    pub revision: u64,
    /// Revision before the event. For a commit, the revision the edit was planned against.
    pub base: u64,
    pub kind: EventKind,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operations: Vec<Operation>,
    /// Who made the change, for example `cli`, `studio` or `mcp:CLIENT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    /// Seconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<u64>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A versioned linear history with a journal. A new edit after undo starts
/// from that revision and discards the redo branch. The revision counter
/// also advances on undo and redo for optimistic clients.
#[derive(Clone, Debug, Serialize)]
pub struct Project {
    format_version: u32,
    revision: u64,
    cursor: usize,
    states: Vec<State>,
    journal: Vec<Event>,
    #[serde(skip_serializing_if = "is_zero")]
    dropped_states: u64,
    #[serde(skip_serializing_if = "is_zero")]
    dropped_events: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reviews: Vec<Review>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    passes: Vec<Pass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    baseline: Option<Baseline>,
    #[serde(skip_serializing_if = "is_zero")]
    dropped_reviews: u64,
    #[serde(skip_serializing_if = "is_zero")]
    dropped_passes: u64,
    #[serde(skip)]
    actor: Option<String>,
    /// The compiled active state, filled when it is first built.
    #[serde(skip)]
    scene: OnceLock<Scene>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    format_version: u32,
    revision: u64,
    cursor: usize,
    states: Vec<State>,
    #[serde(default)]
    journal: Vec<Event>,
    #[serde(default)]
    dropped_states: u64,
    #[serde(default)]
    dropped_events: u64,
    #[serde(default)]
    reviews: Vec<Review>,
    #[serde(default)]
    passes: Vec<Pass>,
    #[serde(default)]
    baseline: Option<Baseline>,
    #[serde(default)]
    dropped_reviews: u64,
    #[serde(default)]
    dropped_passes: u64,
}

fn now() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

/// Upgrade a stored project one format version at a time. Each step is a
/// pure JSON transformation, tested against a fixture of the older format.
fn migrate(mut value: Value, mut version: u64) -> Result<Value> {
    while version < u64::from(FORMAT_VERSION) {
        value = match version {
            1 => from_format_1(value)?,
            2 => from_format_2(value)?,
            _ => {
                return Err(Error::internal(format!(
                    "no migration from format {version}"
                )));
            }
        };
        version += 1;
    }
    Ok(value)
}

/// Format 2 adds the journal and the counts of dropped states and events.
fn from_format_1(mut value: Value) -> Result<Value> {
    let object = value
        .as_object_mut()
        .ok_or_else(|| Error::document("expected a project object"))?;
    let revision = object
        .get("revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| Error::document("format 1 project without a revision"))?;
    object.insert("format_version".into(), json!(2));
    object.insert(
        "journal".into(),
        json!([{"revision":revision,"base":revision,"kind":"migrate",
            "label":"upgraded the project format from 1 to 2"}]),
    );
    Ok(value)
}

/// Format 3 adds stored reviews, repair passes and the accepted baseline,
/// all empty after migration, and three journal event kinds.
fn from_format_2(mut value: Value) -> Result<Value> {
    let object = value
        .as_object_mut()
        .ok_or_else(|| Error::document("expected a project object"))?;
    let revision = object
        .get("revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| Error::document("format 2 project without a revision"))?;
    object.insert("format_version".into(), json!(3));
    let mut dropped = object
        .get("dropped_events")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let journal = object
        .entry("journal")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| Error::document("format 2 journal must be a list"))?;
    journal.push(json!({"revision":revision,"base":revision,"kind":"migrate",
        "label":"upgraded the project format from 2 to 3"}));
    if journal.len() > MAX_EVENTS {
        let excess = journal.len() - MAX_EVENTS;
        journal.drain(..excess);
        dropped += excess as u64;
    }
    if dropped > 0 {
        object.insert("dropped_events".into(), json!(dropped));
    }
    Ok(value)
}

impl Project {
    pub fn new(document: Document) -> Result<Self> {
        let scene = OnceLock::from(document.compile()?);
        Ok(Self {
            format_version: FORMAT_VERSION,
            revision: 0,
            cursor: 0,
            states: vec![State {
                number: 0,
                label: "initial".into(),
                document,
            }],
            journal: Vec::new(),
            dropped_states: 0,
            dropped_events: 0,
            reviews: Vec::new(),
            passes: Vec::new(),
            baseline: None,
            dropped_reviews: 0,
            dropped_passes: 0,
            actor: None,
            scene,
        })
    }

    /// Attribute subsequent journal entries, for example to `cli`, `studio`
    /// or `mcp:CLIENT`. Control characters are removed and the name is
    /// limited to 128 bytes. The actor itself is not saved with the project.
    pub fn set_actor(&mut self, actor: &str) {
        let mut name: String = actor.chars().filter(|c| !c.is_control()).collect();
        while name.len() > MAX_ACTOR {
            name.pop();
        }
        self.actor = (!name.trim().is_empty()).then_some(name);
    }

    pub fn document(&self) -> &Document {
        &self.states[self.cursor].document
    }
    /// The compiled active state. Compiled once per state and then cloned.
    pub fn scene(&self) -> Result<Scene> {
        if let Some(scene) = self.scene.get() {
            return Ok(scene.clone());
        }
        let scene = self.document().compile()?;
        Ok(self.scene.get_or_init(|| scene).clone())
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }
    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.states.len()
    }
    /// Retained states as `(number, label, active)`, oldest first.
    pub fn history(&self) -> impl Iterator<Item = (u64, &str, bool)> {
        self.states
            .iter()
            .enumerate()
            .map(|(i, s)| (s.number, s.label.as_str(), i == self.cursor))
    }
    /// Journal entries, oldest first.
    pub fn journal(&self) -> &[Event] {
        &self.journal
    }
    /// States removed from the undo window since the project was created.
    pub fn dropped_states(&self) -> u64 {
        self.dropped_states
    }
    /// Journal entries removed from the journal window.
    pub fn dropped_events(&self) -> u64 {
        self.dropped_events
    }
    /// Journal entries ever recorded, including dropped ones. Every change
    /// to the project, with or without a new revision, adds one.
    pub fn event_count(&self) -> u64 {
        self.journal.len() as u64 + self.dropped_events
    }
    /// Stored reviews, oldest first.
    pub fn reviews(&self) -> &[Review] {
        &self.reviews
    }
    /// Stored repair passes, oldest first.
    pub fn passes(&self) -> &[Pass] {
        &self.passes
    }
    /// The last accepted review's state.
    pub fn baseline(&self) -> Option<&Baseline> {
        self.baseline.as_ref()
    }
    /// The last accepted review, which later reviews are compared with.
    pub fn baseline_review(&self) -> Option<&Review> {
        let number = self.baseline.as_ref()?.review;
        self.reviews.iter().find(|r| r.number == number)
    }
    /// Reviews removed from the review window.
    pub fn dropped_reviews(&self) -> u64 {
        self.dropped_reviews
    }
    /// Repair passes removed from the pass window.
    pub fn dropped_passes(&self) -> u64 {
        self.dropped_passes
    }
    /// Passes recorded since the latest review, and the number it allowed.
    pub fn pass_budget(&self) -> Option<(usize, u8)> {
        let latest = self.reviews.last()?;
        let used = self
            .passes
            .iter()
            .filter(|p| p.review == latest.number)
            .count();
        Some((used, latest.passes))
    }

    /// Number a review, fill previous grades from the baseline and derive
    /// its status, without recording anything. `document` is the state under
    /// review: the active one or a preview of an edit.
    pub fn evaluate_review(&self, submission: &Submission, document: &Document) -> Result<Review> {
        submission.validate()?;
        let mut features = submission.features.clone();
        let same = self
            .baseline
            .as_ref()
            .is_some_and(|b| b.document == *document);
        let comparison = review::compare(self.baseline_review(), same, &mut features)?;
        let status = review::status(submission.standard, &features, &submission.unseen);
        Ok(Review {
            number: self
                .reviews
                .last()
                .map_or(self.dropped_reviews, |r| r.number)
                + 1,
            revision: submission.revision,
            reference_id: submission.reference_id.clone(),
            standard: submission.standard,
            cameras: submission.cameras.clone(),
            features,
            unseen: submission.unseen.clone(),
            status,
            comparison,
            accepted: false,
            passes: submission.passes,
            actor: self.actor.clone(),
            time: None,
        })
    }

    /// Store a review of the active revision. Every cell below the standard
    /// or its previous grade must be a located critique. Acceptance makes the
    /// review the baseline; it is refused when a grade regressed.
    pub fn record_review(&mut self, submission: Submission) -> Result<&Review> {
        if submission.revision != self.revision {
            return Err(Error::stale(submission.revision, self.revision));
        }
        let mut review = self.evaluate_review(&submission, self.document())?;
        let missing = review.unlocated();
        if let Some(first) = missing.first() {
            return Err(Error::invalid(
                "each grade below the standard or its previous grade needs a region, a reference fact and a next edit",
            )
            .with_target(first)
            .with_details(json!({"unlocated": missing}))
            .with_hint("add region {view, bounds_px}, reference and edit to these judgments"));
        }
        if submission.accept && !review.comparison.regressions.is_empty() {
            return Err(Error::precondition(format!(
                "the review regresses against accepted review {} and cannot replace it",
                review.comparison.baseline.unwrap_or_default()
            ))
            .with_details(json!({"regressions": review.comparison.regressions}))
            .with_hint("revert to the accepted state, or record the review without accept"));
        }
        review.accepted = submission.accept;
        review.time = now();
        let number = review.number;
        let label = format!(
            "review {number}: {}{}",
            serde_json::to_value(review.status)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            if review.accepted { ", accepted" } else { "" }
        );
        if review.accepted {
            self.baseline = Some(Baseline {
                review: number,
                revision: self.revision,
                document: self.document().clone(),
            });
        }
        self.reviews.push(review);
        while self.reviews.len() > MAX_REVIEWS {
            let keep = self.baseline.as_ref().map(|b| b.review);
            let index = self
                .reviews
                .iter()
                .position(|r| Some(r.number) != keep)
                .unwrap_or(0);
            self.reviews.remove(index);
            self.dropped_reviews += 1;
        }
        self.record(EventKind::Review, self.revision, label, Vec::new());
        Ok(self.reviews.last().expect("a review was just recorded"))
    }

    /// The latest review, when a repair pass on one of its blocked cells may
    /// run at `expected` now: its pass budget has room and the cell is graded
    /// below the standard or its previous grade.
    pub fn check_pass(
        &self,
        expected: u64,
        feature: &str,
        criterion: Criterion,
    ) -> Result<&Review> {
        if expected != self.revision {
            return Err(Error::stale(expected, self.revision));
        }
        let latest = self.reviews.last().ok_or_else(|| {
            Error::precondition("record a review before a repair pass")
                .with_hint("a pass answers a located critique of the latest review")
        })?;
        let (used, allowed) = self.pass_budget().unwrap_or_default();
        if used >= allowed as usize {
            return Err(Error::limit(format!(
                "review {} allowed {allowed} repair passes and all were used",
                latest.number
            ))
            .with_hint("record a review of the current revision: accept it, or revert to the accepted state"));
        }
        let target = format!("{feature}/{}", criterion.name());
        match latest
            .feature(feature)?
            .shortfall(latest.standard, criterion)
        {
            Some(gap) if gap > 0 => Ok(latest),
            _ => Err(Error::precondition(format!(
                "{target} is not a blocked cell of review {}",
                latest.number
            ))
            .with_target(target)
            .with_hint(
                "choose a cell graded below the standard, such as the review's first repair",
            )),
        }
    }

    /// Record a repair pass on the latest review. With no failed check its
    /// changes become one new state; otherwise only the record changes.
    pub fn record_pass(&mut self, attempt: Attempt) -> Result<&Pass> {
        attempt.validate()?;
        self.check(attempt.expected, &attempt.label)?;
        let review = self
            .check_pass(attempt.expected, &attempt.feature, attempt.criterion)?
            .number;
        let number = self.passes.last().map_or(self.dropped_passes, |p| p.number) + 1;
        let operations: Vec<Operation> = attempt.changes.iter().map(Change::operation).collect();
        let base = self.revision;
        let revision = if attempt.failed.is_empty() {
            let (document, scene) = self.evaluate(&attempt.changes)?;
            self.push(
                &attempt.label,
                document,
                scene,
                EventKind::Repair,
                operations.clone(),
            )?;
            Some(self.revision)
        } else {
            self.record(
                EventKind::Repair,
                base,
                format!("rejected repair pass {number}"),
                operations.clone(),
            );
            None
        };
        self.passes.push(Pass {
            number,
            review,
            feature: attempt.feature,
            criterion: attempt.criterion,
            hypothesis: attempt.hypothesis,
            operations,
            base,
            revision,
            failed: attempt.failed,
            actor: self.actor.clone(),
            time: now(),
        });
        if self.passes.len() > MAX_PASSES {
            self.passes.remove(0);
            self.dropped_passes += 1;
        }
        Ok(self.passes.last().expect("a pass was just recorded"))
    }

    /// Restore the last accepted review's document as a new state.
    pub fn revert(&mut self, expected: u64) -> Result<()> {
        if expected != self.revision {
            return Err(Error::stale(expected, self.revision));
        }
        let baseline = self.baseline.as_ref().ok_or_else(|| {
            Error::precondition("no accepted review to revert to")
                .with_hint("record a review with accept to set the baseline")
        })?;
        if baseline.document == *self.document() {
            return Err(Error::precondition(format!(
                "the project is already in the state of accepted review {}",
                baseline.review
            )));
        }
        let document = baseline.document.clone();
        let label = format!("revert to review {}", baseline.review);
        let operations = vec![Operation {
            op: "revert".into(),
            target: Some(format!("review {}", baseline.review)),
            value: None,
        }];
        let scene = document.compile()?;
        self.push(&label, document, scene, EventKind::Revert, operations)
    }

    /// Apply `changes` to a copy of the active document and compile it,
    /// without recording anything.
    pub fn evaluate(&self, changes: &[Change]) -> Result<(Document, Scene)> {
        if changes.is_empty() || changes.len() > 512 {
            return Err("expected 1..512 operations".into());
        }
        let mut next = self.document().clone();
        for (i, c) in changes.iter().enumerate() {
            c.apply(&mut next)
                .map_err(|e| e.context(format_args!("change {i}")))?;
        }
        let scene = next.compile()?;
        Ok((next, scene))
    }

    pub fn preview(&self, changes: &[Change]) -> Result<Document> {
        Ok(self.evaluate(changes)?.0)
    }

    /// Check that an edit planned at `expected` with `label` could commit now.
    pub fn check(&self, expected: u64, label: &str) -> Result<()> {
        if expected != self.revision {
            return Err(Error::stale(expected, self.revision));
        }
        if !text_ok(label, MAX_LABEL) {
            return Err(Error::invalid(
                "revision label must be 1..256 bytes of nonblank text",
            ));
        }
        Ok(())
    }

    pub fn commit(&mut self, expected: u64, label: &str, changes: &[Change]) -> Result<()> {
        self.check(expected, label)?;
        let (document, scene) = self.evaluate(changes)?;
        let operations = changes.iter().map(Change::operation).collect();
        self.push(label, document, scene, EventKind::Commit, operations)
    }

    /// Make `document` the active state after the current one, discarding any redo branch.
    fn push(
        &mut self,
        label: &str,
        document: Document,
        scene: Scene,
        kind: EventKind,
        operations: Vec<Operation>,
    ) -> Result<()> {
        let number = self.next()?;
        self.states.truncate(self.cursor + 1);
        self.states.push(State {
            number,
            label: label.to_owned(),
            document,
        });
        if self.states.len() > MAX_STATES {
            self.states.remove(0);
            self.dropped_states += 1;
        }
        self.cursor = self.states.len() - 1;
        self.scene = OnceLock::from(scene);
        let base = self.revision;
        self.revision = number;
        self.record(kind, base, label.to_owned(), operations);
        Ok(())
    }

    fn record(&mut self, kind: EventKind, base: u64, label: String, operations: Vec<Operation>) {
        self.journal.push(Event {
            revision: self.revision,
            base,
            kind,
            label,
            operations,
            actor: self.actor.clone(),
            time: now(),
        });
        if self.journal.len() > MAX_EVENTS {
            let excess = self.journal.len() - MAX_EVENTS;
            self.journal.drain(..excess);
            self.dropped_events += excess as u64;
        }
    }

    fn next(&self) -> Result<u64> {
        self.revision
            .checked_add(1)
            .ok_or_else(|| Error::limit("revision counter exhausted"))
    }
    pub fn set(&mut self, key: &str, value: f32) -> Result<()> {
        self.commit(
            self.revision,
            &format!("set {key}"),
            &[Change::Set {
                key: key.into(),
                value,
            }],
        )
    }

    fn seek(&mut self, cursor: usize, kind: EventKind, label: String) -> Result<()> {
        let scene = self.states[cursor].document.compile()?;
        let base = self.revision;
        self.revision = self.next()?;
        self.cursor = cursor;
        self.scene = OnceLock::from(scene);
        self.record(kind, base, label, Vec::new());
        Ok(())
    }
    pub fn undo(&mut self) -> Result<()> {
        if !self.can_undo() {
            return Err(Error::precondition("nothing to undo"));
        }
        let label = format!("undo {}", self.states[self.cursor].label);
        self.seek(self.cursor - 1, EventKind::Undo, label)
    }
    pub fn redo(&mut self) -> Result<()> {
        if !self.can_redo() {
            return Err(Error::precondition("nothing to redo"));
        }
        let label = format!("redo {}", self.states[self.cursor + 1].label);
        self.seek(self.cursor + 1, EventKind::Redo, label)
    }

    /// Read a plain VCL program as an initial project, or a saved project.
    /// To change the file afterwards use [`crate::ProjectFile`].
    pub fn load(path: &Path) -> Result<Self> {
        Self::from_bytes(&read_bytes(path)?)
    }

    /// Parse the same bytes whose digest was verified by a storage adapter.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_BYTES {
            return Err(Error::limit("input exceeds 32 MiB"));
        }
        Self::from_value(serde_json::from_slice(bytes)?)
    }

    fn from_value(value: Value) -> Result<Self> {
        let Some(stored) = value.get("format_version") else {
            return Self::new(
                serde_json::from_value(value).map_err(|e| Error::document(e.to_string()))?,
            );
        };
        let version = stored
            .as_u64()
            .ok_or_else(|| Error::document("format_version must be a positive integer"))?;
        if version == 0 || version > u64::from(FORMAT_VERSION) {
            return Err(
                Error::unsupported(format!("unsupported project version {version}")).with_hint(
                    "this project was written by a newer VRE or is corrupt; open it with the VRE that wrote it",
                ),
            );
        }
        let Saved {
            format_version,
            revision,
            cursor,
            states,
            journal,
            dropped_states,
            dropped_events,
            reviews,
            passes,
            baseline,
            dropped_reviews,
            dropped_passes,
        } = serde_json::from_value(migrate(value, version)?)
            .map_err(|e| Error::document(e.to_string()))?;
        if states.is_empty()
            || states.len() > MAX_STATES
            || cursor >= states.len()
            || states.windows(2).any(|s| s[0].number >= s[1].number)
            || states.iter().any(|s| {
                s.number > revision
                    || s.document.id != states[0].document.id
                    || !(1..=crate::VCL_VERSION).contains(&s.document.version)
                    || s.label.len() > MAX_LABEL
            })
        {
            return Err(Error::document("invalid project history"));
        }
        if journal.len() > MAX_EVENTS
            || journal.iter().any(|e| {
                e.revision > revision
                    || e.base > e.revision
                    || e.label.len() > MAX_LABEL
                    || e.operations.len() > 512
                    || e.actor.as_ref().is_some_and(|a| a.len() > MAX_ACTOR)
            })
        {
            return Err(Error::document("invalid project journal"));
        }
        if reviews.len() > MAX_REVIEWS
            || reviews.windows(2).any(|r| r[0].number >= r[1].number)
            || passes.len() > MAX_PASSES
            || passes.windows(2).any(|p| p[0].number >= p[1].number)
        {
            return Err(Error::document("invalid project reviews"));
        }
        for r in &reviews {
            r.validate(revision)
                .map_err(|e| Error::document(format!("review {}: {}", r.number, e.message)))?;
        }
        for p in &passes {
            p.validate(revision)?;
        }
        if let Some(b) = &baseline
            && (!reviews.iter().any(|r| r.number == b.review && r.accepted)
                || b.revision > revision
                || b.document.id != states[0].document.id
                || !(1..=crate::VCL_VERSION).contains(&b.document.version))
        {
            return Err(Error::document("invalid review baseline"));
        }
        // Validate inactive states on activation to bound load cost.
        let scene = OnceLock::from(states[cursor].document.compile()?);
        Ok(Self {
            format_version,
            revision,
            cursor,
            states,
            journal,
            dropped_states,
            dropped_events,
            reviews,
            passes,
            baseline,
            dropped_reviews,
            dropped_passes,
            actor: None,
            scene,
        })
    }

    /// Serialize the project with its history and journal.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self).map_err(|e| Error::internal(e.to_string()))?;
        if bytes.len() > MAX_BYTES {
            return Err(Error::limit(
                "snapshot exceeds 32 MiB; save the current document without history",
            ));
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V1: &str = include_str!("../../../tests/fixtures/project-v1.vre");
    const V2: &str = include_str!("../../../tests/fixtures/project-v2.vre");

    #[test]
    fn format_1_projects_migrate_with_their_history_and_a_journal_entry() {
        let project = Project::from_bytes(V1.as_bytes()).unwrap();
        assert_eq!(project.revision(), 3);
        assert!(project.can_undo() && project.can_redo());
        assert_eq!(project.history().count(), 3);
        let [first, second] = project.journal() else {
            panic!("expected one migration event per format step")
        };
        assert!([first, second].iter().all(|e| e.kind == EventKind::Migrate));
        assert_eq!((first.revision, first.base), (3, 3));
        assert!(second.label.contains("from 2 to 3"));
        let saved: Value = serde_json::from_slice(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(saved["format_version"], FORMAT_VERSION);
        // A migrated project reads back unchanged.
        let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(again.to_bytes().unwrap(), project.to_bytes().unwrap());
    }

    #[test]
    fn format_2_projects_keep_their_journal_and_gain_an_empty_review_log() {
        let project = Project::from_bytes(V2.as_bytes()).unwrap();
        assert_eq!(project.revision(), 5);
        assert!(project.can_undo() && project.can_redo());
        let kinds: Vec<_> = project.journal().iter().map(|e| e.kind).collect();
        use EventKind::*;
        assert_eq!(kinds, [Migrate, Commit, Undo, Migrate]);
        assert_eq!(project.journal()[1].actor.as_deref(), Some("fixture"));
        assert!(project.reviews().is_empty() && project.baseline().is_none());
        let saved: Value = serde_json::from_slice(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(saved["format_version"], 3);
        // Empty review records are not written.
        assert!(saved.get("reviews").is_none() && saved.get("baseline").is_none());
        // A full journal stays within its window across the migration.
        let mut full: Value = serde_json::from_str(V2).unwrap();
        let event = full["journal"][1].clone();
        full["journal"] = json!(vec![event; MAX_EVENTS]);
        let migrated = Project::from_value(full).unwrap();
        assert_eq!(migrated.journal().len(), MAX_EVENTS);
        assert_eq!(migrated.dropped_events(), 1);
    }

    #[test]
    fn declared_controls_reject_values_outside_their_range() {
        let mut project = Project::from_bytes(V1.as_bytes()).unwrap();
        let define: Change = serde_json::from_value(json!({
            "op":"define","key":"lean","value":5,"unit":"deg","min":-10,"max":10,
            "description":"Lean of the cap in degrees"
        }))
        .unwrap();
        project.commit(3, "declare lean", &[define]).unwrap();
        let p = &project.document().parameters["lean"];
        assert_eq!((p.min, p.max), (Some(-10.), Some(10.)));
        let error = project.set("lean", 12.).unwrap_err();
        assert_eq!(error.code, crate::ErrorCode::OutOfRange);
        assert_eq!(error.target.as_deref(), Some("lean"));
        // Narrowing the range below the current value is refused.
        let narrow: Change =
            serde_json::from_value(json!({"op":"describe","key":"lean","min":0,"max":4})).unwrap();
        let rev = project.revision();
        assert!(project.commit(rev, "narrow", &[narrow]).is_err());
        // Widening it allows the value, and the journal names the change.
        let widen: Change = serde_json::from_value(
            json!({"op":"describe","key":"lean","unit":"deg","min":-20,"max":20}),
        )
        .unwrap();
        project.commit(rev, "widen", &[widen]).unwrap();
        project.set("lean", 12.).unwrap();
        assert!(project.document().parameters["lean"].description.is_none());
        let ops: Vec<_> = project
            .journal()
            .iter()
            .flat_map(|e| &e.operations)
            .collect();
        assert!(
            ops.iter()
                .any(|o| o.op == "describe" && o.target.as_deref() == Some("lean"))
        );
        // Undeclared controls stay bare numbers on disk.
        let saved: Value = serde_json::from_slice(&project.to_bytes().unwrap()).unwrap();
        let active = &saved["states"][saved["cursor"].as_u64().unwrap() as usize];
        assert!(active["document"]["parameters"]["height"].is_number());
        assert!(active["document"]["parameters"]["lean"].is_object());
    }

    #[test]
    fn unknown_or_future_formats_are_rejected_with_a_clear_code() {
        for version in [0, 4, 99] {
            let mut value: Value = serde_json::from_str(V1).unwrap();
            value["format_version"] = json!(version);
            let error = Project::from_value(value).unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::UnsupportedVersion);
        }
    }

    #[test]
    fn journal_records_operations_actor_and_bounded_history() {
        let mut project = Project::from_bytes(V1.as_bytes()).unwrap();
        project.set_actor("mcp:test\u{7}-client");
        project.set("height", 0.3).unwrap();
        project.undo().unwrap();
        project.redo().unwrap();
        // Two migration events (format 1 to 2, then 2 to 3) precede the edits.
        let events = &project.journal()[2..];
        let commit = &events[0];
        assert_eq!(commit.kind, EventKind::Commit);
        assert_eq!(commit.actor.as_deref(), Some("mcp:test-client"));
        assert_eq!(commit.operations[0].op, "set");
        assert_eq!(commit.operations[0].target.as_deref(), Some("height"));
        assert_eq!(commit.operations[0].value, Some(0.3));
        assert_eq!(commit.base, 3);
        assert!(commit.time.is_some());
        assert_eq!(events[1].kind, EventKind::Undo);
        assert_eq!(events[1].label, "undo set height");
        assert_eq!(events[2].kind, EventKind::Redo);
        // The undo window keeps 32 states and counts what it drops.
        for i in 0..40 {
            project.set("height", 0.2 + i as f32 * 0.001).unwrap();
        }
        assert_eq!(project.history().count(), MAX_STATES);
        assert!(project.dropped_states() > 0);
        for _ in 0..300 {
            project.undo().unwrap();
            project.redo().unwrap();
        }
        assert_eq!(project.journal().len(), MAX_EVENTS);
        assert!(project.dropped_events() > 0);
        let reread = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(reread.dropped_events(), project.dropped_events());
        assert_eq!(reread.journal(), project.journal());
    }

    mod reviews {
        use super::*;
        use crate::review::{
            Criterion, Feature, Judgment, Ratings, Region, Standard, Status, Verdict,
        };

        fn judgment(grade: u8) -> Option<Judgment> {
            Some(Judgment {
                grade,
                observation: format!("grade {grade} evidence"),
                previous: None,
                region: (grade < 3).then_some(Region {
                    view: 0,
                    bounds_px: [10, 10, 60, 60],
                }),
                reference: (grade < 3).then(|| "the reference shows a taller cap".into()),
                edit: (grade < 3).then(|| "raise the cap".into()),
            })
        }

        fn features(cap: u8) -> Vec<Feature> {
            let all = |g: u8| Ratings {
                composition: judgment(g),
                identity: judgment(g),
                color: judgment(g),
                volume: judgment(g),
                detail: judgment(g),
            };
            vec![
                Feature {
                    name: "lantern".into(),
                    parts: vec![],
                    defining_detail: false,
                    ratings: all(3),
                },
                Feature {
                    name: "cap".into(),
                    parts: vec!["cap".into()],
                    defining_detail: false,
                    ratings: Ratings {
                        composition: judgment(cap),
                        ..all(3)
                    },
                },
            ]
        }

        fn submission(project: &Project, cap: u8, accept: bool) -> Submission {
            let camera = Camera {
                width: 128,
                height: 128,
                ..Camera::default()
            };
            Submission {
                revision: project.revision(),
                reference_id: "lantern-sketch".into(),
                standard: Standard::Benchmark,
                cameras: [camera.clone(), Camera { yaw: 40., ..camera }],
                features: features(cap),
                unseen: vec![],
                accept,
                passes: 2,
            }
        }

        fn attempt(project: &Project, value: f32, failed: &[&str]) -> Attempt {
            Attempt {
                expected: project.revision(),
                label: "raise the cap".into(),
                feature: "cap".into(),
                criterion: Criterion::Composition,
                hypothesis: "a taller body lifts the cap into the reference outline".into(),
                changes: vec![Change::Set {
                    key: "height".into(),
                    value,
                }],
                failed: failed.iter().map(|f| f.to_string()).collect(),
            }
        }

        use crate::Camera;

        #[test]
        fn accepted_reviews_set_the_baseline_and_later_ones_compare_with_it() {
            let mut project = Project::from_bytes(V2.as_bytes()).unwrap();
            project.set_actor("reviewer");
            let first = project
                .record_review(submission(&project, 2, true))
                .unwrap()
                .clone();
            assert_eq!(first.number, 1);
            assert_eq!(first.status, Status::NeedsWork);
            assert_eq!(first.comparison.verdict, Verdict::First);
            assert_eq!(first.actor.as_deref(), Some("reviewer"));
            assert_eq!(project.baseline().unwrap().revision, 5);
            assert_eq!(project.journal().last().unwrap().kind, EventKind::Review);
            // Recording a review leaves the document and revision alone.
            assert_eq!(project.revision(), 5);

            // A pass on the blocked cell commits one state.
            let pass = project.record_pass(attempt(&project, 0.3, &[])).unwrap();
            assert_eq!((pass.number, pass.review, pass.revision), (1, 1, Some(6)));
            assert_eq!(project.journal().last().unwrap().kind, EventKind::Repair);

            // The next review fills previous grades from the baseline.
            let second = project
                .record_review(submission(&project, 3, true))
                .unwrap()
                .clone();
            assert_eq!(second.comparison.verdict, Verdict::Improved);
            assert_eq!(second.comparison.baseline, Some(1));
            let cell = second.features[1].ratings.composition.as_ref().unwrap();
            assert_eq!(cell.previous, Some(2));
            assert_eq!(second.status, Status::MeetsRubric);
            assert_eq!(project.baseline().unwrap().review, 2);

            // A lower grade on a changed document regresses and blocks acceptance.
            project.set("height", 0.32).unwrap();
            let error = project
                .record_review(submission(&project, 2, true))
                .unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::Precondition);
            assert!(error.details.unwrap()["regressions"][0]["criterion"] == "composition");
            let third = project
                .record_review(submission(&project, 2, false))
                .unwrap()
                .clone();
            assert_eq!(third.comparison.verdict, Verdict::Regressed);
            assert_eq!(third.status, Status::NeedsWork);

            // Revert restores the accepted state as a new revision.
            let before = project.revision();
            project.revert(before).unwrap();
            assert_eq!(project.revision(), before + 1);
            assert_eq!(*project.document(), project.baseline().unwrap().document);
            assert_eq!(project.journal().last().unwrap().kind, EventKind::Revert);
            assert_eq!(
                project.revert(project.revision()).unwrap_err().code,
                crate::ErrorCode::Precondition
            );
            // Undo reverses the revert like any other state.
            project.undo().unwrap();
            assert_eq!(project.document().parameters["height"].value, 0.32);

            // Everything survives a round trip.
            let bytes = project.to_bytes().unwrap();
            let again = Project::from_bytes(&bytes).unwrap();
            assert_eq!(again.reviews(), project.reviews());
            assert_eq!(again.passes(), project.passes());
            assert_eq!(again.baseline(), project.baseline());
            assert_eq!(again.to_bytes().unwrap(), bytes);
        }

        #[test]
        fn rereviewing_the_accepted_document_revises_grades_without_regressing() {
            let mut project = Project::from_bytes(V2.as_bytes()).unwrap();
            project
                .record_review(submission(&project, 3, true))
                .unwrap();
            let revised = project
                .record_review(submission(&project, 1, true))
                .unwrap();
            assert_eq!(revised.comparison.verdict, Verdict::Revised);
            assert!(revised.comparison.regressions.is_empty());
            assert_eq!(project.baseline().unwrap().review, 2);
        }

        #[test]
        fn low_grades_must_be_located_and_explicit_previous_grades_must_agree() {
            let mut project = Project::from_bytes(V2.as_bytes()).unwrap();
            let mut unlocated = submission(&project, 1, false);
            unlocated.features[1]
                .ratings
                .composition
                .as_mut()
                .unwrap()
                .edit = None;
            let error = project.record_review(unlocated).unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::InvalidInput);
            assert_eq!(error.target.as_deref(), Some("cap/composition"));
            assert!(project.reviews().is_empty());

            let mut outside = submission(&project, 1, false);
            outside.features[1]
                .ratings
                .composition
                .as_mut()
                .unwrap()
                .region = Some(Region {
                view: 1,
                bounds_px: [0, 0, 129, 10],
            });
            assert_eq!(
                project.record_review(outside).unwrap_err().code,
                crate::ErrorCode::OutOfRange
            );

            project
                .record_review(submission(&project, 2, true))
                .unwrap();
            project.set("height", 0.3).unwrap();
            let mut wrong = submission(&project, 2, false);
            wrong.features[1]
                .ratings
                .composition
                .as_mut()
                .unwrap()
                .previous = Some(3);
            let error = project.record_review(wrong).unwrap_err();
            assert_eq!(error.target.as_deref(), Some("cap/composition"));
            let stale = submission(&project, 2, false);
            project.set("height", 0.31).unwrap();
            assert_eq!(
                project.record_review(stale).unwrap_err().code,
                crate::ErrorCode::StaleRevision
            );
        }

        #[test]
        fn passes_answer_blocked_cells_within_the_budget_of_the_latest_review() {
            let mut project = Project::from_bytes(V2.as_bytes()).unwrap();
            assert_eq!(
                project
                    .record_pass(attempt(&project, 0.3, &[]))
                    .unwrap_err()
                    .code,
                crate::ErrorCode::Precondition
            );
            project
                .record_review(submission(&project, 2, true))
                .unwrap();
            // Only blocked cells can be addressed.
            let mut passing = attempt(&project, 0.3, &[]);
            passing.criterion = Criterion::Color;
            assert_eq!(
                project.record_pass(passing).unwrap_err().code,
                crate::ErrorCode::Precondition
            );
            // At most two changes.
            let mut large = attempt(&project, 0.3, &[]);
            large.changes = vec![large.changes[0].clone(); 3];
            assert_eq!(
                project.record_pass(large).unwrap_err().code,
                crate::ErrorCode::OutOfRange
            );
            // A failed check records the attempt and changes nothing.
            let revision = project.revision();
            let document = project.document().clone();
            let rejected = project
                .record_pass(attempt(&project, 0.3, &["protected"]))
                .unwrap()
                .clone();
            assert_eq!(rejected.revision, None);
            assert_eq!(rejected.failed, ["protected"]);
            assert_eq!(project.revision(), revision);
            assert_eq!(*project.document(), document);
            assert_eq!(
                project.journal().last().unwrap().label,
                "rejected repair pass 1"
            );
            project.record_pass(attempt(&project, 0.3, &[])).unwrap();
            assert_eq!(project.pass_budget(), Some((2, 2)));
            let error = project
                .record_pass(attempt(&project, 0.31, &[]))
                .unwrap_err();
            assert_eq!(error.code, crate::ErrorCode::LimitExceeded);
            // A new review opens a new budget.
            project
                .record_review(submission(&project, 2, false))
                .unwrap();
            assert_eq!(project.pass_budget(), Some((0, 2)));
        }

        #[test]
        fn the_review_window_keeps_the_baseline() {
            let mut project = Project::from_bytes(V2.as_bytes()).unwrap();
            project
                .record_review(submission(&project, 2, true))
                .unwrap();
            for _ in 0..MAX_REVIEWS + 3 {
                project
                    .record_review(submission(&project, 2, false))
                    .unwrap();
            }
            assert_eq!(project.reviews().len(), MAX_REVIEWS);
            assert_eq!(project.reviews()[0].number, 1);
            assert_eq!(project.baseline_review().unwrap().number, 1);
            assert_eq!(project.dropped_reviews(), 4);
            assert_eq!(
                project.reviews().last().unwrap().number,
                MAX_REVIEWS as u64 + 4
            );
            let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
            assert_eq!(again.reviews().len(), MAX_REVIEWS);
        }

        #[test]
        fn corrupt_review_records_are_rejected_on_load() {
            let mut project = Project::from_bytes(V2.as_bytes()).unwrap();
            project
                .record_review(submission(&project, 2, true))
                .unwrap();
            let saved: Value = serde_json::from_slice(&project.to_bytes().unwrap()).unwrap();
            let mut bad = saved.clone();
            bad["reviews"][0]["features"][1]["ratings"]["composition"]["grade"] = json!(7);
            assert_eq!(
                Project::from_value(bad).unwrap_err().code,
                crate::ErrorCode::InvalidDocument
            );
            let mut orphan = saved.clone();
            orphan["baseline"]["review"] = json!(9);
            assert_eq!(
                Project::from_value(orphan).unwrap_err().code,
                crate::ErrorCode::InvalidDocument
            );
            let mut future = saved;
            future["reviews"][0]["revision"] = json!(99);
            assert!(Project::from_value(future).is_err());
        }
    }
}
