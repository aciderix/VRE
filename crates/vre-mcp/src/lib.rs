//! MCP stdio adapter for the VRE agent domain service.
//!
//! This crate deliberately keeps project and geometry rules in vre-agent.
//! MCP handlers only validate the versioned transport document and delegate
//! to the same AgentSession used by the CLI and future SDK adapters.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    thread,
};

use rmcp::{
    ErrorData as McpError, RoleServer, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{
        CallToolResult, ContentBlock, Implementation, ListResourceTemplatesResult,
        ListResourcesResult, PaginatedRequestParams, ReadResourceRequestParams,
        ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, ResourceTemplate,
        ServerCapabilities, ServerConfig,
    },
    schemars::JsonSchema,
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vre_agent::tasks::MAX_AGENT_TASK_CHECKPOINT_BYTES;
use vre_agent::{
    AgentOperationDocument, AgentOperationPlan, AgentOperationReceipt, AgentSession,
    AgentTaskProgress, AgentTaskRecord, AgentTaskStatus, AgentUndoReceipt, inspect_project,
    summarize_project,
};
use vre_project::ProjectStore;

const PROJECT_SUMMARY_URI: &str = "vre://project/summary";
const PROJECT_INSPECTION_URI: &str = "vre://project/inspection";
const OPERATION_SCHEMA_URI: &str = "vre://schemas/agent-operation-v1";
const SCENE_URI_PREFIX: &str = "vre://scenes/";
const NODE_URI_PREFIX: &str = "vre://nodes/";
const TASKS_URI: &str = "vre://tasks";
const TASK_URI_PREFIX: &str = "vre://tasks/";
const MAX_MCP_RESOURCE_BYTES: usize = 1_000_000;
pub const MAX_OPERATION_BATCH_OPERATIONS: usize = 16;
pub const MAX_OPERATION_BATCH_BYTES: usize = 32 * 1024;
const MAX_CONCURRENT_OPERATION_BATCHES: usize = 2;

/// Parameters for operations. The nested document follows the VRE
/// agent-operation-v1 JSON Schema published in the repository.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct OperationParams {
    /// Complete versioned VRE operation document.
    pub document: Value,
}

/// Bounded list of operation documents to execute sequentially in a background task.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct OperationBatchParams {
    /// One to sixteen schema-versioned VRE operation documents.
    pub operations: Vec<Value>,
}

/// Stable ID used to inspect or cancel one task.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct TaskIdParams {
    pub task_id: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct OperationBatchStarted {
    pub task_id: u64,
    pub status: AgentTaskStatus,
    pub operation_count: usize,
    pub starting_revision: u64,
}

#[derive(Clone, Debug, Serialize)]
struct OperationBatchCheckpoint {
    schema_version: u32,
    next_operation_index: usize,
    total_operations: usize,
    receipts: Vec<AgentOperationReceipt>,
}

#[derive(Clone, Debug, Serialize)]
struct OperationBatchResult {
    schema_version: u32,
    total_operations: usize,
    completed_operations: usize,
    starting_revision: u64,
    final_revision: u64,
    receipts: Vec<AgentOperationReceipt>,
}

#[derive(Clone, Debug, Serialize)]
struct TaskSummary {
    id: u64,
    kind: String,
    status: AgentTaskStatus,
    attempt: u32,
    progress: Option<AgentTaskProgress>,
    checkpoint_sequence: Option<u64>,
    has_result: bool,
    has_error: bool,
}

impl From<&AgentTaskRecord> for TaskSummary {
    fn from(task: &AgentTaskRecord) -> Self {
        Self {
            id: task.id,
            kind: task.kind.clone(),
            status: task.status,
            attempt: task.attempt,
            progress: task.progress.clone(),
            checkpoint_sequence: task.checkpoint.as_ref().map(|value| value.sequence),
            has_result: task.result.is_some(),
            has_error: task.error.is_some(),
        }
    }
}

