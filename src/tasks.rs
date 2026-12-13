//! Background tasks of a long-lived host such as `vre mcp`.
//!
//! `start` runs a read-only tool on its own thread against the project's
//! current revision and answers at once with a task ID. `task` reports the
//! stage and progress, then the result and whether the project has moved
//! on since. `cancel` stops the work at its next step. A cancelled or
//! failed task writes nothing. Tasks live as long as the host process: after
//! a restart their IDs are unknown, and the tool runs again from the start.
use crate::tools::{self, Host, Output};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use vre_core::{Control, Error, ErrorCode, Progress, Project, Result};

/// Arguments of `start`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// A read-only tool, such as `compare` with several trials, `explore`,
    /// `assembly` or a probed `editability`.
    pub tool: String,
    /// The tool's own arguments.
    #[serde(default = "empty")]
    pub arguments: Value,
}

fn empty() -> Value {
    json!({})
}

/// Arguments of `task`.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// The task to read. Omit it to list the tasks this host keeps.
    #[serde(default)]
    pub task_id: Option<String>,
    /// Wait up to this many milliseconds for the task to finish, 0 to 30,000.
    /// Default 0: answer at once.
    #[serde(default)]
    #[schemars(range(max = 30000))]
    pub wait_ms: u64,
}

/// Arguments of `cancel`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cancel {
    pub task_id: String,
}

/// Tasks running at once.
const RUNNING: usize = 4;
/// Tasks kept, finished ones included. The oldest finished go first.
const KEEP: usize = 16;
const MAX_WAIT_MS: u64 = 30_000;

enum State {
    Working,
    Completed(Output),
    Failed(Error),
    Cancelled,
}

impl State {
    fn name(&self) -> &'static str {
        match self {
            State::Working => "working",
            State::Completed(_) => "completed",
            State::Failed(_) => "failed",
            State::Cancelled => "cancelled",
        }
    }
}

struct Entry {
    id: String,
    /// Read again when a finished task is reported, to tell whether the
    /// project has moved on since the result was computed.
    project: PathBuf,
    tool: String,
    revision: u64,
    started: Instant,
    elapsed: Option<Duration>,
    control: Control,
    progress: Arc<Mutex<Option<Progress>>>,
    state: State,
}

#[derive(Default)]
struct Table {
    next: u64,
    entries: Vec<Entry>,
}

type Shared = Arc<(Mutex<Table>, Condvar)>;

/// The tasks of one host process.
pub struct Tasks {
    shared: Shared,
    prefix: String,
}

impl Default for Tasks {
    fn default() -> Self {
        Self::new()
    }
}

