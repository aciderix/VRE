//! Semantic, transactional operations exposed to AI agents.
//!
//! Preview is read-only. Apply creates one revision and an in-memory inverse.
//! The session owns its project so callers cannot bypass its history accidentally.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use vre_core::{EntityId, IdAllocator, Mat4, Transform, Vec3};
use vre_geometry::Mesh;
use vre_project::Project;

use crate::{
    InspectionError, MeshInspection, NodeInspection, SceneInspection, inspect_mesh,
    inspect_node_validated, inspect_scene_validated, tasks::AgentTaskRegistry,
};

pub const AGENT_OPERATION_SCHEMA_VERSION: u32 = 1;
pub const MAX_AGENT_NAME_BYTES: usize = 128;
pub const MAX_PROFILE_POINTS: usize = 128;
pub const MAX_SWEEP_PATH_POINTS: usize = 256;
pub const MAX_REVOLUTION_SEGMENTS: usize = 256;
pub const MAX_BEZIER_PATCH_SEGMENTS: usize = 128;
pub const MAX_GEOMETRY_EXTENT_METERS: f64 = 10_000.0;
pub const MAX_OPERATION_HISTORY: usize = 128;

/// A bounded semantic recipe for geometry creation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GeometrySpec {
    /// Centered axis-aligned box; size is in meters.
    Cuboid { size: Vec3 },
    /// Convex profile extruded along local Z; coordinates and depth are in meters.
    ExtrudedPolygon { points: Vec<[f64; 2]>, depth: f64 },
    /// Convex profile swept along an open 3D polyline; all coordinates are in meters.
    SweptPolygon {
        profile: Vec<[f64; 2]>,
        path: Vec<Vec3>,
    },
    /// Bicubic open surface with 16 control points in row-major V/U order.
    BezierPatch {
        control_points: Vec<Vec3>,
        u_segments: usize,
        v_segments: usize,
    },
    /// Meridian profile revolved around local Z; each station is [radius, z] in meters.
    RevolvedProfile {
        profile: Vec<[f64; 2]>,
        segments: usize,
    },
}

impl GeometrySpec {
    pub fn build(&self) -> Result<Mesh, AgentOperationError> {
        match self {
            Self::Cuboid { size } => {
                if !size.is_finite()
                    || size.x <= 0.0
                    || size.y <= 0.0
                    || size.z <= 0.0
                    || size.x > MAX_GEOMETRY_EXTENT_METERS
                    || size.y > MAX_GEOMETRY_EXTENT_METERS
                    || size.z > MAX_GEOMETRY_EXTENT_METERS
                {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "cuboid dimensions must be finite, positive, and no greater than {MAX_GEOMETRY_EXTENT_METERS} meters"
                    )));
                }
                Mesh::cuboid(*size)
                    .map_err(|error| AgentOperationError::InvalidParameters(error.to_string()))
            }
            Self::ExtrudedPolygon { points, depth } => {
                if points.len() < 3 || points.len() > MAX_PROFILE_POINTS {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "extruded polygon requires 3 to {MAX_PROFILE_POINTS} profile points"
                    )));
                }
                if !depth.is_finite() || *depth <= 0.0 || *depth > MAX_GEOMETRY_EXTENT_METERS {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "extrusion depth must be finite, positive, and no greater than {MAX_GEOMETRY_EXTENT_METERS} meters"
                    )));
                }
                if points.iter().any(|point| {
                    !point[0].is_finite()
                        || !point[1].is_finite()
                        || point[0].abs() > MAX_GEOMETRY_EXTENT_METERS
                        || point[1].abs() > MAX_GEOMETRY_EXTENT_METERS
                }) {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "profile coordinates must be finite and within ±{MAX_GEOMETRY_EXTENT_METERS} meters"
                    )));
                }
                Mesh::extruded_polygon_xy(points, *depth)
                    .map_err(|error| AgentOperationError::InvalidParameters(error.to_string()))
            }
            Self::BezierPatch {
                control_points,
                u_segments,
                v_segments,
            } => {
                if control_points.len() != 16 {
                    return Err(AgentOperationError::InvalidParameters(
                        "Bézier patch requires exactly 16 control points".to_owned(),
                    ));
                }
                if !(2..=MAX_BEZIER_PATCH_SEGMENTS).contains(u_segments)
                    || !(2..=MAX_BEZIER_PATCH_SEGMENTS).contains(v_segments)
                {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "Bézier patch subdivisions must be between 2 and {MAX_BEZIER_PATCH_SEGMENTS} on each axis"
                    )));
                }
                if control_points.iter().any(|point| {
                    !point.is_finite()
                        || point.x.abs() > MAX_GEOMETRY_EXTENT_METERS
                        || point.y.abs() > MAX_GEOMETRY_EXTENT_METERS
                        || point.z.abs() > MAX_GEOMETRY_EXTENT_METERS
                }) {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "Bézier control points must be finite and within ±{MAX_GEOMETRY_EXTENT_METERS} meters"
                    )));
                }
                Mesh::bezier_patch(control_points, *u_segments, *v_segments)
                    .map_err(|error| AgentOperationError::InvalidParameters(error.to_string()))
            }
            Self::RevolvedProfile { profile, segments } => {
                if profile.len() < 2 || profile.len() > MAX_PROFILE_POINTS {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "revolved profile requires 2 to {MAX_PROFILE_POINTS} stations"
                    )));
                }
                if !(3..=MAX_REVOLUTION_SEGMENTS).contains(segments) {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "revolution segments must be between 3 and {MAX_REVOLUTION_SEGMENTS}"
                    )));
                }
                if profile.iter().any(|point| {
                    !point[0].is_finite()
                        || point[0] <= 0.0
                        || point[0] > MAX_GEOMETRY_EXTENT_METERS
                        || !point[1].is_finite()
                        || point[1].abs() > MAX_GEOMETRY_EXTENT_METERS
                }) {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "revolution stations require positive radii and finite heights within ±{MAX_GEOMETRY_EXTENT_METERS} meters"
                    )));
                }
                Mesh::revolved_profile(profile, *segments)
                    .map_err(|error| AgentOperationError::InvalidParameters(error.to_string()))
            }
            Self::SweptPolygon { profile, path } => {
                if profile.len() < 3 || profile.len() > MAX_PROFILE_POINTS {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "swept polygon requires 3 to {MAX_PROFILE_POINTS} profile points"
                    )));
                }
                if path.len() < 2 || path.len() > MAX_SWEEP_PATH_POINTS {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "sweep path requires 2 to {MAX_SWEEP_PATH_POINTS} stations"
                    )));
                }
                if profile.iter().any(|point| {
                    !point[0].is_finite()
                        || !point[1].is_finite()
                        || point[0].abs() > MAX_GEOMETRY_EXTENT_METERS
                        || point[1].abs() > MAX_GEOMETRY_EXTENT_METERS
                }) {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "sweep profile coordinates must be finite and within ±{MAX_GEOMETRY_EXTENT_METERS} meters"
                    )));
                }
                if path.iter().any(|point| {
                    !point.is_finite()
                        || point.x.abs() > MAX_GEOMETRY_EXTENT_METERS
                        || point.y.abs() > MAX_GEOMETRY_EXTENT_METERS
                        || point.z.abs() > MAX_GEOMETRY_EXTENT_METERS
                }) {
                    return Err(AgentOperationError::InvalidParameters(format!(
                        "sweep path coordinates must be finite and within ±{MAX_GEOMETRY_EXTENT_METERS} meters"
                    )));
                }
                Mesh::swept_polygon_along_path(profile, path)
                    .map_err(|error| AgentOperationError::InvalidParameters(error.to_string()))
            }
        }
    }
}

