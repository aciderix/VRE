//! Bounded, transport-independent lifecycle primitives for agent work.
//!
//! Executors remain host-owned. This registry records their progress, safe
//! cancellation points, and resumable checkpoints without spawning workers.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt};

pub const AGENT_TASK_SCHEMA_VERSION: u32 = 1;
pub const AGENT_TASK_CHECKPOINT_SCHEMA_VERSION: u32 = 1;
pub const MAX_AGENT_TASKS: usize = 128;
pub const MAX_AGENT_TASK_KIND_BYTES: usize = 96;
pub const MAX_AGENT_TASK_STAGE_BYTES: usize = 96;
pub const MAX_AGENT_TASK_CHECKPOINT_BYTES: usize = 64 * 1024;
pub const MAX_AGENT_TASK_RESULT_BYTES: usize = 16 * 1024;
pub const MAX_AGENT_TASK_ERROR_BYTES: usize = 4 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTaskStatus {
    Queued,
    Running,
    CancelRequested,
    Paused,
    Interrupted,
    Completed,
    Cancelled,
    Failed,
}

impl AgentTaskStatus {
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskProgress {
    pub stage: String,
    pub completed_units: u64,
    pub total_units: Option<u64>,
}

/// Opaque state whose payload format is defined by the task kind and its version.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskCheckpoint {
    pub schema_version: u32,
    pub sequence: u64,
    pub session_revision: u64,
    pub payload: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskRecord {
    pub id: u64,
    pub kind: String,
    pub status: AgentTaskStatus,
    pub attempt: u32,
    pub progress: Option<AgentTaskProgress>,
    pub checkpoint: Option<AgentTaskCheckpoint>,
    pub result: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AgentTaskRegistrySnapshot {
    pub schema_version: u32,
    pub next_task_id: u64,
    pub tasks: Vec<AgentTaskRecord>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AgentTaskError {
    CapacityExceeded,
    InvalidTaskKind,
    InvalidProgress,
    InvalidCheckpoint,
    InvalidResult,
    InvalidError,
    MissingTask(u64),
    MissingCheckpoint(u64),
    InvalidTransition {
        task_id: u64,
        status: AgentTaskStatus,
        action: &'static str,
    },
    TaskIdExhausted,
    AttemptExhausted(u64),
    CheckpointSequenceExhausted(u64),
    UnsupportedSnapshotVersion(u32),
    InvalidSnapshot(String),
}

impl fmt::Display for AgentTaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapacityExceeded => write!(
                f,
                "agent task registry reached its {MAX_AGENT_TASKS}-task limit"
            ),
            Self::InvalidTaskKind => write!(
                f,
                "task kind must be non-empty and at most {MAX_AGENT_TASK_KIND_BYTES} bytes"
            ),
            Self::InvalidProgress => {
                f.write_str("task progress is invalid or regresses within the current stage")
            }
            Self::InvalidCheckpoint => write!(
                f,
                "checkpoint must be non-empty and at most {MAX_AGENT_TASK_CHECKPOINT_BYTES} bytes, with a non-regressing session revision"
            ),
            Self::InvalidResult => write!(
                f,
                "task result must be non-empty and at most {MAX_AGENT_TASK_RESULT_BYTES} bytes"
            ),
            Self::InvalidError => write!(
                f,
                "task error must be non-empty and at most {MAX_AGENT_TASK_ERROR_BYTES} bytes"
            ),
            Self::MissingTask(id) => write!(f, "agent task {id} does not exist"),
            Self::MissingCheckpoint(id) => {
                write!(f, "agent task {id} cannot pause without a checkpoint")
            }
            Self::InvalidTransition {
                task_id,
                status,
                action,
            } => write!(f, "cannot {action} task {task_id} while it is {status:?}"),
            Self::TaskIdExhausted => f.write_str("agent task identifier space is exhausted"),
            Self::AttemptExhausted(id) => write!(f, "attempt counter is exhausted for task {id}"),
            Self::CheckpointSequenceExhausted(id) => {
                write!(f, "checkpoint sequence is exhausted for task {id}")
            }
            Self::UnsupportedSnapshotVersion(version) => write!(
                f,
                "unsupported agent task snapshot schema version {version}"
            ),
            Self::InvalidSnapshot(message) => write!(f, "invalid agent task snapshot: {message}"),
        }
    }
}

impl std::error::Error for AgentTaskError {}

