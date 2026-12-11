//! MCP stdio adapter for the VRE agent domain service.
//!
//! This crate deliberately keeps project and geometry rules in vre-agent.
//! MCP handlers only validate the versioned transport document and delegate
//! to the same AgentSession used by the CLI and future SDK adapters.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use rmcp::{
    ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock},
    schemars::JsonSchema,
    tool, tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use vre_agent::{
    AgentOperationDocument, AgentOperationPlan, AgentOperationReceipt, AgentSession,
    AgentUndoReceipt, inspect_project,
};
use vre_project::ProjectStore;

/// Parameters for operations. The nested document follows the VRE
/// agent-operation-v1 JSON Schema published in the repository.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct OperationParams {
    /// Complete versioned VRE operation document.
    pub document: Value,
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
}

#[tool_handler(
    name = "VRE",
    version = "0.1.0",
    instructions = "VRE is an AI-native 3D authoring and reconstruction environment. Inspect the project first, preview semantic operations before applying them, use undo and redo for iteration, and call save_project explicitly to persist changes. All distances are in meters."
)]
impl ServerHandler for VreMcpServer {}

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
        serde_json::to_value(AgentOperationDocument {
            schema_version: AGENT_OPERATION_SCHEMA_VERSION,
            request: AgentOperationRequest::CreateAsset {
                scene_id: 2,
                name: "test asset".to_owned(),
                transform: Transform::IDENTITY,
            },
        })
        .expect("serialize operation document")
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
    fn unsupported_operation_schema_is_rejected() {
        let server = fixture_server();
        let mut document = create_asset_document();
        document["schema_version"] = Value::from(999_u64);
        assert!(server.preview_document(document).is_err());
    }
}