fn guard(shared: &Shared) -> MutexGuard<'_, Table> {
    shared
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Tasks {
    pub fn new() -> Self {
        // IDs from an earlier host process never resolve here.
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self {
            shared: Arc::default(),
            prefix: format!("t{:x}", seconds % 0x100000),
        }
    }

    /// Run `start.tool` in the background and return its task ID.
    pub fn start(&self, host: &Host, start: Start) -> Result<Value> {
        let tool = tools::catalog(host.export.is_some())
            .into_iter()
            .find(|t| t.name == start.tool)
            .ok_or_else(|| Error::not_found("tool", &start.tool))?;
        if !tool.hints.read_only {
            return Err(Error::invalid(format!(
                "{} changes the project or its outputs; only read-only tools run as tasks",
                tool.name
            ))
            .with_target("tool"));
        }
        let revision = Project::load(host.project)?.revision();
        let mut table = guard(&self.shared);
        let running = table
            .entries
            .iter()
            .filter(|e| matches!(e.state, State::Working))
            .count();
        if running >= RUNNING {
            return Err(Error::new(
                ErrorCode::Busy,
                format!("{RUNNING} tasks are already running"),
            )
            .with_hint("wait for one to finish or cancel one, then start again"));
        }
        while table.entries.len() >= KEEP {
            let Some(oldest) = table
                .entries
                .iter()
                .position(|e| !matches!(e.state, State::Working))
            else {
                break;
            };
            table.entries.remove(oldest);
        }
        table.next += 1;
        let id = format!("{}-{}", self.prefix, table.next);
        let progress = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&progress);
        let control = Control::with_progress(move |p: &Progress| {
            *sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
        });
        table.entries.push(Entry {
            id: id.clone(),
            project: host.project.to_path_buf(),
            tool: tool.name.to_owned(),
            revision,
            started: Instant::now(),
            elapsed: None,
            control: control.clone(),
            progress,
            state: State::Working,
        });
        drop(table);

        let shared = Arc::clone(&self.shared);
        let (project, export, actor) = (
            host.project.to_path_buf(),
            host.export.map(Path::to_path_buf),
            format!("{}:task", host.actor),
        );
        let (name, arguments, task) = (tool.name, start.arguments, id.clone());
        let spawned = std::thread::Builder::new()
            .name(format!("vre-{task}"))
            .spawn(move || {
                let host = Host {
                    project: &project,
                    export: export.as_deref(),
                    actor: &actor,
                    control,
                    tasks: None,
                };
                let result = catch_unwind(AssertUnwindSafe(|| tools::call(&host, name, arguments)))
                    .unwrap_or_else(|_| Err(Error::internal("the task's tool panicked")));
                let state = match result {
                    Ok(output) => State::Completed(output),
                    Err(error) if error.code == ErrorCode::Cancelled => State::Cancelled,
                    Err(error) => State::Failed(error),
                };
                let mut table = guard(&shared);
                if let Some(entry) = table.entries.iter_mut().find(|e| e.id == task) {
                    entry.elapsed = Some(entry.started.elapsed());
                    entry.state = state;
                }
                drop(table);
                shared.1.notify_all();
            });
        if let Err(error) = spawned {
            let mut table = guard(&self.shared);
            table.entries.retain(|e| e.id != id);
            return Err(Error::internal(format!(
                "cannot start a task thread: {error}"
            )));
        }
        Ok(json!({"task_id": id, "tool": tool.name, "status": "working", "revision": revision}))
    }

    /// A task's state, waiting up to `wait_ms` for it to finish, or the list
    /// of kept tasks.
    pub fn status(&self, query: &Query) -> Result<Output> {
        if query.wait_ms > MAX_WAIT_MS {
            return Err(
                Error::range(format!("wait_ms must be at most {MAX_WAIT_MS}"))
                    .with_target("wait_ms"),
            );
        }
        let mut table = guard(&self.shared);
        let Some(id) = &query.task_id else {
            let tasks: Vec<Value> = table.entries.iter().map(|e| summary(e).0).collect();
            return Ok(Output {
                data: json!({"tasks": tasks}),
                ..Output::default()
            });
        };
        let deadline = Instant::now() + Duration::from_millis(query.wait_ms);
        loop {
            let entry = table
                .entries
                .iter()
                .find(|e| &e.id == id)
                .ok_or_else(|| {
                    Error::not_found("task", id).with_hint(
                        "tasks end with the host process and only the latest 16 are kept; start the tool again",
                    )
                })?;
            let now = Instant::now();
            if !matches!(entry.state, State::Working) || now >= deadline {
                let (data, images) = summary(entry);
                return Ok(Output {
                    data,
                    images,
                    revision: None,
                });
            }
            table = self
                .shared
                .1
                .wait_timeout(table, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// Ask a task to stop at its next step.
    pub fn cancel(&self, id: &str) -> Result<Value> {
        let table = guard(&self.shared);
        let entry = table
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Error::not_found("task", id))?;
        let working = matches!(entry.state, State::Working);
        if working {
            entry.control.cancel();
        }
        Ok(json!({
            "task_id": id, "status": entry.state.name(), "cancel_requested": working,
            "note": if working { "the task stops at its next step; read it with task and wait_ms" } else { "the task had already finished" },
        }))
    }
}

impl Drop for Tasks {
    fn drop(&mut self) {
        for entry in &guard(&self.shared).entries {
            entry.control.cancel();
        }
    }
}

/// A task's report and the images of its result.
fn summary(entry: &Entry) -> (Value, Vec<Vec<u8>>) {
    let elapsed = entry.elapsed.unwrap_or_else(|| entry.started.elapsed());
    let progress = entry
        .progress
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let mut data = json!({
        "task_id": entry.id, "tool": entry.tool, "status": entry.state.name(),
        "elapsed_ms": elapsed.as_millis() as u64, "revision": entry.revision,
        "progress": progress, "cancel_requested": entry.control.is_cancelled(),
    });
    let mut images = Vec::new();
    match &entry.state {
        State::Working | State::Cancelled => {}
        State::Failed(error) => data["error"] = json!(error),
        State::Completed(output) => {
            let revision = output.revision.unwrap_or(entry.revision);
            let current = Project::load(&entry.project).ok().map(|p| p.revision());
            data["revision"] = json!(revision);
            data["current_revision"] = json!(current);
            data["stale"] = json!(current.is_some_and(|c| c != revision));
            data["result"] = output.data.clone();
            images.clone_from(&output.images);
        }
    }
    (data, images)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::{Change, ProjectFile};

    fn project(example: &str, label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vre-tasks-{label}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.vre");
        let _ = std::fs::remove_file(&path);
        let source = Project::load(Path::new(&format!("examples/{example}.json"))).unwrap();
        ProjectFile::create(&path, &source).unwrap();
        path
    }

    fn host<'a>(path: &'a Path, tasks: &'a Tasks) -> Host<'a> {
        Host {
            project: path,
            export: None,
            actor: "test",
            control: Control::new(),
            tasks: Some(tasks),
        }
    }

    fn read(tasks: &Tasks, id: &str, wait_ms: u64) -> Value {
        let query = Query {
            task_id: Some(id.into()),
            wait_ms,
        };
        tasks.status(&query).unwrap().data
    }

    #[test]
    fn a_finished_task_keeps_its_result_and_reports_when_the_project_moves_on() {
        let path = project("portal", "stale");
        let tasks = Tasks::new();
        let started = tasks
            .start(
                &host(&path, &tasks),
                Start {
                    tool: "editability".into(),
                    arguments: json!({"probe": true}),
                },
            )
            .unwrap();
        let id = started["task_id"].as_str().unwrap().to_owned();
        let done = read(&tasks, &id, 30_000);
        assert_eq!(done["status"], "completed", "{done}");
        assert_eq!(done["revision"], 0);
        assert_eq!(done["stale"], false);
        assert!(done["result"]["controls"]["count"].as_u64().unwrap() > 0);
        // Another writer commits: the result describes an older revision.
        ProjectFile::update(&path, |p| {
            let key = p.document().parameters.keys().next().unwrap().clone();
            let value = p.document().parameters[&key].value;
            p.commit(
                0,
                "nudge",
                &[Change::Set {
                    key,
                    value: value * 1.01,
                }],
            )
        })
        .unwrap();
        let later = read(&tasks, &id, 0);
        assert_eq!(later["stale"], true, "{later}");
        assert_eq!(later["current_revision"], 1);
        assert_eq!(tasks.cancel(&id).unwrap()["cancel_requested"], false);
        // A new host process knows none of the old IDs.
        let error = Tasks::new()
            .status(&Query {
                task_id: Some(id),
                wait_ms: 0,
            })
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert!(error.hint.unwrap().contains("start the tool again"));
    }

    #[test]
    fn a_cancelled_task_stops_between_steps_and_writes_nothing() {
        let path = project("gate-v2", "cancel");
        let before = std::fs::read(&path).unwrap();
        let tasks = Tasks::new();
        let started = tasks
            .start(
                &host(&path, &tasks),
                Start {
                    tool: "editability".into(),
                    arguments: json!({"probe": true}),
                },
            )
            .unwrap();
        let id = started["task_id"].as_str().unwrap().to_owned();
        // Wait for the first probed control, then cancel.
        let deadline = Instant::now() + Duration::from_secs(120);
        while read(&tasks, &id, 0)["progress"].is_null() {
            assert!(Instant::now() < deadline, "no progress");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(tasks.cancel(&id).unwrap()["cancel_requested"], true);
        let stopped = read(&tasks, &id, 30_000);
        assert_eq!(stopped["status"], "cancelled", "{stopped}");
        assert!(stopped.get("result").is_none());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn only_known_read_only_tools_start_and_waits_are_bounded() {
        let path = project("portal", "refuse");
        let tasks = Tasks::new();
        let refused = tasks
            .start(
                &host(&path, &tasks),
                Start {
                    tool: "apply".into(),
                    arguments: json!({}),
                },
            )
            .unwrap_err();
        assert_eq!(refused.code, ErrorCode::InvalidInput);
        assert_eq!(refused.target.as_deref(), Some("tool"));
        let unknown = tasks
            .start(
                &host(&path, &tasks),
                Start {
                    tool: "dream".into(),
                    arguments: json!({}),
                },
            )
            .unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
        let long = tasks
            .status(&Query {
                task_id: None,
                wait_ms: 30_001,
            })
            .unwrap_err();
        assert_eq!(long.target.as_deref(), Some("wait_ms"));
        assert_eq!(
            tasks.status(&Query::default()).unwrap().data,
            json!({"tasks": []})
        );
    }
}
