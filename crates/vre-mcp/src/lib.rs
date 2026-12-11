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
use vre_agent::{
    AgentOperationDocument, AgentOperationPlan, AgentOperationReceipt, AgentSession,
    AgentUndoReceipt, inspect_project,
};
use vre_project::ProjectStore;

const PROJECT_SUMMARY_URI: &str = "vre://project/summary";
const PROJECT_INSPECTION_URI: &str = "vre://project/inspection";
const OPERATION_SCHEMA_URI: &str = "vre://schemas/agent-operation-v1";
const SCENE_URI_PREFIX: &str = "vre://scenes/";
const NODE_URI_PREFIX: &str = "vre://nodes/";
const MAX_MCP_RESOURCE_BYTES: usize = 1_000_000;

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
        let inspection = inspect_project(project)
            .map_err(|error| McpError::internal_error(error.to_string(), None))?;
        let status = Self::status_snapshot(&state);

        if uri == PROJECT_SUMMARY_URI {
            let scenes = inspection
                .scenes
                .iter()
                .map(|scene| {
                    json!({
                        "id": scene.id,
                        "node_count": scene.node_count,
                        "asset_count": scene.asset_count,
                        "component_count": scene.component_count,
                        "mesh_count": scene.mesh_count,
                        "vertex_count": scene.vertex_count,
                        "triangle_count": scene.triangle_count,
                    })
                })
                .collect::<Vec<_>>();
            let totals = inspection.scenes.iter().fold(
                (0_usize, 0_usize, 0_usize, 0_usize, 0_usize, 0_usize),
                |totals, scene| {
                    (
                        totals.0 + scene.node_count,
                        totals.1 + scene.asset_count,
                        totals.2 + scene.component_count,
                        totals.3 + scene.mesh_count,
                        totals.4 + scene.vertex_count,
                        totals.5 + scene.triangle_count,
                    )
                },
            );
            return Self::encode_resource(
                uri,
                &json!({
                    "format": "vre.project_summary",
                    "schema_version": 1,
                    "project": {
                        "id": project.id().get(),
                        "name": project.name(),
                        "scene_count": project.scenes().len(),
                    },
                    "session": status,
                    "totals": {
                        "node_count": totals.0,
                        "asset_count": totals.1,
                        "component_count": totals.2,
                        "mesh_count": totals.3,
                        "vertex_count": totals.4,
                        "triangle_count": totals.5,
                    },
                    "scenes": scenes,
                }),
            );
        }

        if uri == PROJECT_INSPECTION_URI {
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
            let Some(scene) = inspection.scenes.iter().find(|scene| scene.id == scene_id) else {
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
            for scene in &inspection.scenes {
                if let Some(node) = scene.nodes.iter().find(|node| node.id == node_id) {
                    return Self::encode_resource(
                        uri,
                        &json!({
                            "format": "vre.node_inspection",
                            "schema_version": 1,
                            "project_id": project.id().get(),
                            "scene_id": scene.id,
                            "revision": state.session.revision(),
                            "node": node,
                        }),
                    );
                }
            }
            return Err(McpError::resource_not_found(
                "VRE node resource was not found",
                Some(json!({ "uri": uri, "node_id": node_id })),
            ));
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
            "VRE exposes a bounded native 3D project context through resources and semantic edits through tools. Start with vre://project/summary. Use vre://project/inspection for the complete report, vre://scenes/{scene_id} for scene detail, and vre://nodes/{node_id} for one semantic node. Preview operations before applying and explicitly save revisions.",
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
                    .with_description("Authoritative JSON Schema for preview_operation and apply_operation documents.")
                    .with_mime_type("application/schema+json"),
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
            vec!["vre://scenes/{scene_id}", "vre://nodes/{node_id}"]
        );
    }

    #[test]
    fn unsupported_operation_schema_is_rejected() {
        let server = fixture_server();
        let mut document = create_asset_document();
        document["schema_version"] = Value::from(999_u64);
        assert!(server.preview_document(document).is_err());
    }
}