/// Versioned request document accepted by CLI and future MCP adapters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentOperationDocument {
    pub schema_version: u32,
    pub request: AgentOperationRequest,
}

impl AgentOperationDocument {
    pub fn validate_schema(&self) -> Result<(), AgentOperationError> {
        if self.schema_version != AGENT_OPERATION_SCHEMA_VERSION {
            return Err(AgentOperationError::UnsupportedSchemaVersion(
                self.schema_version,
            ));
        }
        Ok(())
    }
}

/// Typed semantic edits. IDs are project identifiers, never array indices or viewport coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum AgentOperationRequest {
    CreateAsset {
        scene_id: u64,
        name: String,
        transform: Transform,
    },
    CreateComponent {
        scene_id: u64,
        parent_id: u64,
        name: String,
        geometry: GeometrySpec,
        transform: Transform,
    },
    RenameNode {
        scene_id: u64,
        node_id: u64,
        name: String,
    },
    /// Delta is measured in meters in the target node's parent-local frame.
    TranslateNode {
        scene_id: u64,
        node_id: u64,
        delta: Vec3,
    },
    SetTransform {
        scene_id: u64,
        node_id: u64,
        transform: Transform,
    },
}

/// Read-only preview of an operation's expected effect.
#[derive(Clone, Debug, Serialize)]
pub struct AgentOperationPlan {
    pub schema_version: u32,
    pub project_id: u64,
    pub revision: u64,
    pub operation: &'static str,
    pub summary: String,
    pub scene_id: u64,
    pub target_node_id: Option<u64>,
    pub parent_node_id: Option<u64>,
    pub creates_node_kind: Option<&'static str>,
    pub geometry: Option<MeshInspection>,
    pub resulting_world_position: Option<Vec3>,
}

/// Receipt returned after a successful operation commit.
#[derive(Clone, Debug, Serialize)]
pub struct AgentOperationReceipt {
    pub schema_version: u32,
    pub operation_id: u64,
    pub revision_before: u64,
    pub revision_after: u64,
    pub summary: String,
    pub affected_node_ids: Vec<u64>,
    pub created_node_id: Option<u64>,
    pub undo_available: bool,
}

/// Receipt returned after reverting the latest operation.
#[derive(Clone, Debug, Serialize)]
pub struct AgentUndoReceipt {
    pub schema_version: u32,
    pub reverted_operation_id: u64,
    pub revision_before: u64,
    pub revision_after: u64,
    pub summary: String,
    pub affected_node_ids: Vec<u64>,
    pub redo_available: bool,
}

/// Invalid operation input, missing project data, or session history failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AgentOperationError {
    UnsupportedSchemaVersion(u32),
    InvalidIdentifier { field: &'static str, value: u64 },
    MissingScene(u64),
    InvalidParameters(String),
    Scene(String),
    Project(String),
    IdentifierExhausted,
    OperationIdExhausted,
    RevisionExhausted,
    NothingToUndo,
    NothingToRedo,
}

impl fmt::Display for AgentOperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchemaVersion(v) => {
                write!(f, "unsupported agent operation schema version {v}")
            }
            Self::InvalidIdentifier { field, value } => {
                write!(f, "{field} identifier {value} is invalid")
            }
            Self::MissingScene(id) => write!(f, "scene {id} does not exist"),
            Self::InvalidParameters(message) => {
                write!(f, "invalid agent operation parameters: {message}")
            }
            Self::Scene(message) => write!(f, "scene operation failed: {message}"),
            Self::Project(message) => write!(f, "project validation failed: {message}"),
            Self::IdentifierExhausted => {
                f.write_str("the project entity identifier space is exhausted")
            }
            Self::OperationIdExhausted => {
                f.write_str("the agent operation identifier space is exhausted")
            }
            Self::RevisionExhausted => {
                f.write_str("the agent session revision counter is exhausted")
            }
            Self::NothingToUndo => f.write_str("there is no operation to undo"),
            Self::NothingToRedo => f.write_str("there is no operation to redo"),
        }
    }
}

impl std::error::Error for AgentOperationError {}

#[derive(Clone, Debug)]
enum InverseAction {
    RemoveNode {
        scene_id: EntityId,
        node_id: EntityId,
    },
    RestoreName {
        scene_id: EntityId,
        node_id: EntityId,
        previous: String,
    },
    RestoreTransform {
        scene_id: EntityId,
        node_id: EntityId,
        previous: Transform,
    },
}

#[derive(Clone, Debug)]
struct HistoryEntry {
    operation_id: u64,
    request: AgentOperationRequest,
    created_node_id: Option<EntityId>,
    inverse: InverseAction,
}

