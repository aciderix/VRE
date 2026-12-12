use crate::{Document, Error, Material, Node, Recipe, Result, Scene};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_STATES: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Adjust an existing VCL parameter, propagating to all dependent parts.
    Set {
        key: String,
        value: f32,
    },
    /// Declare a numeric control for use by this edit or a subsequent one.
    Define {
        key: String,
        value: f32,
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
}

impl Change {
    fn apply(&self, doc: &mut Document) -> Result<()> {
        match self {
            Change::Set { key, value } => {
                *doc.parameters
                    .get_mut(key)
                    .ok_or_else(|| Error::not_found("parameter", key))? = *value
            }
            Change::Define { key, value } => {
                if doc.parameters.insert(key.clone(), *value).is_some() {
                    return Err(
                        Error::exists(format!("parameter {key} already exists")).with_target(key)
                    );
                }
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

/// A versioned linear history. A new edit after undo starts from that revision.
/// The revision counter also advances on undo and redo for optimistic clients.
#[derive(Clone, Debug, Serialize)]
pub struct Project {
    format_version: u32,
    revision: u64,
    cursor: usize,
    states: Vec<State>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    format_version: u32,
    revision: u64,
    cursor: usize,
    states: Vec<State>,
}

impl Project {
    pub fn new(document: Document) -> Result<Self> {
        document.compile()?;
        Ok(Self {
            format_version: 1,
            revision: 0,
            cursor: 0,
            states: vec![State {
                number: 0,
                label: "initial".into(),
                document,
            }],
        })
    }

    pub fn document(&self) -> &Document {
        &self.states[self.cursor].document
    }
    pub fn scene(&self) -> Result<Scene> {
        self.document().compile()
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
    pub fn history(&self) -> impl Iterator<Item = (u64, &str, bool)> {
        self.states
            .iter()
            .enumerate()
            .map(|(i, s)| (s.number, s.label.as_str(), i == self.cursor))
    }

    pub fn preview(&self, changes: &[Change]) -> Result<Document> {
        if changes.is_empty() || changes.len() > 512 {
            return Err("expected 1..512 operations".into());
        }
        let mut next = self.document().clone();
        for (i, c) in changes.iter().enumerate() {
            c.apply(&mut next)
                .map_err(|e| e.context(format_args!("change {i}")))?;
        }
        next.compile()?;
        Ok(next)
    }

    pub fn commit(&mut self, expected: u64, label: &str, changes: &[Change]) -> Result<()> {
        if expected != self.revision {
            return Err(Error::stale(expected, self.revision));
        }
        if label.trim().is_empty() || label.len() > 256 {
            return Err("invalid revision label".into());
        }
        let document = self.preview(changes)?;
        let number = self.next()?;
        self.states.truncate(self.cursor + 1);
        self.states.push(State {
            number,
            label: label.to_owned(),
            document,
        });
        if self.states.len() > MAX_STATES {
            self.states.remove(0);
        }
        self.cursor = self.states.len() - 1;
        self.revision = number;
        Ok(())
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

    fn seek(&mut self, cursor: usize) -> Result<()> {
        self.states[cursor].document.compile()?;
        self.revision = self.next()?;
        self.cursor = cursor;
        Ok(())
    }
    pub fn undo(&mut self) -> Result<()> {
        if !self.can_undo() {
            return Err(Error::precondition("nothing to undo"));
        }
        self.seek(self.cursor - 1)
    }
    pub fn redo(&mut self) -> Result<()> {
        if !self.can_redo() {
            return Err(Error::precondition("nothing to redo"));
        }
        self.seek(self.cursor + 1)
    }

    /// Accept a plain VCL program as an initial project, or a full snapshot.
    pub fn load(path: &Path) -> Result<Self> {
        Self::from_value(read_json(path)?)
    }

    /// Parse the same bytes whose digest was verified by a storage adapter.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_BYTES {
            return Err(Error::limit("input exceeds 32 MiB"));
        }
        Self::from_value(serde_json::from_slice(bytes)?)
    }

    fn from_value(value: serde_json::Value) -> Result<Self> {
        if value.get("format_version").is_none() {
            return Self::new(
                serde_json::from_value(value).map_err(|e| Error::document(e.to_string()))?,
            );
        }
        let Saved {
            format_version,
            revision,
            cursor,
            states,
        } = serde_json::from_value(value).map_err(|e| Error::document(e.to_string()))?;
        if format_version != 1 {
            return Err(Error::unsupported(format!(
                "unsupported project version {format_version}"
            )));
        }
        if states.len() > MAX_STATES
            || cursor >= states.len()
            || states.windows(2).any(|s| s[0].number >= s[1].number)
            || states.iter().any(|s| {
                s.number > revision
                    || s.document.id != states[0].document.id
                    || s.document.version != 1
                    || s.label.len() > 256
            })
        {
            return Err(Error::document("invalid project history"));
        }
        // Validate inactive states on activation to bound load cost.
        states[cursor].document.compile()?;
        Ok(Self {
            format_version,
            revision,
            cursor,
            states,
        })
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self).map_err(|e| Error::internal(e.to_string()))?;
        if bytes.len() > MAX_BYTES {
            return Err(Error::limit(
                "snapshot exceeds 32 MiB; save the current document without history",
            ));
        }
        write_atomic(path, &bytes)
    }
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes))
        .map_err(|e| Error::io(path, &e))?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::limit(format!("{} exceeds 32 MiB", path.display())));
    }
    serde_json::from_slice(&bytes).map_err(|e| {
        Error::invalid(format!("{}: {e}", path.display())).with_target(path.display().to_string())
    })
}

/// Commit by rename in the same directory. Failures before rename leave the old file intact.
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().ok_or_else(|| {
        Error::invalid("invalid output path").with_target(path.display().to_string())
    })?;
    let (temp, mut file) = loop {
        let temp = parent.join(format!(
            ".vre-{}-{}.tmp",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::File::create_new(&temp) {
            Ok(f) => break (temp, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(path, &e)),
        }
    };
    let result = file
        .write_all(data)
        .and_then(|_| file.sync_all())
        .and_then(|_| {
            drop(file);
            std::fs::rename(&temp, path)
        });
    if let Err(e) = result {
        let _ = std::fs::remove_file(temp);
        return Err(Error::io(path, &e));
    }
    Ok(())
}