/// A session-local registry. Snapshot restoration marks process-local work as
/// interrupted; an executor must decide whether its checkpoint is safe to resume.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentTaskRegistry {
    next_task_id: u64,
    tasks: Vec<AgentTaskRecord>,
}

impl Default for AgentTaskRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentTaskRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            next_task_id: 1,
            tasks: Vec::new(),
        }
    }

    /// Registers a task without starting an executor.
    pub fn create_task(&mut self, kind: impl Into<String>) -> Result<u64, AgentTaskError> {
        let kind = kind.into();
        let kind = kind.trim();
        if kind.is_empty() || kind.len() > MAX_AGENT_TASK_KIND_BYTES {
            return Err(AgentTaskError::InvalidTaskKind);
        }
        if self.tasks.len() >= MAX_AGENT_TASKS {
            return Err(AgentTaskError::CapacityExceeded);
        }
        let id = self.next_task_id;
        let next = id.checked_add(1).ok_or(AgentTaskError::TaskIdExhausted)?;
        self.tasks.push(AgentTaskRecord {
            id,
            kind: kind.to_owned(),
            status: AgentTaskStatus::Queued,
            attempt: 0,
            progress: None,
            checkpoint: None,
            result: None,
            error: None,
        });
        self.next_task_id = next;
        Ok(id)
    }

    /// Starts queued work or resumes paused/interrupted work.
    pub fn start_task(&mut self, id: u64) -> Result<u32, AgentTaskError> {
        let task = self.task_mut(id)?;
        if !matches!(
            task.status,
            AgentTaskStatus::Queued | AgentTaskStatus::Paused | AgentTaskStatus::Interrupted
        ) {
            return Err(transition_error(id, task.status, "start"));
        }
        task.attempt = task
            .attempt
            .checked_add(1)
            .ok_or(AgentTaskError::AttemptExhausted(id))?;
        task.status = AgentTaskStatus::Running;
        task.result = None;
        task.error = None;
        Ok(task.attempt)
    }

    /// Progress cannot regress while the stage remains unchanged.
    pub fn report_progress(
        &mut self,
        id: u64,
        progress: AgentTaskProgress,
    ) -> Result<(), AgentTaskError> {
        let stage = progress.stage.trim();
        if stage.is_empty()
            || stage.len() > MAX_AGENT_TASK_STAGE_BYTES
            || progress
                .total_units
                .is_some_and(|total| progress.completed_units > total)
        {
            return Err(AgentTaskError::InvalidProgress);
        }
        let task = self.task_mut(id)?;
        require_status(id, task.status, "report progress", AgentTaskStatus::Running)?;
        if task.progress.as_ref().is_some_and(|previous| {
            previous.stage == stage && progress.completed_units < previous.completed_units
        }) {
            return Err(AgentTaskError::InvalidProgress);
        }
        task.progress = Some(AgentTaskProgress {
            stage: stage.to_owned(),
            completed_units: progress.completed_units,
            total_units: progress.total_units,
        });
        Ok(())
    }

    /// Stores an opaque checkpoint bounded to 64 KiB.
    pub fn save_checkpoint(
        &mut self,
        id: u64,
        session_revision: u64,
        payload: impl Into<String>,
    ) -> Result<u64, AgentTaskError> {
        let payload = payload.into();
        if payload.trim().is_empty() || payload.len() > MAX_AGENT_TASK_CHECKPOINT_BYTES {
            return Err(AgentTaskError::InvalidCheckpoint);
        }
        let task = self.task_mut(id)?;
        require_status(id, task.status, "checkpoint", AgentTaskStatus::Running)?;
        if task
            .checkpoint
            .as_ref()
            .is_some_and(|old| session_revision < old.session_revision)
        {
            return Err(AgentTaskError::InvalidCheckpoint);
        }
        let sequence = match &task.checkpoint {
            Some(old) => old
                .sequence
                .checked_add(1)
                .ok_or(AgentTaskError::CheckpointSequenceExhausted(id))?,
            None => 1,
        };
        task.checkpoint = Some(AgentTaskCheckpoint {
            schema_version: AGENT_TASK_CHECKPOINT_SCHEMA_VERSION,
            sequence,
            session_revision,
            payload,
        });
        Ok(sequence)
    }

    /// Running work receives a cancellation request and must acknowledge it at a safe point.
    pub fn request_cancel(&mut self, id: u64) -> Result<AgentTaskStatus, AgentTaskError> {
        let task = self.task_mut(id)?;
        match task.status {
            AgentTaskStatus::Queued | AgentTaskStatus::Paused | AgentTaskStatus::Interrupted => {
                task.status = AgentTaskStatus::Cancelled
            }
            AgentTaskStatus::Running => task.status = AgentTaskStatus::CancelRequested,
            AgentTaskStatus::CancelRequested => {}
            status => return Err(transition_error(id, status, "cancel")),
        }
        Ok(task.status)
    }

    pub fn acknowledge_cancellation(&mut self, id: u64) -> Result<(), AgentTaskError> {
        let task = self.task_mut(id)?;
        require_status(
            id,
            task.status,
            "acknowledge cancellation",
            AgentTaskStatus::CancelRequested,
        )?;
        task.status = AgentTaskStatus::Cancelled;
        Ok(())
    }

    /// Pausing requires a checkpoint, so the host never labels uncheckpointed work resumable.
    pub fn pause_task(&mut self, id: u64) -> Result<(), AgentTaskError> {
        let task = self.task_mut(id)?;
        require_status(id, task.status, "pause", AgentTaskStatus::Running)?;
        if task.checkpoint.is_none() {
            return Err(AgentTaskError::MissingCheckpoint(id));
        }
        task.status = AgentTaskStatus::Paused;
        Ok(())
    }

    pub fn complete_task(
        &mut self,
        id: u64,
        result: impl Into<String>,
    ) -> Result<(), AgentTaskError> {
        let result = result.into();
        if result.trim().is_empty() || result.len() > MAX_AGENT_TASK_RESULT_BYTES {
            return Err(AgentTaskError::InvalidResult);
        }
        let task = self.task_mut(id)?;
        require_status(id, task.status, "complete", AgentTaskStatus::Running)?;
        task.status = AgentTaskStatus::Completed;
        task.result = Some(result);
        task.error = None;
        Ok(())
    }

    pub fn fail_task(&mut self, id: u64, error: impl Into<String>) -> Result<(), AgentTaskError> {
        let error = error.into();
        if error.trim().is_empty() || error.len() > MAX_AGENT_TASK_ERROR_BYTES {
            return Err(AgentTaskError::InvalidError);
        }
        let task = self.task_mut(id)?;
        if task.status.is_terminal() {
            return Err(transition_error(id, task.status, "fail"));
        }
        task.status = AgentTaskStatus::Failed;
        task.error = Some(error);
        task.result = None;
        Ok(())
    }

    #[must_use]
    pub fn get(&self, id: u64) -> Option<&AgentTaskRecord> {
        self.tasks.iter().find(|task| task.id == id)
    }

    #[must_use]
    pub fn tasks(&self) -> &[AgentTaskRecord] {
        &self.tasks
    }

    #[must_use]
    pub fn snapshot(&self) -> AgentTaskRegistrySnapshot {
        AgentTaskRegistrySnapshot {
            schema_version: AGENT_TASK_SCHEMA_VERSION,
            next_task_id: self.next_task_id,
            tasks: self.tasks.clone(),
        }
    }

    /// Restores a host-persisted snapshot. Running and cancel-requested tasks become interrupted.
    pub fn from_snapshot(mut snapshot: AgentTaskRegistrySnapshot) -> Result<Self, AgentTaskError> {
        if snapshot.schema_version != AGENT_TASK_SCHEMA_VERSION {
            return Err(AgentTaskError::UnsupportedSnapshotVersion(
                snapshot.schema_version,
            ));
        }
        if snapshot.tasks.len() > MAX_AGENT_TASKS {
            return Err(AgentTaskError::InvalidSnapshot(
                "task count exceeds registry limit".to_owned(),
            ));
        }
        let mut ids = BTreeSet::new();
        let mut maximum_id = 0;
        for task in &mut snapshot.tasks {
            validate_record(task)?;
            if !ids.insert(task.id) {
                return Err(AgentTaskError::InvalidSnapshot(
                    "task identifiers must be unique".to_owned(),
                ));
            }
            maximum_id = maximum_id.max(task.id);
            if matches!(
                task.status,
                AgentTaskStatus::Running | AgentTaskStatus::CancelRequested
            ) {
                task.status = AgentTaskStatus::Interrupted;
            }
        }
        if snapshot.next_task_id == 0 || snapshot.next_task_id <= maximum_id {
            return Err(AgentTaskError::InvalidSnapshot(
                "next_task_id must exceed all stored task IDs".to_owned(),
            ));
        }
        Ok(Self {
            next_task_id: snapshot.next_task_id,
            tasks: snapshot.tasks,
        })
    }

    fn task_mut(&mut self, id: u64) -> Result<&mut AgentTaskRecord, AgentTaskError> {
        self.tasks
            .iter_mut()
            .find(|task| task.id == id)
            .ok_or(AgentTaskError::MissingTask(id))
    }
}