/// In-memory project session with preview, apply, undo, and redo.
///
/// The project is exposed read-only. All mutations pass through this session, keeping
/// its revision counter and inverse-operation history coherent.
#[derive(Clone, Debug)]
pub struct AgentSession {
    project: Project,
    entity_ids: IdAllocator,
    next_operation_id: u64,
    revision: u64,
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    task_registry: AgentTaskRegistry,
}

impl AgentSession {
    /// Starts a session from a validated project and reserves all existing project IDs.
    pub fn new(project: Project) -> Result<Self, AgentOperationError> {
        project
            .validate()
            .map_err(|e| AgentOperationError::Project(e.to_string()))?;
        let mut entity_ids = IdAllocator::new();
        entity_ids.reserve_through(project.id());
        for scene in project.scenes() {
            entity_ids.reserve_through(scene.id());
            for node in scene.nodes() {
                entity_ids.reserve_through(node.id());
            }
        }
        Ok(Self {
            project,
            entity_ids,
            next_operation_id: 1,
            revision: 0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            task_registry: AgentTaskRegistry::new(),
        })
    }

    #[must_use]
    pub const fn project(&self) -> &Project {
        &self.project
    }

    /// Inspects one scene from this validated session without walking other scenes.
    ///
    /// The session owns a validated project and does not expose mutable access, so
    /// this targeted path can safely skip a full-project validation pass.
    pub fn inspect_scene(&self, scene_id: u64) -> Result<Option<SceneInspection>, InspectionError> {
        let Some(scene) = self
            .project
            .scenes()
            .iter()
            .find(|scene| scene.id().get() == scene_id)
        else {
            return Ok(None);
        };
        inspect_scene_validated(scene).map(Some)
    }

    /// Inspects one node by stable project ID without inspecting other nodes' meshes.
    ///
    /// Returns the containing scene ID together with the node inspection.
    pub fn inspect_node(
        &self,
        node_id: u64,
    ) -> Result<Option<(u64, NodeInspection)>, InspectionError> {
        for scene in self.project.scenes() {
            if let Some(node) = scene.nodes().find(|node| node.id().get() == node_id) {
                let inspection = inspect_node_validated(scene, node)?;
                return Ok(Some((scene.id().get(), inspection)));
            }
        }
        Ok(None)
    }

    /// Returns the task registry associated with this live project session.
    #[must_use]
    pub fn task_registry(&self) -> &AgentTaskRegistry {
        &self.task_registry
    }