/// The revision expected by an explicit project save.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SaveProjectParams {
    /// Must match the current in-memory session revision. Prevents stale saves.
    pub expected_revision: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SessionStatus {
    pub project_id: u64,
    pub project_name: String,
    pub revision: u64,
    pub saved_revision: u64,
    pub undo_depth: usize,
    pub redo_depth: usize,
    pub has_unsaved_changes: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SaveProjectReceipt {
    pub saved_revision: u64,
    pub saved_to: String,
    pub summary: String,
}

#[derive(Debug)]
struct SessionState {
    session: AgentSession,
    saved_revision: u64,
}

/// MCP server bound to one explicitly selected native VRE project.
///
/// Mutations remain in memory until save_project is called. The loaded
/// project's path is the only save target; tools cannot choose arbitrary paths.
#[derive(Clone, Debug)]
pub struct VreMcpServer {
    state: Arc<Mutex<SessionState>>,
    project_path: Arc<PathBuf>,
}

impl VreMcpServer {
    /// Opens and validates a native project for this MCP process.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        let project_path = path.as_ref().to_path_buf();
        let project = ProjectStore::load(&project_path)
            .map_err(|error| format!("cannot open VRE project: {error}"))?;
        let session = AgentSession::new(project)
            .map_err(|error| format!("cannot start VRE agent session: {error}"))?;
        Ok(Self::from_session(session, project_path))
    }

    /// Creates a server around an existing validated agent session.
    pub fn from_session(session: AgentSession, project_path: impl Into<PathBuf>) -> Self {
        Self {
            state: Arc::new(Mutex::new(SessionState {
                session,
                saved_revision: 0,
            })),
            project_path: Arc::new(project_path.into()),
        }
    }

    fn lock_state(&self) -> Result<MutexGuard<'_, SessionState>, String> {
        self.state
            .lock()
            .map_err(|_| "VRE session lock was poisoned".to_owned())
    }

    fn status_snapshot(state: &SessionState) -> SessionStatus {
        let project = state.session.project();
        let revision = state.session.revision();
        SessionStatus {
            project_id: project.id().get(),
            project_name: project.name().to_owned(),
            revision,
            saved_revision: state.saved_revision,
            undo_depth: state.session.undo_depth(),
            redo_depth: state.session.redo_depth(),
            has_unsaved_changes: revision != state.saved_revision,
        }
    }

    fn parse_document(document: Value) -> Result<AgentOperationDocument, String> {
        let document: AgentOperationDocument = serde_json::from_value(document)
            .map_err(|error| format!("invalid VRE operation document: {error}"))?;
        document
            .validate_schema()
            .map_err(|error| format!("unsupported VRE operation document: {error}"))?;
        Ok(document)
    }

    fn preview_document(&self, document: Value) -> Result<AgentOperationPlan, String> {
        let document = Self::parse_document(document)?;
        let state = self.lock_state()?;
        state
            .session
            .preview(&document.request)
            .map_err(|error| error.to_string())
    }

    fn apply_document(&self, document: Value) -> Result<AgentOperationReceipt, String> {
        let document = Self::parse_document(document)?;
        let mut state = self.lock_state()?;
        state
            .session
            .apply(document.request)
            .map_err(|error| error.to_string())
    }

    fn undo(&self) -> Result<AgentUndoReceipt, String> {
        self.lock_state()?
            .session
            .undo_last()
            .map_err(|error| error.to_string())
    }

    fn redo(&self) -> Result<AgentOperationReceipt, String> {
        self.lock_state()?
            .session
            .redo_last()
            .map_err(|error| error.to_string())
    }

    fn save_if_revision(&self, expected_revision: u64) -> Result<SaveProjectReceipt, String> {
        let mut state = self.lock_state()?;
        let actual_revision = state.session.revision();
        if expected_revision != actual_revision {
            return Err(format!(
                "save rejected: expected revision {expected_revision}, current revision is {actual_revision}"
            ));
        }

        ProjectStore::save(&*self.project_path, state.session.project())
            .map_err(|error| format!("cannot save VRE project: {error}"))?;
        state.saved_revision = actual_revision;

        Ok(SaveProjectReceipt {
            saved_revision: actual_revision,
            saved_to: self.project_path.display().to_string(),
            summary: state.session.project().summary(),
        })
    }

    fn queue_operation_batch(
        &self,
        raw_documents: Vec<Value>,
    ) -> Result<OperationBatchStarted, String> {
        if raw_documents.is_empty() || raw_documents.len() > MAX_OPERATION_BATCH_OPERATIONS {
            return Err(format!(
                "operation batch must contain between 1 and {MAX_OPERATION_BATCH_OPERATIONS} operations"
            ));
        }

        let documents = raw_documents
            .into_iter()
            .map(Self::parse_document)
            .collect::<Result<Vec<_>, _>>()?;
        let encoded_input = serde_json::to_vec(&documents)
            .map_err(|error| format!("cannot encode operation batch: {error}"))?;
        if encoded_input.len() > MAX_OPERATION_BATCH_BYTES {
            return Err(format!(
                "operation batch is {} bytes; the limit is {MAX_OPERATION_BATCH_BYTES}",
                encoded_input.len()
            ));
        }

        let (task_id, starting_revision) = {
            let mut state = self.lock_state()?;
            let active_batches = state
                .session
                .task_registry()
                .tasks()
                .iter()
                .filter(|task| {
                    task.kind == "operation_batch"
                        && matches!(
                            task.status,
                            AgentTaskStatus::Running | AgentTaskStatus::CancelRequested
                        )
                })
                .count();
            if active_batches >= MAX_CONCURRENT_OPERATION_BATCHES {
                return Err(format!(
                    "at most {MAX_CONCURRENT_OPERATION_BATCHES} operation batches may run concurrently"
                ));
            }

            let registry = state.session.task_registry_mut();
            let task_id = registry
                .create_task("operation_batch")
                .map_err(|error| error.to_string())?;
            registry
                .start_task(task_id)
                .map_err(|error| error.to_string())?;
            (task_id, state.session.revision())
        };

        let shared_state = Arc::clone(&self.state);
        let operation_count = documents.len();
        let spawn_result = thread::Builder::new()
            .name(format!("vre-operation-batch-{task_id}"))
            .spawn(move || {
                Self::run_operation_batch(shared_state, task_id, documents, starting_revision);
            });

        if let Err(error) = spawn_result {
            if let Ok(mut state) = self.state.lock() {
                let _ = state
                    .session
                    .task_registry_mut()
                    .fail_task(task_id, format!("could not start batch worker: {error}"));
            }
            return Err(format!("could not start operation batch worker: {error}"));
        }

        Ok(OperationBatchStarted {
            task_id,
            status: AgentTaskStatus::Running,
            operation_count,
            starting_revision,
        })
    }

    fn run_operation_batch(
        shared_state: Arc<Mutex<SessionState>>,
        task_id: u64,
        documents: Vec<AgentOperationDocument>,
        starting_revision: u64,
    ) {
        let total_operations = documents.len();
        let mut receipts = Vec::with_capacity(total_operations);
        let mut expected_revision = starting_revision;

        for (index, document) in documents.into_iter().enumerate() {
            let mut state = match shared_state.lock() {
                Ok(state) => state,
                Err(_) => return,
            };

            let Some(task) = state.session.task_registry().get(task_id) else {
                return;
            };
            match task.status {
                AgentTaskStatus::CancelRequested => {
                    let _ = state
                        .session
                        .task_registry_mut()
                        .acknowledge_cancellation(task_id);
                    return;
                }
                AgentTaskStatus::Running => {}
                _ => return,
            }

            let actual_revision = state.session.revision();
            if actual_revision != expected_revision {
                let message = format!(
                    "batch stopped before operation {}: session revision changed from expected {} to {}",
                    index + 1,
                    expected_revision,
                    actual_revision
                );
                let _ = state
                    .session
                    .task_registry_mut()
                    .fail_task(task_id, message);
                return;
            }

            match state.session.apply(document.request) {
                Ok(receipt) => {
                    expected_revision = receipt.revision_after;
                    receipts.push(receipt);
                }
                Err(error) => {
                    let message = format!(
                        "operation {} of {} failed after {} successful operation(s): {}",
                        index + 1,
                        total_operations,
                        receipts.len(),
                        error
                    );
                    let _ = state
                        .session
                        .task_registry_mut()
                        .fail_task(task_id, message);
                    return;
                }
            }

            let checkpoint = OperationBatchCheckpoint {
                schema_version: 1,
                next_operation_index: index + 1,
                total_operations,
                receipts: receipts.clone(),
            };
            let checkpoint_payload = match serde_json::to_string(&checkpoint) {
                Ok(payload) if payload.len() <= MAX_AGENT_TASK_CHECKPOINT_BYTES => payload,
                Ok(_) => {
                    let _ = state.session.task_registry_mut().fail_task(
                        task_id,
                        "operation batch checkpoint exceeded the configured size limit",
                    );
                    return;
                }
                Err(error) => {
                    let _ = state.session.task_registry_mut().fail_task(
                        task_id,
                        format!("could not encode operation batch checkpoint: {error}"),
                    );
                    return;
                }
            };

            let registry = state.session.task_registry_mut();
            if let Err(error) =
                registry.save_checkpoint(task_id, expected_revision, checkpoint_payload)
            {
                let _ = registry.fail_task(
                    task_id,
                    format!("could not record operation batch checkpoint: {error}"),
                );
                return;
            }
            if let Err(error) = registry.report_progress(
                task_id,
                AgentTaskProgress {
                    stage: "applying_operations".to_owned(),
                    completed_units: (index + 1) as u64,
                    total_units: Some(total_operations as u64),
                },
            ) {
                let _ = registry.fail_task(
                    task_id,
                    format!("could not report operation batch progress: {error}"),
                );
                return;
            }

            if index + 1 == total_operations {
                let result = OperationBatchResult {
                    schema_version: 1,
                    total_operations,
                    completed_operations: receipts.len(),
                    starting_revision,
                    final_revision: expected_revision,
                    receipts: receipts.clone(),
                };
                match serde_json::to_string(&result) {
                    Ok(result) => {
                        if let Err(error) = registry.complete_task(task_id, result) {
                            let _ = registry.fail_task(
                                task_id,
                                format!("could not complete operation batch: {error}"),
                            );
                        }
                    }
                    Err(error) => {
                        let _ = registry.fail_task(
                            task_id,
                            format!("could not encode operation batch result: {error}"),
                        );
                    }
                }
            }
        }
    }

    fn task_record(&self, task_id: u64) -> Result<AgentTaskRecord, String> {
        let state = self.lock_state()?;
        state
            .session
            .task_registry()
            .get(task_id)
            .cloned()
            .ok_or_else(|| format!("agent task {task_id} does not exist"))
    }

    fn task_summaries(&self) -> Result<Vec<TaskSummary>, String> {
        let state = self.lock_state()?;
        Ok(state
            .session
            .task_registry()
            .tasks()
            .iter()
            .map(TaskSummary::from)
            .collect())
    }

    fn request_task_cancellation(&self, task_id: u64) -> Result<AgentTaskStatus, String> {
        self.lock_state()?
            .session
            .task_registry_mut()
            .request_cancel(task_id)
            .map_err(|error| error.to_string())
    }

    fn encode_resource<T: Serialize>(uri: &str, value: &T) -> Result<String, McpError> {
        let serialized = serde_json::to_string_pretty(value)
            .map_err(|error| McpError::internal_error(error.to_string(), None))?;
        if serialized.len() > MAX_MCP_RESOURCE_BYTES {
            return Err(McpError::internal_error(
                format!(
                    "resource {uri} is {} bytes; the MCP resource limit is {MAX_MCP_RESOURCE_BYTES} bytes. Read a more specific scene or node resource instead.",
                    serialized.len()
                ),
                None,
            ));
        }
        Ok(serialized)
    }

    fn resource_templates() -> Vec<ResourceTemplate> {
        vec![
            ResourceTemplate::new("vre://scenes/{scene_id}", "vre-scene-inspection")
                .with_title("VRE scene inspection")
                .with_description("Read one scene by its stable numeric scene ID. The response includes scene counts and semantic nodes with world transforms and geometry metrics.")
                .with_mime_type("application/json"),
            ResourceTemplate::new("vre://nodes/{node_id}", "vre-node-inspection")
                .with_title("VRE node inspection")
                .with_description("Read one asset or component by its stable project-wide numeric node ID. The response includes its scene, parent, transforms, bounds, and geometry metrics.")
                .with_mime_type("application/json"),
            ResourceTemplate::new("vre://tasks/{task_id}", "vre-task-status")
                .with_title("VRE task status")
                .with_description("Read one task by its stable session-local task ID, including progress, last checkpoint, result, or error.")
                .with_mime_type("application/json"),
        ]
    }

    fn parse_resource_id(uri: &str, prefix: &str) -> Option<u64> {
        let suffix = uri.strip_prefix(prefix)?;
        if suffix.is_empty() || suffix.contains('/') {
            return None;
        }
        suffix.parse::<u64>().ok().filter(|value| *value > 0)
    }

    fn read_resource_text(&self, uri: &str) -> Result<String, McpError> {
        if uri == OPERATION_SCHEMA_URI {
            let schema = include_str!("../../../schemas/agent-operation-v1.schema.json");
            if schema.len() > MAX_MCP_RESOURCE_BYTES {
                return Err(McpError::internal_error(
                    "the operation schema exceeds the configured MCP resource limit",
                    None,
                ));
            }
            return Ok(schema.to_owned());
        }

        let state = self
            .lock_state()
            .map_err(|error| McpError::internal_error(error, None))?;
        let project = state.session.project();
        let status = Self::status_snapshot(&state);

        if uri == TASKS_URI {
            let tasks = state
                .session
                .task_registry()
                .tasks()
                .iter()
                .map(TaskSummary::from)
                .collect::<Vec<_>>();
            return Self::encode_resource(
                uri,
                &json!({
                    "format": "vre.task_list",
                    "schema_version": 1,
                    "tasks": tasks,
                }),
            );
        }

        if let Some(task_id) = Self::parse_resource_id(uri, TASK_URI_PREFIX) {
            let Some(task) = state.session.task_registry().get(task_id) else {
                return Err(McpError::resource_not_found(
                    "VRE task resource was not found",
                    Some(json!({ "uri": uri, "task_id": task_id })),
                ));
            };
            return Self::encode_resource(
                uri,
                &json!({
                    "format": "vre.task",
                    "schema_version": 1,
                    "task": task,
                }),
            );
        }

        if uri == PROJECT_SUMMARY_URI {
            let overview = summarize_project(project)
                .map_err(|error| McpError::internal_error(error.to_string(), None))?;
            return Self::encode_resource(
                uri,
                &json!({
                    "format": "vre.project_summary",
                    "schema_version": 1,
                    "project": overview.project,
                    "session": status,
                    "totals": overview.totals,
                    "scenes": overview.scenes,
                }),
            );
        }

        if uri == PROJECT_INSPECTION_URI {
            let inspection = inspect_project(project)
                .map_err(|error| McpError::internal_error(error.to_string(), None))?;
            return Self::encode_resource(
                uri,
                &json!({
                    "format": "vre.project_inspection",
                    "schema_version": 1,
                    "revision": state.session.revision(),
                    "inspection": inspection,
                }),
            );
        }

        if let Some(scene_id) = Self::parse_resource_id(uri, SCENE_URI_PREFIX) {
            let Some(scene) = state
                .session
                .inspect_scene(scene_id)
                .map_err(|error| McpError::internal_error(error.to_string(), None))?
            else {
                return Err(McpError::resource_not_found(
                    "VRE scene resource was not found",
                    Some(json!({ "uri": uri, "scene_id": scene_id })),
                ));
            };
            return Self::encode_resource(
                uri,
                &json!({
                    "format": "vre.scene_inspection",
                    "schema_version": 1,
                    "project_id": project.id().get(),
                    "revision": state.session.revision(),
                    "scene": scene,
                }),
            );
        }

        if let Some(node_id) = Self::parse_resource_id(uri, NODE_URI_PREFIX) {
            let Some((scene_id, node)) = state
                .session
                .inspect_node(node_id)
                .map_err(|error| McpError::internal_error(error.to_string(), None))?
            else {
                return Err(McpError::resource_not_found(
                    "VRE node resource was not found",
                    Some(json!({ "uri": uri, "node_id": node_id })),
                ));
            };
            return Self::encode_resource(
                uri,
                &json!({
                    "format": "vre.node_inspection",
                    "schema_version": 1,
                    "project_id": project.id().get(),
                    "scene_id": scene_id,
                    "revision": state.session.revision(),
                    "node": node,
                }),
            );
        }

        Err(McpError::resource_not_found(
            "VRE resource URI is not recognized",
            Some(json!({ "uri": uri })),
        ))
    }

    fn json_result<T: Serialize>(value: &T) -> CallToolResult {
        match serde_json::to_string_pretty(value) {
            Ok(serialized) => CallToolResult::success(vec![ContentBlock::text(serialized)]),
            Err(error) => Self::error_result(format!("cannot encode VRE tool result: {error}")),
        }
    }

    fn error_result(message: impl Into<String>) -> CallToolResult {
        CallToolResult::error(vec![ContentBlock::text(message.into())])
    }
}