fn require_status(
    id: u64,
    actual: AgentTaskStatus,
    action: &'static str,
    expected: AgentTaskStatus,
) -> Result<(), AgentTaskError> {
    if actual == expected {
        Ok(())
    } else {
        Err(transition_error(id, actual, action))
    }
}

fn transition_error(id: u64, status: AgentTaskStatus, action: &'static str) -> AgentTaskError {
    AgentTaskError::InvalidTransition {
        task_id: id,
        status,
        action,
    }
}

fn validate_record(task: &AgentTaskRecord) -> Result<(), AgentTaskError> {
    if task.id == 0 || task.kind.trim().is_empty() || task.kind.len() > MAX_AGENT_TASK_KIND_BYTES {
        return Err(AgentTaskError::InvalidSnapshot(
            "task identity or kind is invalid".to_owned(),
        ));
    }
    if task.progress.as_ref().is_some_and(|p| {
        p.stage.trim().is_empty()
            || p.stage.len() > MAX_AGENT_TASK_STAGE_BYTES
            || p.total_units.is_some_and(|total| p.completed_units > total)
    }) {
        return Err(AgentTaskError::InvalidSnapshot(
            "task progress is invalid".to_owned(),
        ));
    }
    if task.checkpoint.as_ref().is_some_and(|c| {
        c.schema_version != AGENT_TASK_CHECKPOINT_SCHEMA_VERSION
            || c.sequence == 0
            || c.payload.trim().is_empty()
            || c.payload.len() > MAX_AGENT_TASK_CHECKPOINT_BYTES
    }) {
        return Err(AgentTaskError::InvalidSnapshot(
            "task checkpoint is invalid".to_owned(),
        ));
    }
    if task
        .result
        .as_ref()
        .is_some_and(|v| v.trim().is_empty() || v.len() > MAX_AGENT_TASK_RESULT_BYTES)
        || task
            .error
            .as_ref()
            .is_some_and(|v| v.trim().is_empty() || v.len() > MAX_AGENT_TASK_ERROR_BYTES)
        || (task.result.is_some() && task.error.is_some())
    {
        return Err(AgentTaskError::InvalidSnapshot(
            "task result or error is invalid".to_owned(),
        ));
    }
    if task.status == AgentTaskStatus::Paused && task.checkpoint.is_none()
        || task.status == AgentTaskStatus::Completed && task.result.is_none()
        || task.status == AgentTaskStatus::Failed && task.error.is_none()
        || task.status != AgentTaskStatus::Completed && task.result.is_some()
        || task.status != AgentTaskStatus::Failed && task.error.is_some()
        || matches!(
            task.status,
            AgentTaskStatus::Running
                | AgentTaskStatus::CancelRequested
                | AgentTaskStatus::Paused
                | AgentTaskStatus::Interrupted
                | AgentTaskStatus::Completed
                | AgentTaskStatus::Failed
        ) && task.attempt == 0
    {
        return Err(AgentTaskError::InvalidSnapshot(
            "task state is inconsistent with its fields".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(stage: &str, completed: u64, total: u64) -> AgentTaskProgress {
        AgentTaskProgress {
            stage: stage.to_owned(),
            completed_units: completed,
            total_units: Some(total),
        }
    }

    #[test]
    fn task_can_pause_at_checkpoint_restore_and_resume() {
        let mut registry = AgentTaskRegistry::new();
        let id = registry.create_task("geometry_build").expect("task");
        assert_eq!(registry.start_task(id).expect("start"), 1);
        registry
            .report_progress(id, progress("mesh_generation", 4, 10))
            .expect("progress");
        assert_eq!(
            registry
                .save_checkpoint(id, 3, r#"{"next_station":4}"#)
                .expect("checkpoint"),
            1
        );
        registry.pause_task(id).expect("pause");

        let encoded = serde_json::to_string(&registry.snapshot()).expect("encode");
        let decoded: AgentTaskRegistrySnapshot = serde_json::from_str(&encoded).expect("decode");
        let mut restored = AgentTaskRegistry::from_snapshot(decoded).expect("restore");
        assert_eq!(
            restored.get(id).expect("task").status,
            AgentTaskStatus::Paused
        );
        assert_eq!(restored.start_task(id).expect("resume"), 2);
        restored
            .complete_task(id, "generated 10 mesh stations")
            .expect("complete");
        assert_eq!(
            restored.get(id).expect("task").status,
            AgentTaskStatus::Completed
        );
    }

    #[test]
    fn process_restart_marks_running_task_interrupted_and_keeps_checkpoint() {
        let mut registry = AgentTaskRegistry::new();
        let id = registry.create_task("reconstruction").expect("task");
        registry.start_task(id).expect("start");
        registry
            .report_progress(id, progress("depth_estimation", 2, 5))
            .expect("progress");
        registry
            .save_checkpoint(id, 7, r#"{"frame":2}"#)
            .expect("checkpoint");

        let restored = AgentTaskRegistry::from_snapshot(registry.snapshot()).expect("restore");
        let task = restored.get(id).expect("interrupted task");
        assert_eq!(task.status, AgentTaskStatus::Interrupted);
        assert_eq!(task.progress, Some(progress("depth_estimation", 2, 5)));
        assert_eq!(
            task.checkpoint
                .as_ref()
                .expect("checkpoint")
                .session_revision,
            7
        );
    }

    #[test]
    fn cancellation_is_cooperative_for_running_work_and_immediate_before_start() {
        let mut registry = AgentTaskRegistry::new();
        let queued = registry.create_task("queued").expect("task");
        assert_eq!(
            registry.request_cancel(queued).expect("cancel"),
            AgentTaskStatus::Cancelled
        );

        let running = registry.create_task("running").expect("task");
        registry.start_task(running).expect("start");
        assert_eq!(
            registry.request_cancel(running).expect("request"),
            AgentTaskStatus::CancelRequested
        );
        assert!(
            registry
                .report_progress(running, progress("late", 1, 2))
                .is_err()
        );
        registry
            .acknowledge_cancellation(running)
            .expect("acknowledge");
        assert_eq!(
            registry.get(running).expect("task").status,
            AgentTaskStatus::Cancelled
        );

        let restored =
            AgentTaskRegistry::from_snapshot(registry.snapshot()).expect("restore cancelled tasks");
        assert_eq!(
            restored.get(queued).expect("queued cancellation").status,
            AgentTaskStatus::Cancelled
        );
    }

    #[test]
    fn progress_is_monotone_within_stage_and_pause_requires_checkpoint() {
        let mut registry = AgentTaskRegistry::new();
        let id = registry.create_task("mesh_build").expect("task");
        registry.start_task(id).expect("start");
        registry
            .report_progress(id, progress("triangulation", 5, 10))
            .expect("progress");
        assert_eq!(
            registry.report_progress(id, progress("triangulation", 4, 10)),
            Err(AgentTaskError::InvalidProgress)
        );
        assert_eq!(
            registry.pause_task(id),
            Err(AgentTaskError::MissingCheckpoint(id))
        );
        registry
            .report_progress(id, progress("validation", 0, 3))
            .expect("new stage");
    }

    #[test]
    fn snapshot_rejects_duplicate_ids_and_unknown_versions() {
        let mut registry = AgentTaskRegistry::new();
        let id = registry.create_task("mesh_build").expect("task");
        let mut snapshot = registry.snapshot();
        snapshot.tasks.push(snapshot.tasks[0].clone());
        assert!(matches!(
            AgentTaskRegistry::from_snapshot(snapshot),
            Err(AgentTaskError::InvalidSnapshot(_))
        ));

        let mut snapshot = registry.snapshot();
        snapshot.schema_version += 1;
        assert_eq!(
            AgentTaskRegistry::from_snapshot(snapshot),
            Err(AgentTaskError::UnsupportedSnapshotVersion(
                AGENT_TASK_SCHEMA_VERSION + 1
            ))
        );
        assert_eq!(
            registry.get(id).expect("task").status,
            AgentTaskStatus::Queued
        );
    }
}