    /// Allows an executor owned by the host to publish task lifecycle updates.
    #[must_use]
    pub fn task_registry_mut(&mut self) -> &mut AgentTaskRegistry {
        &mut self.task_registry
    }

    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.redo_stack.len()
    }

    /// Validates and previews an operation without changing the project or ID allocator.
    pub fn preview(
        &self,
        request: &AgentOperationRequest,
    ) -> Result<AgentOperationPlan, AgentOperationError> {
        match request {
            AgentOperationRequest::CreateAsset {
                scene_id,
                name,
                transform,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                self.scene(scene_id)?;
                validate_name(name)?;
                validate_transform(*transform)?;
                let world = transform
                    .to_matrix()
                    .map_err(|e| AgentOperationError::InvalidParameters(e.to_string()))?;
                let world_position = world.transform_point(Vec3::ZERO);
                validate_world_position(world_position)?;
                Ok(self.plan(
                    "create_asset",
                    format!("Create asset '{name}'"),
                    scene_id,
                    None,
                    None,
                    Some("asset"),
                    None,
                    Some(world_position),
                ))
            }
            AgentOperationRequest::CreateComponent {
                scene_id,
                parent_id,
                name,
                geometry,
                transform,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let parent_id = make_id("parent_id", *parent_id)?;
                let scene = self.scene(scene_id)?;
                validate_name(name)?;
                validate_transform(*transform)?;
                scene.node(parent_id).ok_or_else(|| {
                    AgentOperationError::Scene(format!("parent node {parent_id} does not exist"))
                })?;
                let mesh = geometry.build()?;
                let world = composed_world_transform(scene, Some(parent_id), *transform)?;
                let geometry = inspect_mesh(&mesh, world, scene_id)
                    .map_err(|e| AgentOperationError::InvalidParameters(e.to_string()))?;
                let world_position = world.transform_point(Vec3::ZERO);
                validate_world_position(world_position)?;
                Ok(self.plan(
                    "create_component",
                    format!("Create component '{name}' under node {parent_id}"),
                    scene_id,
                    None,
                    Some(parent_id),
                    Some("component"),
                    Some(geometry),
                    Some(world_position),
                ))
            }
            AgentOperationRequest::RenameNode {
                scene_id,
                node_id,
                name,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let node_id = make_id("node_id", *node_id)?;
                validate_name(name)?;
                self.scene(scene_id)?.node(node_id).ok_or_else(|| {
                    AgentOperationError::Scene(format!("node {node_id} does not exist"))
                })?;
                Ok(self.plan(
                    "rename_node",
                    format!("Rename node {node_id} to '{name}'"),
                    scene_id,
                    Some(node_id),
                    None,
                    None,
                    None,
                    None,
                ))
            }
            AgentOperationRequest::TranslateNode {
                scene_id,
                node_id,
                delta,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let node_id = make_id("node_id", *node_id)?;
                if !delta.is_finite() {
                    return Err(AgentOperationError::InvalidParameters(
                        "translation delta must be finite".into(),
                    ));
                }
                let scene = self.scene(scene_id)?;
                let node = scene.node(node_id).ok_or_else(|| {
                    AgentOperationError::Scene(format!("node {node_id} does not exist"))
                })?;
                let mut next = node.transform();
                next.translation += *delta;
                validate_transform(next)?;
                let world = composed_world_transform(scene, node.parent(), next)?;
                validate_subtree_geometry(scene, node_id, world)?;
                let position = world.transform_point(Vec3::ZERO);
                validate_world_position(position)?;
                Ok(self.plan(
                    "translate_node",
                    format!(
                        "Translate node {node_id} by ({:.4}, {:.4}, {:.4}) meters",
                        delta.x, delta.y, delta.z
                    ),
                    scene_id,
                    Some(node_id),
                    None,
                    None,
                    None,
                    Some(position),
                ))
            }
            AgentOperationRequest::SetTransform {
                scene_id,
                node_id,
                transform,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let node_id = make_id("node_id", *node_id)?;
                let scene = self.scene(scene_id)?;
                let node = scene.node(node_id).ok_or_else(|| {
                    AgentOperationError::Scene(format!("node {node_id} does not exist"))
                })?;
                validate_transform(*transform)?;
                let world = composed_world_transform(scene, node.parent(), *transform)?;
                validate_subtree_geometry(scene, node_id, world)?;
                let position = world.transform_point(Vec3::ZERO);
                validate_world_position(position)?;
                Ok(self.plan(
                    "set_transform",
                    format!("Replace local transform for node {node_id}"),
                    scene_id,
                    Some(node_id),
                    None,
                    None,
                    None,
                    Some(position),
                ))
            }
        }
    }

    /// Commits a validated operation and records a bounded inverse for undo.
    pub fn apply(
        &mut self,
        request: AgentOperationRequest,
    ) -> Result<AgentOperationReceipt, AgentOperationError> {
        let (receipt, entry) = self.apply_internal(request, None)?;
        self.redo_stack.clear();
        self.push_undo(entry);
        Ok(receipt)
    }

    /// Reverts the most recently committed operation.
    pub fn undo_last(&mut self) -> Result<AgentUndoReceipt, AgentOperationError> {
        let entry = self
            .undo_stack
            .pop()
            .ok_or(AgentOperationError::NothingToUndo)?;
        let revision_after = match self.revision.checked_add(1) {
            Some(value) => value,
            None => {
                self.undo_stack.push(entry);
                return Err(AgentOperationError::RevisionExhausted);
            }
        };
        if let Err(error) = self.apply_inverse(&entry.inverse) {
            self.undo_stack.push(entry);
            return Err(error);
        }
        if let Err(error) = self.project.validate() {
            let _ = self.perform_forward(&entry.request, entry.created_node_id);
            self.undo_stack.push(entry);
            return Err(AgentOperationError::Project(error.to_string()));
        }
        let affected_node_ids = affected_ids(&self.project, &entry.request, entry.created_node_id);
        self.revision = revision_after;
        self.redo_stack.push(entry.clone());
        if self.redo_stack.len() > MAX_OPERATION_HISTORY {
            self.redo_stack.remove(0);
        }
        Ok(AgentUndoReceipt {
            schema_version: AGENT_OPERATION_SCHEMA_VERSION,
            reverted_operation_id: entry.operation_id,
            revision_before: revision_after - 1,
            revision_after,
            summary: "Reverted the most recent operation".into(),
            affected_node_ids,
            redo_available: true,
        })
    }

    /// Replays the most recently reverted operation, retaining its created node ID.
    pub fn redo_last(&mut self) -> Result<AgentOperationReceipt, AgentOperationError> {
        let entry = self
            .redo_stack
            .pop()
            .ok_or(AgentOperationError::NothingToRedo)?;
        match self.apply_internal(entry.request.clone(), entry.created_node_id) {
            Ok((receipt, history)) => {
                self.push_undo(history);
                Ok(receipt)
            }
            Err(error) => {
                self.redo_stack.push(entry);
                Err(error)
            }
        }
    }

    fn apply_internal(
        &mut self,
        request: AgentOperationRequest,
        replay_node_id: Option<EntityId>,
    ) -> Result<(AgentOperationReceipt, HistoryEntry), AgentOperationError> {
        let plan = self.preview(&request)?;
        let revision_before = self.revision;
        let revision_after = revision_before
            .checked_add(1)
            .ok_or(AgentOperationError::RevisionExhausted)?;
        let operation_id = self.next_operation_id;
        let next_operation_id = operation_id
            .checked_add(1)
            .ok_or(AgentOperationError::OperationIdExhausted)?;
        let (created_node_id, inverse) = self.perform_forward(&request, replay_node_id)?;
        if let Err(error) = self.project.validate() {
            let _ = self.apply_inverse(&inverse);
            return Err(AgentOperationError::Project(error.to_string()));
        }
        self.revision = revision_after;
        self.next_operation_id = next_operation_id;
        let entry = HistoryEntry {
            operation_id,
            request: request.clone(),
            created_node_id,
            inverse,
        };
        let receipt = AgentOperationReceipt {
            schema_version: AGENT_OPERATION_SCHEMA_VERSION,
            operation_id,
            revision_before,
            revision_after,
            summary: plan.summary,
            affected_node_ids: affected_ids(&self.project, &request, created_node_id),
            created_node_id: created_node_id.map(EntityId::get),
            undo_available: true,
        };
        Ok((receipt, entry))
    }

    fn perform_forward(
        &mut self,
        request: &AgentOperationRequest,
        replay_node_id: Option<EntityId>,
    ) -> Result<(Option<EntityId>, InverseAction), AgentOperationError> {
        match request {
            AgentOperationRequest::CreateAsset {
                scene_id,
                name,
                transform,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let node_id = self.allocate_node_id(replay_node_id)?;
                self.scene_mut(scene_id)?
                    .add_asset(node_id, name.clone(), *transform)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
                Ok((
                    Some(node_id),
                    InverseAction::RemoveNode { scene_id, node_id },
                ))
            }
            AgentOperationRequest::CreateComponent {
                scene_id,
                parent_id,
                name,
                geometry,
                transform,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let parent_id = make_id("parent_id", *parent_id)?;
                let node_id = self.allocate_node_id(replay_node_id)?;
                let mesh = geometry.build()?;
                self.scene_mut(scene_id)?
                    .add_component(node_id, parent_id, name.clone(), *transform, mesh)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
                Ok((
                    Some(node_id),
                    InverseAction::RemoveNode { scene_id, node_id },
                ))
            }
            AgentOperationRequest::RenameNode {
                scene_id,
                node_id,
                name,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let node_id = make_id("node_id", *node_id)?;
                let node = self
                    .scene_mut(scene_id)?
                    .node_mut(node_id)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
                let previous = node.name().to_owned();
                *node.name_mut() = name.clone();
                Ok((
                    None,
                    InverseAction::RestoreName {
                        scene_id,
                        node_id,
                        previous,
                    },
                ))
            }
            AgentOperationRequest::TranslateNode {
                scene_id,
                node_id,
                delta,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let node_id = make_id("node_id", *node_id)?;
                let node = self
                    .scene_mut(scene_id)?
                    .node_mut(node_id)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
                let previous = node.transform();
                let mut next = previous;
                next.translation += *delta;
                *node.transform_mut() = next;
                Ok((
                    None,
                    InverseAction::RestoreTransform {
                        scene_id,
                        node_id,
                        previous,
                    },
                ))
            }
            AgentOperationRequest::SetTransform {
                scene_id,
                node_id,
                transform,
            } => {
                let scene_id = make_id("scene_id", *scene_id)?;
                let node_id = make_id("node_id", *node_id)?;
                let node = self
                    .scene_mut(scene_id)?
                    .node_mut(node_id)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
                let previous = node.transform();
                *node.transform_mut() = *transform;
                Ok((
                    None,
                    InverseAction::RestoreTransform {
                        scene_id,
                        node_id,
                        previous,
                    },
                ))
            }
        }
    }

    fn apply_inverse(&mut self, inverse: &InverseAction) -> Result<(), AgentOperationError> {
        match inverse {
            InverseAction::RemoveNode { scene_id, node_id } => {
                self.scene_mut(*scene_id)?
                    .remove_node(*node_id)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
            }
            InverseAction::RestoreName {
                scene_id,
                node_id,
                previous,
            } => {
                let node = self
                    .scene_mut(*scene_id)?
                    .node_mut(*node_id)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
                *node.name_mut() = previous.clone();
            }
            InverseAction::RestoreTransform {
                scene_id,
                node_id,
                previous,
            } => {
                let node = self
                    .scene_mut(*scene_id)?
                    .node_mut(*node_id)
                    .map_err(|e| AgentOperationError::Scene(e.to_string()))?;
                *node.transform_mut() = *previous;
            }
        }
        Ok(())
    }

    fn allocate_node_id(
        &mut self,
        replay: Option<EntityId>,
    ) -> Result<EntityId, AgentOperationError> {
        if let Some(id) = replay {
            if self.project.id() == id
                || self
                    .project
                    .scenes()
                    .iter()
                    .any(|scene| scene.id() == id || scene.node(id).is_some())
            {
                return Err(AgentOperationError::InvalidParameters(format!(
                    "cannot replay operation because node identifier {id} is already in use"
                )));
            }
            return Ok(id);
        }
        self.entity_ids
            .allocate()
            .map_err(|_| AgentOperationError::IdentifierExhausted)
    }

    fn scene(&self, id: EntityId) -> Result<&vre_scene::Scene, AgentOperationError> {
        self.project
            .scene(id)
            .ok_or(AgentOperationError::MissingScene(id.get()))
    }

    fn scene_mut(&mut self, id: EntityId) -> Result<&mut vre_scene::Scene, AgentOperationError> {
        self.project
            .scene_mut(id)
            .ok_or(AgentOperationError::MissingScene(id.get()))
    }

    #[allow(clippy::too_many_arguments)]
    fn plan(
        &self,
        operation: &'static str,
        summary: String,
        scene_id: EntityId,
        target_node_id: Option<EntityId>,
        parent_node_id: Option<EntityId>,
        creates_node_kind: Option<&'static str>,
        geometry: Option<MeshInspection>,
        resulting_world_position: Option<Vec3>,
    ) -> AgentOperationPlan {
        AgentOperationPlan {
            schema_version: AGENT_OPERATION_SCHEMA_VERSION,
            project_id: self.project.id().get(),
            revision: self.revision,
            operation,
            summary,
            scene_id: scene_id.get(),
            target_node_id: target_node_id.map(EntityId::get),
            parent_node_id: parent_node_id.map(EntityId::get),
            creates_node_kind,
            geometry,
            resulting_world_position,
        }
    }

    fn push_undo(&mut self, entry: HistoryEntry) {
        self.undo_stack.push(entry);
        if self.undo_stack.len() > MAX_OPERATION_HISTORY {
            self.undo_stack.remove(0);
        }
    }
}

