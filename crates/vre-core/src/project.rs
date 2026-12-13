use crate::storage::{MAX_BYTES, read_bytes};
use crate::{Derived, Document, Error, Material, Node, Parameter, Recipe, Result, Scene, Unit};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::OnceLock;

/// Version written by this build. Older versions are migrated on load.
pub const FORMAT_VERSION: u32 = 2;
/// Undo window. Older states are dropped and counted in `dropped_states`.
const MAX_STATES: usize = 32;
/// Journal window. Older events are dropped and counted in `dropped_events`.
const MAX_EVENTS: usize = 256;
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
    /// Raise the document to a newer VCL version. Version 2 adds
    /// expressions and derived quantities; nothing else changes.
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
                if *version != crate::VCL_VERSION || doc.version > *version {
                    return Err(Error::unsupported(format!(
                        "cannot change VCL version {} to {version}; this build upgrades to {}",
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

fn text_ok(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max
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
        let operations = changes.iter().map(Change::operation).collect();
        self.record(EventKind::Commit, base, label.to_owned(), operations);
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

    #[test]
    fn format_1_projects_migrate_with_their_history_and_a_journal_entry() {
        let project = Project::from_bytes(V1.as_bytes()).unwrap();
        assert_eq!(project.revision(), 3);
        assert!(project.can_undo() && project.can_redo());
        assert_eq!(project.history().count(), 3);
        let [event] = project.journal() else {
            panic!("expected one migration event")
        };
        assert_eq!(event.kind, EventKind::Migrate);
        assert_eq!((event.revision, event.base), (3, 3));
        let saved: Value = serde_json::from_slice(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(saved["format_version"], 2);
        // A migrated project reads back unchanged.
        let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(again.to_bytes().unwrap(), project.to_bytes().unwrap());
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
        for version in [0, 3, 99] {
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
        let events = project.journal();
        let commit = &events[1];
        assert_eq!(commit.kind, EventKind::Commit);
        assert_eq!(commit.actor.as_deref(), Some("mcp:test-client"));
        assert_eq!(commit.operations[0].op, "set");
        assert_eq!(commit.operations[0].target.as_deref(), Some("height"));
        assert_eq!(commit.operations[0].value, Some(0.3));
        assert_eq!(commit.base, 3);
        assert!(commit.time.is_some());
        assert_eq!(events[2].kind, EventKind::Undo);
        assert_eq!(events[2].label, "undo set height");
        assert_eq!(events[3].kind, EventKind::Redo);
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
}