#[tool_router]
impl VreMcpServer {
    #[tool(
        description = "Inspect the loaded VRE project. Returns a versioned, bounded semantic report with scene hierarchy, stable IDs, transforms, bounds, and mesh metrics. Does not modify the project."
    )]
    fn get_project_inspection(&self) -> CallToolResult {
        let state = match self.lock_state() {
            Ok(state) => state,
            Err(error) => return Self::error_result(error),
        };
        match inspect_project(state.session.project()) {
            Ok(report) => Self::json_result(&report),
            Err(error) => Self::error_result(error.to_string()),
        }
    }

    #[tool(
        description = "Return the authoritative versioned JSON Schema for all supported VRE agent operations. Read this before constructing a document for preview_operation or apply_operation."
    )]
    fn get_operation_schema(&self) -> CallToolResult {
        CallToolResult::success(vec![ContentBlock::text(include_str!(
            "../../../schemas/agent-operation-v1.schema.json"
        ))])
    }

    #[tool(
        description = "Return the current VRE session revision, saved revision, undo and redo depth, and whether edits are unsaved."
    )]
    fn get_session_status(&self) -> CallToolResult {
        let state = match self.lock_state() {
            Ok(state) => state,
            Err(error) => return Self::error_result(error),
        };
        Self::json_result(&Self::status_snapshot(&state))
    }

    #[tool(
        description = "Validate and preview one semantic operation without changing the project or consuming an entity ID. Pass the complete schema-versioned document in the document parameter; see schemas/agent-operation-v1.schema.json. Preview reports expected effects and geometry metrics."
    )]
    fn preview_operation(&self, Parameters(args): Parameters<OperationParams>) -> CallToolResult {
        match self.preview_document(args.document) {
            Ok(plan) => Self::json_result(&plan),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "Apply one validated semantic operation to the in-memory VRE session. The change receives stable IDs and an undo record, but is not written to disk until save_project is called."
    )]
    fn apply_operation(&self, Parameters(args): Parameters<OperationParams>) -> CallToolResult {
        match self.apply_document(args.document) {
            Ok(receipt) => Self::json_result(&receipt),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "Undo the most recently applied operation in this live MCP session. Undo advances the session revision; call save_project to persist the reverted state."
    )]
    fn undo_last_operation(&self) -> CallToolResult {
        match self.undo() {
            Ok(receipt) => Self::json_result(&receipt),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "Redo the most recently undone operation in this live MCP session. Redo preserves the original created node ID; call save_project to persist the result."
    )]
    fn redo_last_operation(&self) -> CallToolResult {
        match self.redo() {
            Ok(receipt) => Self::json_result(&receipt),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "Persist the current session to the exact project file selected when this MCP process was launched. This explicitly overwrites that project using VRE's validated atomic save. expected_revision must equal the current session revision."
    )]
    fn save_project(&self, Parameters(args): Parameters<SaveProjectParams>) -> CallToolResult {
        match self.save_if_revision(args.expected_revision) {
            Ok(receipt) => Self::json_result(&receipt),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "Start a background task that applies 1 to 16 semantic operation documents sequentially. Every document is schema-validated before the task is created. Returns a task ID immediately; use get_task_status, list_tasks, cancel_task, or vre://tasks/{task_id} to follow it. Successful operations are committed individually; if a later operation fails or cancellation is requested, prior successes remain in the session and are listed in the last checkpoint. The batch stops if another edit changes the session revision between operations."
    )]
    fn start_operation_batch(
        &self,
        Parameters(args): Parameters<OperationBatchParams>,
    ) -> CallToolResult {
        match self.queue_operation_batch(args.operations) {
            Ok(receipt) => Self::json_result(&receipt),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "Return the complete task record for a session-local task ID, including status, attempt, progress, checkpoint, result, and error."
    )]
    fn get_task_status(&self, Parameters(args): Parameters<TaskIdParams>) -> CallToolResult {
        match self.task_record(args.task_id) {
            Ok(task) => Self::json_result(&task),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "List compact summaries of all retained tasks in the current VRE session. Checkpoints and result payloads are omitted; use get_task_status or vre://tasks/{task_id} for one full record."
    )]
    fn list_tasks(&self) -> CallToolResult {
        match self.task_summaries() {
            Ok(tasks) => Self::json_result(&tasks),
            Err(error) => Self::error_result(error),
        }
    }

    #[tool(
        description = "Request cooperative cancellation of a task. A running operation is allowed to reach its next safe operation boundary; already committed operations are not rolled back. Queued or paused tasks are cancelled immediately."
    )]
    fn cancel_task(&self, Parameters(args): Parameters<TaskIdParams>) -> CallToolResult {
        match self.request_task_cancellation(args.task_id) {
            Ok(status) => Self::json_result(&json!({
                "task_id": args.task_id,
                "status": status,
            })),
            Err(error) => Self::error_result(error),
        }
    }
}