fn make_id(field: &'static str, value: u64) -> Result<EntityId, AgentOperationError> {
    EntityId::new(value).ok_or(AgentOperationError::InvalidIdentifier { field, value })
}

fn validate_name(name: &str) -> Result<(), AgentOperationError> {
    if name.trim().is_empty() {
        return Err(AgentOperationError::InvalidParameters(
            "name cannot be empty".into(),
        ));
    }
    if name.len() > MAX_AGENT_NAME_BYTES {
        return Err(AgentOperationError::InvalidParameters(format!(
            "name exceeds {MAX_AGENT_NAME_BYTES} UTF-8 bytes"
        )));
    }
    Ok(())
}

fn validate_transform(transform: Transform) -> Result<(), AgentOperationError> {
    transform
        .validate()
        .map_err(|e| AgentOperationError::InvalidParameters(e.to_string()))
}

fn validate_world_position(position: Vec3) -> Result<(), AgentOperationError> {
    if !position.is_finite() {
        return Err(AgentOperationError::InvalidParameters(
            "composed world position is not finite".into(),
        ));
    }
    Ok(())
}

fn composed_world_transform(
    scene: &vre_scene::Scene,
    parent_id: Option<EntityId>,
    transform: Transform,
) -> Result<Mat4, AgentOperationError> {
    let parent_world = match parent_id {
        Some(id) => scene
            .world_transform(id)
            .map_err(|e| AgentOperationError::Scene(e.to_string()))?,
        None => Mat4::IDENTITY,
    };
    let local = transform
        .to_matrix()
        .map_err(|e| AgentOperationError::InvalidParameters(e.to_string()))?;
    let world = parent_world.multiply(local);
    if !world.is_valid() {
        return Err(AgentOperationError::InvalidParameters(
            "composed world transform is not finite and affine".into(),
        ));
    }
    Ok(world)
}

fn validate_subtree_geometry(
    scene: &vre_scene::Scene,
    root_id: EntityId,
    root_world: Mat4,
) -> Result<(), AgentOperationError> {
    let mut pending = vec![(root_id, root_world)];
    let mut visited = BTreeSet::new();

    while let Some((node_id, world)) = pending.pop() {
        if !world.is_valid() {
            return Err(AgentOperationError::InvalidParameters(format!(
                "world transform for node {node_id} is not finite and affine"
            )));
        }
        if !visited.insert(node_id) {
            return Err(AgentOperationError::Scene(format!(
                "hierarchy cycle encountered while validating node {node_id}"
            )));
        }
        let node = scene
            .node(node_id)
            .ok_or_else(|| AgentOperationError::Scene(format!("node {node_id} does not exist")))?;
        if let Some(mesh) = node.mesh() {
            inspect_mesh(mesh, world, scene.id())
                .map_err(|error| AgentOperationError::InvalidParameters(error.to_string()))?;
        }

        for child in scene.children(node_id) {
            let local = child
                .transform()
                .to_matrix()
                .map_err(|error| AgentOperationError::InvalidParameters(error.to_string()))?;
            let child_world = world.multiply(local);
            if !child_world.is_valid() {
                return Err(AgentOperationError::InvalidParameters(format!(
                    "composed world transform for descendant {} is not finite and affine",
                    child.id()
                )));
            }
            pending.push((child.id(), child_world));
        }
    }

    Ok(())
}