#[tool_handler(
    name = "VRE",
    version = "0.1.0",
    instructions = "VRE is an AI-native 3D authoring and reconstruction environment. Inspect compact project resources first, read scene or node resources for focused context, preview semantic operations before applying them, and call save_project explicitly to persist changes. All distances are in meters."
)]
impl ServerHandler for VreMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new("VRE", "0.1.0"))
        .with_instructions(
            "VRE exposes a bounded native 3D project context through resources and semantic edits through tools. Start with vre://project/summary. Use vre://project/inspection for the complete report, vre://scenes/{scene_id} for scene detail, vre://nodes/{node_id} for one semantic node, and vre://tasks/{task_id} for task state. Preview individual operations before applying; use start_operation_batch for bounded background batches, inspect their task IDs, and explicitly save revisions.",
        )
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult {
            resources: vec![
                Resource::new(PROJECT_SUMMARY_URI, "vre-project-summary")
                    .with_title("VRE project summary")
                    .with_description("Compact project identity, scene counts, geometry totals, and current session revision.")
                    .with_mime_type("application/json"),
                Resource::new(PROJECT_INSPECTION_URI, "vre-project-inspection")
                    .with_title("VRE project inspection")
                    .with_description("Complete versioned semantic inspection report. Use scene and node resources for more focused context.")
                    .with_mime_type("application/json"),
                Resource::new(OPERATION_SCHEMA_URI, "vre-agent-operation-schema")
                    .with_title("VRE agent operation schema")
                    .with_description("Authoritative JSON Schema for preview_operation, apply_operation, and operation batch documents.")
                    .with_mime_type("application/schema+json"),
                Resource::new(TASKS_URI, "vre-task-list")
                    .with_title("VRE task list")
                    .with_description("Compact summaries of all tasks retained in the current VRE agent session.")
                    .with_mime_type("application/json"),
            ],
            ..Default::default()
        })
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let uri = request.uri;
        let content = self.read_resource_text(&uri)?;
        let mime_type = if uri == OPERATION_SCHEMA_URI {
            "application/schema+json"
        } else {
            "application/json"
        };
        Ok(ReadResourceResult::new(vec![
            ResourceContents::text(content, uri).with_mime_type(mime_type),
        ])
        .into())
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        Ok(ListResourceTemplatesResult {
            resource_templates: Self::resource_templates(),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    use vre_agent::AgentOperationRequest;
    use vre_agent::operations::AGENT_OPERATION_SCHEMA_VERSION;
    use vre_core::{EntityId, Transform};
    use vre_project::Project;
    use vre_scene::Scene;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero test ID")
    }

    fn fixture_server() -> VreMcpServer {
        let mut project = Project::new(id(1), "VRE MCP test").expect("project");
        project.add_scene(Scene::new(id(2))).expect("scene");
        let session = AgentSession::new(project).expect("session");
        VreMcpServer::from_session(session, temp_path())
    }

    fn temp_path() -> PathBuf {
        let number = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("vre-mcp-test-{}-{number}.vre", std::process::id()))
    }

    fn create_asset_document() -> Value {
        create_asset_document_named("test asset")
    }

    fn create_asset_document_named(name: &str) -> Value {
        serde_json::to_value(AgentOperationDocument {
            schema_version: AGENT_OPERATION_SCHEMA_VERSION,
            request: AgentOperationRequest::CreateAsset {
                scene_id: 2,
                name: name.to_owned(),
                transform: Transform::IDENTITY,
            },
        })
        .expect("serialize operation document")
    }

    fn wait_for_task_terminal(server: &VreMcpServer, task_id: u64) -> AgentTaskRecord {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let task = server.task_record(task_id).expect("task record");
            if task.status.is_terminal() {
                return task;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "task {task_id} did not reach a terminal state"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn create_started_test_task(server: &VreMcpServer) -> u64 {
        let mut state = server.lock_state().expect("state");
        let registry = state.session.task_registry_mut();
        let task_id = registry.create_task("operation_batch").expect("task");
        registry.start_task(task_id).expect("start task");
        task_id
    }

    #[test]
    fn preview_is_read_only_and_apply_advances_revision() {
        let server = fixture_server();
        let document = create_asset_document();

        let plan = server.preview_document(document.clone()).expect("preview");
        assert_eq!(plan.revision, 0);
        assert_eq!(server.lock_state().expect("state").session.revision(), 0);

        let receipt = server.apply_document(document).expect("apply");
        assert_eq!(receipt.revision_before, 0);
        assert_eq!(receipt.revision_after, 1);
        assert_eq!(server.lock_state().expect("state").session.revision(), 1);
    }

    #[test]
    fn save_rejects_stale_revision_and_marks_successful_save_clean() {
        let server = fixture_server();
        let path = server.project_path.as_ref().clone();
        server
            .apply_document(create_asset_document())
            .expect("apply");

        assert!(server.save_if_revision(0).is_err());
        let receipt = server.save_if_revision(1).expect("save");
        assert_eq!(receipt.saved_revision, 1);

        let status = VreMcpServer::status_snapshot(&server.lock_state().expect("state"));
        assert!(!status.has_unsaved_changes);
        let saved = ProjectStore::load(&path).expect("load saved project");
        assert_eq!(saved.scenes()[0].asset_count(), 1);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn resource_summary_reports_stable_project_and_session_identity() {
        let server = fixture_server();
        let content = server
            .read_resource_text(PROJECT_SUMMARY_URI)
            .expect("project summary");
        let value: Value = serde_json::from_str(&content).expect("summary JSON");

        assert_eq!(value["format"], "vre.project_summary");
        assert_eq!(value["project"]["id"], 1);
        assert_eq!(value["project"]["scene_count"], 1);
        assert_eq!(value["session"]["revision"], 0);
        assert_eq!(value["totals"]["node_count"], 0);
    }

    #[test]
    fn scene_and_node_resource_templates_resolve_stable_ids() {
        let mut project = Project::new(id(1), "VRE resource fixture").expect("project");
        let mut scene = Scene::new(id(2));
        scene
            .add_asset(id(3), "test asset", Transform::IDENTITY)
            .expect("asset");
        project.add_scene(scene).expect("scene");
        let server =
            VreMcpServer::from_session(AgentSession::new(project).expect("session"), temp_path());

        let scene_content = server
            .read_resource_text("vre://scenes/2")
            .expect("scene resource");
        let scene_value: Value = serde_json::from_str(&scene_content).expect("scene JSON");
        assert_eq!(scene_value["format"], "vre.scene_inspection");
        assert_eq!(scene_value["scene"]["id"], 2);
        assert_eq!(scene_value["scene"]["nodes"][0]["id"], 3);

        let node_content = server
            .read_resource_text("vre://nodes/3")
            .expect("node resource");
        let node_value: Value = serde_json::from_str(&node_content).expect("node JSON");
        assert_eq!(node_value["format"], "vre.node_inspection");
        assert_eq!(node_value["scene_id"], 2);
        assert_eq!(node_value["node"]["id"], 3);
    }

    #[test]
    fn full_project_resource_uses_its_own_versioned_envelope() {
        let server = fixture_server();
        let content = server
            .read_resource_text(PROJECT_INSPECTION_URI)
            .expect("project inspection");
        let value: Value = serde_json::from_str(&content).expect("inspection JSON");

        assert_eq!(value["format"], "vre.project_inspection");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["inspection"]["schema_version"], 1);
        assert_eq!(value["revision"], 0);
    }

    #[test]
    fn operation_schema_is_available_as_a_json_resource() {
        let server = fixture_server();
        let content = server
            .read_resource_text(OPERATION_SCHEMA_URI)
            .expect("operation schema");
        let schema: Value = serde_json::from_str(&content).expect("schema JSON");

        assert_eq!(schema["title"], "VRE Agent Operation Request v1");
        assert_eq!(schema["type"], "object");
    }

    #[test]
    fn serialized_resource_payloads_are_bounded() {
        let oversized = "x".repeat(MAX_MCP_RESOURCE_BYTES + 1);
        assert!(VreMcpServer::encode_resource("vre://test/oversized", &oversized).is_err());
    }

    #[test]
    fn unknown_and_non_numeric_resource_uris_are_rejected() {
        let server = fixture_server();
        assert!(
            server
                .read_resource_text("vre://scenes/not-a-number")
                .is_err()
        );
        assert!(server.read_resource_text("vre://scenes/999").is_err());
        assert!(server.read_resource_text("vre://unknown/resource").is_err());
    }

    #[test]
    fn resource_templates_are_stable_and_cover_scenes_and_nodes() {
        let templates = VreMcpServer::resource_templates();
        let uris = templates
            .iter()
            .map(|template| template.uri_template.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            uris,
            vec![
                "vre://scenes/{scene_id}",
                "vre://nodes/{node_id}",
                "vre://tasks/{task_id}"
            ]
        );
    }

    #[test]
    fn operation_batch_runs_in_background_and_publishes_task_result() {
        let server = fixture_server();
        let started = server
            .queue_operation_batch(vec![
                create_asset_document_named("first"),
                create_asset_document_named("second"),
            ])
            .expect("start batch");

        assert_eq!(started.operation_count, 2);
        assert_eq!(started.starting_revision, 0);
        let task = wait_for_task_terminal(&server, started.task_id);
        assert_eq!(task.status, AgentTaskStatus::Completed);
        assert_eq!(
            task.progress,
            Some(AgentTaskProgress {
                stage: "applying_operations".to_owned(),
                completed_units: 2,
                total_units: Some(2),
            })
        );
        let checkpoint = task.checkpoint.as_ref().expect("batch checkpoint");
        assert_eq!(checkpoint.sequence, 2);
        let checkpoint_value: Value =
            serde_json::from_str(&checkpoint.payload).expect("checkpoint JSON");
        assert_eq!(checkpoint_value["next_operation_index"], 2);
        assert_eq!(checkpoint_value["receipts"].as_array().unwrap().len(), 2);

        let result: Value = serde_json::from_str(task.result.as_deref().expect("task result"))
            .expect("result JSON");
        assert_eq!(result["total_operations"], 2);
        assert_eq!(result["completed_operations"], 2);
        assert_eq!(result["starting_revision"], 0);
        assert_eq!(result["final_revision"], 2);
        assert_eq!(result["receipts"].as_array().unwrap().len(), 2);

        let state = server.lock_state().expect("state");
        assert_eq!(state.session.revision(), 2);
        assert_eq!(state.session.project().scenes()[0].asset_count(), 2);
        drop(state);

        let task_resource = server
            .read_resource_text(&format!("vre://tasks/{}", started.task_id))
            .expect("task resource");
        let task_resource: Value = serde_json::from_str(&task_resource).expect("task JSON");
        assert_eq!(task_resource["format"], "vre.task");
        assert_eq!(task_resource["task"]["status"], "completed");

        let list_resource = server.read_resource_text(TASKS_URI).expect("task list");
        let list_resource: Value = serde_json::from_str(&list_resource).expect("task list JSON");
        assert_eq!(list_resource["format"], "vre.task_list");
        assert_eq!(list_resource["tasks"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn failed_batch_preserves_prior_commits_and_exposes_partial_receipts() {
        let server = fixture_server();
        let mut invalid = create_asset_document_named("will not apply");
        invalid["request"]["scene_id"] = Value::from(999_u64);

        let started = server
            .queue_operation_batch(vec![create_asset_document_named("committed"), invalid])
            .expect("start batch");
        let task = wait_for_task_terminal(&server, started.task_id);

        assert_eq!(task.status, AgentTaskStatus::Failed);
        assert!(
            task.error
                .as_deref()
                .unwrap()
                .contains("operation 2 of 2 failed")
        );
        let checkpoint = task.checkpoint.as_ref().expect("partial checkpoint");
        let checkpoint: Value = serde_json::from_str(&checkpoint.payload).expect("checkpoint JSON");
        assert_eq!(checkpoint["next_operation_index"], 1);
        assert_eq!(checkpoint["receipts"].as_array().unwrap().len(), 1);

        let state = server.lock_state().expect("state");
        assert_eq!(state.session.revision(), 1);
        assert_eq!(state.session.project().scenes()[0].asset_count(), 1);
    }

    #[test]
    fn batch_stops_when_an_interleaved_writer_changes_the_session_revision() {
        let server = fixture_server();
        let task_id = create_started_test_task(&server);
        server
            .apply_document(create_asset_document_named("interleaved edit"))
            .expect("interleaved edit");

        let document = VreMcpServer::parse_document(create_asset_document_named("stale batch"))
            .expect("operation document");
        VreMcpServer::run_operation_batch(Arc::clone(&server.state), task_id, vec![document], 0);

        let task = server.task_record(task_id).expect("task");
        assert_eq!(task.status, AgentTaskStatus::Failed);
        assert!(
            task.error
                .as_deref()
                .unwrap()
                .contains("session revision changed")
        );
        let state = server.lock_state().expect("state");
        assert_eq!(state.session.revision(), 1);
        assert_eq!(state.session.project().scenes()[0].asset_count(), 1);
    }

    #[test]
    fn cancellation_is_acknowledged_before_the_next_operation() {
        let server = fixture_server();
        let task_id = create_started_test_task(&server);
        assert_eq!(
            server
                .request_task_cancellation(task_id)
                .expect("request cancel"),
            AgentTaskStatus::CancelRequested
        );

        let document =
            VreMcpServer::parse_document(create_asset_document()).expect("operation document");
        VreMcpServer::run_operation_batch(Arc::clone(&server.state), task_id, vec![document], 0);

        let task = server.task_record(task_id).expect("task");
        assert_eq!(task.status, AgentTaskStatus::Cancelled);
        assert!(task.checkpoint.is_none());
        assert_eq!(server.lock_state().expect("state").session.revision(), 0);
    }

    #[test]
    fn invalid_or_oversized_batches_are_rejected_before_task_creation() {
        let server = fixture_server();
        assert!(server.queue_operation_batch(Vec::new()).is_err());
        assert!(
            server
                .queue_operation_batch(vec![
                    create_asset_document();
                    MAX_OPERATION_BATCH_OPERATIONS + 1
                ])
                .is_err()
        );
        assert!(
            server
                .queue_operation_batch(vec![create_asset_document_named(
                    &"x".repeat(MAX_OPERATION_BATCH_BYTES)
                )])
                .is_err()
        );
        assert!(server.task_summaries().expect("tasks").is_empty());
    }

    #[test]
    fn unsupported_operation_schema_is_rejected() {
        let server = fixture_server();
        let mut document = create_asset_document();
        document["schema_version"] = Value::from(999_u64);
        assert!(server.preview_document(document).is_err());
    }
}