fn affected_ids(
    project: &Project,
    request: &AgentOperationRequest,
    created: Option<EntityId>,
) -> Vec<u64> {
    match request {
        AgentOperationRequest::CreateAsset { .. } => {
            created.into_iter().map(EntityId::get).collect()
        }
        AgentOperationRequest::CreateComponent { parent_id, .. } => {
            let mut ids = created.into_iter().map(EntityId::get).collect::<Vec<_>>();
            ids.push(*parent_id);
            ids.sort_unstable();
            ids
        }
        AgentOperationRequest::RenameNode { node_id, .. } => vec![*node_id],
        AgentOperationRequest::TranslateNode {
            scene_id, node_id, ..
        }
        | AgentOperationRequest::SetTransform {
            scene_id, node_id, ..
        } => {
            let Some(scene_id) = EntityId::new(*scene_id) else {
                return vec![*node_id];
            };
            let Some(root_id) = EntityId::new(*node_id) else {
                return vec![*node_id];
            };
            let Some(scene) = project.scene(scene_id) else {
                return vec![*node_id];
            };
            let mut pending = vec![root_id];
            let mut affected = BTreeSet::new();
            while let Some(id) = pending.pop() {
                if !affected.insert(id) {
                    continue;
                }
                pending.extend(scene.children(id).map(|child| child.id()));
            }
            affected.into_iter().map(EntityId::get).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_geometry::Mesh;
    use vre_scene::Scene;

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero identifier")
    }

    fn fixture_project() -> Project {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(id(2), "root asset", Transform::IDENTITY)
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "existing component",
                Transform::IDENTITY,
                Mesh::cuboid(Vec3::ONE).expect("mesh"),
            )
            .expect("component");
        let mut project = Project::new(id(100), "Operation fixture").expect("project");
        project.add_scene(scene).expect("scene");
        project
    }

    fn create_component() -> AgentOperationRequest {
        AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "agent-created block".into(),
            geometry: GeometrySpec::Cuboid {
                size: Vec3::new(0.5, 0.4, 0.3),
            },
            transform: Transform {
                translation: Vec3::new(1.0, 0.0, 0.0),
                ..Transform::IDENTITY
            },
        }
    }

    #[test]
    fn targeted_scene_and_node_inspection_returns_only_requested_identity() {
        let mut project = fixture_project();
        let mut second_scene = Scene::new(id(4));
        second_scene
            .add_asset(id(5), "second scene asset", Transform::IDENTITY)
            .expect("asset");
        project.add_scene(second_scene).expect("second scene");

        let session = AgentSession::new(project).expect("session");
        let first_scene = session
            .inspect_scene(1)
            .expect("scene inspection")
            .expect("first scene exists");
        assert_eq!(first_scene.id, 1);
        assert_eq!(first_scene.node_count, 2);
        assert_eq!(first_scene.mesh_count, 1);
        assert_eq!(first_scene.triangle_count, 12);

        let second_scene = session
            .inspect_scene(4)
            .expect("scene inspection")
            .expect("second scene exists");
        assert_eq!(second_scene.id, 4);
        assert_eq!(second_scene.node_count, 1);
        assert_eq!(second_scene.mesh_count, 0);

        let (scene_id, node) = session
            .inspect_node(3)
            .expect("node inspection")
            .expect("node exists");
        assert_eq!(scene_id, 1);
        assert_eq!(node.id, 3);
        assert_eq!(node.kind, "component");
        assert_eq!(node.mesh.expect("mesh metrics").triangle_count, 12);

        assert!(session.inspect_scene(999).expect("missing scene").is_none());
        assert!(session.inspect_node(999).expect("missing node").is_none());
    }

    #[test]
    fn preview_is_read_only_and_returns_world_geometry_metrics() {
        let session = AgentSession::new(fixture_project()).expect("session");
        let before = session.project().clone();
        let plan = session.preview(&create_component()).expect("preview");
        assert_eq!(session.revision(), 0);
        assert_eq!(session.project(), &before);
        assert_eq!(plan.operation, "create_component");
        assert_eq!(plan.parent_node_id, Some(2));
        let geometry = plan.geometry.expect("geometry");
        assert_eq!(geometry.vertex_count, 8);
        assert_eq!(geometry.triangle_count, 12);
        assert_eq!(
            geometry.world_bounds.expect("bounds").center,
            Vec3::new(1.0, 0.0, 0.0)
        );
        assert!(geometry.surface_area_world_square_meters > 0.0);
    }

    #[test]
    fn create_component_undo_and_redo_preserve_stable_node_id() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let receipt = session.apply(create_component()).expect("apply");
        let created_id = receipt.created_node_id.expect("created ID");
        assert_eq!(created_id, 101);
        assert_eq!(session.revision(), 1);
        assert_eq!(
            session.project().scene(id(1)).expect("scene").node_count(),
            3
        );

        session.undo_last().expect("undo");
        assert_eq!(session.revision(), 2);
        assert_eq!(
            session.project().scene(id(1)).expect("scene").node_count(),
            2
        );
        assert_eq!(session.redo_depth(), 1);

        let redo = session.redo_last().expect("redo");
        assert_eq!(redo.created_node_id, Some(created_id));
        assert_eq!(session.revision(), 3);
        assert_eq!(
            session.project().scene(id(1)).expect("scene").node_count(),
            3
        );
    }

    #[test]
    fn rename_and_translation_form_a_reversible_lifo_history() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        session
            .apply(AgentOperationRequest::TranslateNode {
                scene_id: 1,
                node_id: 3,
                delta: Vec3::new(0.0, 0.5, 0.0),
            })
            .expect("translate");
        session
            .apply(AgentOperationRequest::RenameNode {
                scene_id: 1,
                node_id: 3,
                name: "refined component".into(),
            })
            .expect("rename");

        session.undo_last().expect("undo rename");
        assert_eq!(
            session
                .project()
                .scene(id(1))
                .expect("scene")
                .node(id(3))
                .expect("node")
                .name(),
            "existing component"
        );
        session.undo_last().expect("undo translate");
        assert_eq!(
            session
                .project()
                .scene(id(1))
                .expect("scene")
                .node(id(3))
                .expect("node")
                .transform(),
            Transform::IDENTITY
        );

        session.redo_last().expect("redo translate");
        session.redo_last().expect("redo rename");
        assert_eq!(
            session
                .project()
                .scene(id(1))
                .expect("scene")
                .node(id(3))
                .expect("node")
                .name(),
            "refined component"
        );
        assert_eq!(session.revision(), 6);
    }

    #[test]
    fn parent_transform_preview_validates_all_descendant_geometry() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let before = session.project().clone();
        let request = AgentOperationRequest::SetTransform {
            scene_id: 1,
            node_id: 2,
            transform: Transform {
                scale: Vec3::new(1.0e200, 1.0e200, 1.0e200),
                ..Transform::IDENTITY
            },
        };

        assert!(matches!(
            session.preview(&request),
            Err(AgentOperationError::InvalidParameters(_))
        ));
        assert!(session.apply(request).is_err());
        assert_eq!(session.project(), &before);
        assert_eq!(session.revision(), 0);
        assert_eq!(session.undo_depth(), 0);
    }

    #[test]
    fn parent_transform_receipt_includes_affected_descendant_ids() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let receipt = session
            .apply(AgentOperationRequest::SetTransform {
                scene_id: 1,
                node_id: 2,
                transform: Transform {
                    translation: Vec3::new(1.0, 0.0, 0.0),
                    ..Transform::IDENTITY
                },
            })
            .expect("set parent transform");

        assert_eq!(receipt.affected_node_ids, vec![2, 3]);
        let scene = session.project().scene(id(1)).expect("scene");
        assert_eq!(
            scene
                .world_transform(id(3))
                .expect("child world transform")
                .transform_point(Vec3::ZERO),
            Vec3::new(1.0, 0.0, 0.0)
        );
    }

    #[test]
    fn invalid_geometry_and_names_do_not_change_project_or_history() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let before = session.project().clone();
        let invalid = AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "bad cuboid".into(),
            geometry: GeometrySpec::Cuboid {
                size: Vec3::new(1.0, 0.0, 1.0),
            },
            transform: Transform::IDENTITY,
        };
        assert!(session.preview(&invalid).is_err());
        assert!(session.apply(invalid).is_err());
        assert!(
            session
                .apply(AgentOperationRequest::RenameNode {
                    scene_id: 1,
                    node_id: 3,
                    name: "   ".into(),
                })
                .is_err()
        );
        assert_eq!(session.project(), &before);
        assert_eq!(session.revision(), 0);
        assert_eq!(session.undo_depth(), 0);
    }

    #[test]
    fn bezier_patch_recipe_previews_applies_and_undoes_through_the_agent_session() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let control_points = (0..4)
            .flat_map(|row| {
                (0..4).map(move |column| {
                    let z = if (1..=2).contains(&row) && (1..=2).contains(&column) {
                        0.2
                    } else {
                        0.0
                    };
                    Vec3::new(column as f64 / 3.0, row as f64 / 3.0, z)
                })
            })
            .collect();
        let request = AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "curved ornamental shell".into(),
            geometry: GeometrySpec::BezierPatch {
                control_points,
                u_segments: 8,
                v_segments: 6,
            },
            transform: Transform::IDENTITY,
        };
        let document = AgentOperationDocument {
            schema_version: AGENT_OPERATION_SCHEMA_VERSION,
            request: request.clone(),
        };
        let encoded = serde_json::to_string(&document).expect("encode operation");
        let decoded: AgentOperationDocument =
            serde_json::from_str(&encoded).expect("decode operation");
        decoded.validate_schema().expect("schema version");

        let before = session.project().clone();
        let plan = session.preview(&decoded.request).expect("patch preview");
        assert_eq!(session.revision(), 0);
        assert_eq!(session.project(), &before);
        let geometry = plan.geometry.expect("patch metrics");
        assert_eq!(geometry.vertex_count, 63);
        assert_eq!(geometry.triangle_count, 96);
        assert!(geometry.surface_area_world_square_meters > 0.0);

        let receipt = session.apply(decoded.request).expect("patch apply");
        let created_id = receipt.created_node_id.expect("created component ID");
        assert_eq!(session.revision(), 1);
        session.undo_last().expect("undo patch");
        assert_eq!(session.revision(), 2);
        let redo = session.redo_last().expect("redo patch");
        assert_eq!(redo.created_node_id, Some(created_id));
        assert_eq!(session.revision(), 3);
    }

    #[test]
    fn invalid_bezier_patch_is_rejected_without_mutating_the_session() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let before = session.project().clone();
        let request = AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "invalid patch".into(),
            geometry: GeometrySpec::BezierPatch {
                control_points: vec![Vec3::ZERO; 15],
                u_segments: 8,
                v_segments: 8,
            },
            transform: Transform::IDENTITY,
        };
        assert!(session.preview(&request).is_err());
        assert!(session.apply(request).is_err());
        assert_eq!(session.project(), &before);
        assert_eq!(session.revision(), 0);
        assert_eq!(session.undo_depth(), 0);
    }

    #[test]
    fn revolved_profile_recipe_previews_applies_and_undoes_through_the_agent_session() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let request = AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "ornate stone column".into(),
            geometry: GeometrySpec::RevolvedProfile {
                profile: vec![[0.22, 0.0], [0.34, 0.12], [0.25, 0.82], [0.18, 1.0]],
                segments: 24,
            },
            transform: Transform::IDENTITY,
        };
        let document = AgentOperationDocument {
            schema_version: AGENT_OPERATION_SCHEMA_VERSION,
            request: request.clone(),
        };
        let encoded = serde_json::to_string(&document).expect("encode operation");
        let decoded: AgentOperationDocument =
            serde_json::from_str(&encoded).expect("decode operation");
        decoded.validate_schema().expect("schema version");

        let before = session.project().clone();
        let plan = session
            .preview(&decoded.request)
            .expect("revolution preview");
        assert_eq!(session.revision(), 0);
        assert_eq!(session.project(), &before);
        let geometry = plan.geometry.expect("revolution metrics");
        assert_eq!(geometry.vertex_count, 98);
        assert_eq!(geometry.triangle_count, 192);
        assert!(geometry.surface_area_world_square_meters > 0.0);

        let receipt = session.apply(decoded.request).expect("revolution apply");
        let created_id = receipt.created_node_id.expect("created component ID");
        assert_eq!(session.revision(), 1);
        session.undo_last().expect("undo revolution");
        assert_eq!(session.revision(), 2);
        assert_eq!(
            session.project().scene(id(1)).expect("scene").node_count(),
            2
        );
        let redo = session.redo_last().expect("redo revolution");
        assert_eq!(redo.created_node_id, Some(created_id));
        assert_eq!(session.revision(), 3);
    }

    #[test]
    fn invalid_revolved_profile_is_rejected_without_mutating_the_session() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let before = session.project().clone();
        let request = AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "invalid column".into(),
            geometry: GeometrySpec::RevolvedProfile {
                profile: vec![[0.2, 0.0], [0.3, 0.8], [0.25, 0.4]],
                segments: 24,
            },
            transform: Transform::IDENTITY,
        };
        assert!(session.preview(&request).is_err());
        assert!(session.apply(request).is_err());
        assert_eq!(session.project(), &before);
        assert_eq!(session.revision(), 0);
        assert_eq!(session.undo_depth(), 0);
    }

    #[test]
    fn swept_polygon_recipe_previews_applies_and_undoes_through_the_agent_session() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let request = AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "arched stone molding".into(),
            geometry: GeometrySpec::SweptPolygon {
                profile: vec![[-0.05, -0.03], [0.05, -0.03], [0.05, 0.03], [-0.05, 0.03]],
                path: vec![
                    Vec3::new(0.0, 0.0, 0.0),
                    Vec3::new(0.0, 0.0, 0.5),
                    Vec3::new(0.2, 0.0, 1.0),
                    Vec3::new(0.5, 0.2, 1.3),
                ],
            },
            transform: Transform::IDENTITY,
        };
        let before = session.project().clone();
        let plan = session.preview(&request).expect("sweep preview");
        assert_eq!(session.revision(), 0);
        assert_eq!(session.project(), &before);
        let geometry = plan.geometry.expect("sweep metrics");
        assert_eq!(geometry.vertex_count, 16);
        assert_eq!(geometry.triangle_count, 28);
        assert!(geometry.surface_area_world_square_meters > 0.0);

        let receipt = session.apply(request).expect("sweep apply");
        let created_id = receipt.created_node_id.expect("created component ID");
        assert_eq!(session.revision(), 1);
        assert_eq!(
            session.project().scene(id(1)).expect("scene").node_count(),
            3
        );
        session.undo_last().expect("undo sweep");
        assert_eq!(session.revision(), 2);
        assert_eq!(
            session.project().scene(id(1)).expect("scene").node_count(),
            2
        );
        let redo = session.redo_last().expect("redo sweep");
        assert_eq!(redo.created_node_id, Some(created_id));
        assert_eq!(session.revision(), 3);
        assert_eq!(
            session.project().scene(id(1)).expect("scene").node_count(),
            3
        );
    }

    #[test]
    fn invalid_sweep_path_does_not_change_project_or_history() {
        let mut session = AgentSession::new(fixture_project()).expect("session");
        let before = session.project().clone();
        let request = AgentOperationRequest::CreateComponent {
            scene_id: 1,
            parent_id: 2,
            name: "invalid sweep".into(),
            geometry: GeometrySpec::SweptPolygon {
                profile: vec![[-0.1, -0.1], [0.1, -0.1], [0.0, 0.1]],
                path: vec![
                    Vec3::ZERO,
                    Vec3::new(0.0, 0.0, 1.0),
                    Vec3::new(0.0, 0.0, 1.0),
                ],
            },
            transform: Transform::IDENTITY,
        };
        assert!(session.preview(&request).is_err());
        assert!(session.apply(request).is_err());
        assert_eq!(session.project(), &before);
        assert_eq!(session.revision(), 0);
        assert_eq!(session.undo_depth(), 0);
    }

    #[test]
    fn operation_document_rejects_unknown_schema_versions() {
        let document = AgentOperationDocument {
            schema_version: 99,
            request: create_component(),
        };
        let decoded: AgentOperationDocument =
            serde_json::from_str(&serde_json::to_string(&document).expect("JSON")).expect("decode");
        assert_eq!(
            decoded.validate_schema(),
            Err(AgentOperationError::UnsupportedSchemaVersion(99))
        );
    }

    #[test]
    fn extruded_polygon_recipe_is_supported() {
        let mesh = GeometrySpec::ExtrudedPolygon {
            points: vec![[-0.2, 0.0], [0.2, 0.0], [0.0, 0.5]],
            depth: 0.05,
        }
        .build()
        .expect("extruded profile");
        assert_eq!(mesh.vertices().len(), 6);
        assert_eq!(mesh.triangles().len(), 8);
    }
}
