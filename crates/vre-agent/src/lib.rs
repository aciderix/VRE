//! Stable, bounded inspection contracts for AI agents.
//!
//! This transport-independent crate is shared by CLI, MCP, desktop automation,
//! and future SDK adapters. It returns semantic summaries, not raw mesh buffers.

use std::fmt;

use serde::Serialize;
use vre_core::{EntityId, Mat4, Transform, Vec3};
use vre_geometry::Mesh;
use vre_project::Project;
use vre_project::ProjectError;
use vre_scene::SceneError;
use vre_scene::{NodeKind, Scene};
use vre_viewport::{Camera, RenderError, ViewMode, ViewportFrame, ViewportSettings, render_scene};

/// Version of the serialized project inspection contract.
pub const INSPECTION_SCHEMA_VERSION: u32 = 1;

/// Error returned when project data cannot be trusted for inspection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InspectionError {
    InvalidProject(String),
    InvalidScene { scene_id: u64, message: String },
}

impl fmt::Display for InspectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidProject(message) => {
                write!(formatter, "cannot inspect invalid project: {message}")
            }
            Self::InvalidScene { scene_id, message } => {
                write!(formatter, "cannot inspect scene {scene_id}: {message}")
            }
        }
    }
}

impl std::error::Error for InspectionError {}

/// Linear units and world-up convention used by reported coordinates.
#[derive(Clone, Debug, Serialize)]
pub struct CoordinateSystem {
    pub linear_unit: &'static str,
    pub up_axis: &'static str,
}

/// Stable project identity and scene count.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectSummary {
    pub id: u64,
    pub name: String,
    pub scene_count: usize,
}

/// Axis-aligned bounds in local or world space.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Bounds3 {
    pub min: Vec3,
    pub max: Vec3,
    pub center: Vec3,
    pub size: Vec3,
}

/// Geometry metrics; raw positions and indices are intentionally omitted.
#[derive(Clone, Debug, Serialize)]
pub struct MeshInspection {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub degenerate_triangle_count: usize,
    pub surface_area_local_square_meters: f64,
    pub surface_area_world_square_meters: f64,
    pub local_bounds: Option<Bounds3>,
    pub world_bounds: Option<Bounds3>,
}

/// Semantic node identity, local TRS, and complete affine world transform.
#[derive(Clone, Debug, Serialize)]
pub struct NodeInspection {
    pub id: u64,
    pub name: String,
    pub kind: &'static str,
    pub parent_id: Option<u64>,
    pub local_transform: Transform,
    pub world_transform_row_major: [[f64; 4]; 4],
    pub world_position: Vec3,
    pub mesh: Option<MeshInspection>,
}

/// Scene counts and nodes in deterministic identifier order.
#[derive(Clone, Debug, Serialize)]
pub struct SceneInspection {
    pub id: u64,
    pub node_count: usize,
    pub asset_count: usize,
    pub component_count: usize,
    pub mesh_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub nodes: Vec<NodeInspection>,
}

/// Versioned project report. Large mesh buffers are not part of this type.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectInspection {
    pub schema_version: u32,
    pub coordinate_system: CoordinateSystem,
    pub project: ProjectSummary,
    pub scenes: Vec<SceneInspection>,
}

/// Inspects a validated project and returns a bounded, deterministic report.
pub fn inspect_project(project: &Project) -> Result<ProjectInspection, InspectionError> {
    project
        .validate()
        .map_err(|error| InspectionError::InvalidProject(error.to_string()))?;
    let scenes = project
        .scenes()
        .iter()
        .map(inspect_scene)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ProjectInspection {
        schema_version: INSPECTION_SCHEMA_VERSION,
        coordinate_system: CoordinateSystem {
            linear_unit: "meter",
            up_axis: "Z",
        },
        project: ProjectSummary {
            id: project.id().get(),
            name: project.name().to_owned(),
            scene_count: project.scenes().len(),
        },
        scenes,
    })
}

fn inspect_scene(scene: &Scene) -> Result<SceneInspection, InspectionError> {
    scene
        .validate()
        .map_err(|error| scene_error(scene.id(), error.to_string()))?;

    let mut nodes = Vec::with_capacity(scene.node_count());
    let mut mesh_count = 0;
    let mut vertex_count = 0;
    let mut triangle_count = 0;

    for node in scene.nodes() {
        let world: Mat4 = scene
            .world_transform(node.id())
            .map_err(|error| scene_error(scene.id(), error.to_string()))?;

        let mesh = node
            .mesh()
            .map(|mesh| {
                mesh_count += 1;
                vertex_count += mesh.vertices().len();
                triangle_count += mesh.triangles().len();
                inspect_mesh(mesh, world, scene.id())
            })
            .transpose()?;

        nodes.push(NodeInspection {
            id: node.id().get(),
            name: node.name().to_owned(),
            kind: match node.kind() {
                NodeKind::Asset => "asset",
                NodeKind::Component => "component",
            },
            parent_id: node.parent().map(EntityId::get),
            local_transform: node.transform(),
            world_transform_row_major: world.rows(),
            world_position: world.transform_point(Vec3::ZERO),
            mesh,
        });
    }

    Ok(SceneInspection {
        id: scene.id().get(),
        node_count: scene.node_count(),
        asset_count: scene.asset_count(),
        component_count: scene.component_count(),
        mesh_count,
        vertex_count,
        triangle_count,
        nodes,
    })
}

fn scene_error(scene_id: EntityId, message: String) -> InspectionError {
    InspectionError::InvalidScene {
        scene_id: scene_id.get(),
        message,
    }
}

fn inspect_mesh(
    mesh: &Mesh,
    world: Mat4,
    scene_id: EntityId,
) -> Result<MeshInspection, InspectionError> {
    let world_vertices = mesh
        .vertices()
        .iter()
        .map(|vertex| world.transform_point(*vertex))
        .collect::<Vec<_>>();
    if world_vertices.iter().any(|point| !point.is_finite()) {
        return Err(scene_error(
            scene_id,
            "world-space mesh contains a non-finite vertex after transform composition".to_owned(),
        ));
    }
    let local_bounds = bounds(mesh.vertices().iter().copied());
    let world_bounds = bounds(world_vertices.iter().copied());
    if local_bounds.is_none() || world_bounds.is_none() {
        return Err(scene_error(
            scene_id,
            "mesh has no finite bounds".to_owned(),
        ));
    }
    if local_bounds
        .iter()
        .chain(world_bounds.iter())
        .any(|bounds| !bounds.center.is_finite() || !bounds.size.is_finite())
    {
        return Err(scene_error(
            scene_id,
            "mesh bounds overflowed during inspection".to_owned(),
        ));
    }
    let mut surface_area_local = 0.0;
    let mut surface_area_world = 0.0;
    let mut degenerate_triangle_count = 0;

    for triangle in mesh.triangles() {
        let a = mesh.vertices()[triangle[0] as usize];
        let b = mesh.vertices()[triangle[1] as usize];
        let c = mesh.vertices()[triangle[2] as usize];
        let local_area = triangle_area(a, b, c);
        if local_area <= 1.0e-12 {
            degenerate_triangle_count += 1;
        }
        let world_area = triangle_area(
            world.transform_point(a),
            world.transform_point(b),
            world.transform_point(c),
        );
        if !local_area.is_finite() || !world_area.is_finite() {
            return Err(scene_error(
                scene_id,
                "mesh surface area overflowed during inspection".to_owned(),
            ));
        }
        surface_area_local += local_area;
        surface_area_world += world_area;
    }

    if !surface_area_local.is_finite() || !surface_area_world.is_finite() {
        return Err(scene_error(
            scene_id,
            "aggregate mesh surface area overflowed during inspection".to_owned(),
        ));
    }

    Ok(MeshInspection {
        vertex_count: mesh.vertices().len(),
        triangle_count: mesh.triangles().len(),
        degenerate_triangle_count,
        surface_area_local_square_meters: surface_area_local,
        surface_area_world_square_meters: surface_area_world,
        local_bounds,
        world_bounds,
    })
}

fn triangle_area(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    (b - a).cross(c - a).length_squared().sqrt() * 0.5
}

fn bounds(points: impl Iterator<Item = Vec3>) -> Option<Bounds3> {
    let mut minimum = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut maximum = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut count = 0_usize;

    for point in points {
        if !point.is_finite() {
            continue;
        }
        count += 1;
        minimum.x = minimum.x.min(point.x);
        minimum.y = minimum.y.min(point.y);
        minimum.z = minimum.z.min(point.z);
        maximum.x = maximum.x.max(point.x);
        maximum.y = maximum.y.max(point.y);
        maximum.z = maximum.z.max(point.z);
    }

    if count == 0 {
        None
    } else {
        Some(Bounds3 {
            min: minimum,
            max: maximum,
            center: (minimum + maximum) * 0.5,
            size: maximum - minimum,
        })
    }
}

/// Maximum number of vertices accepted in an agent-authored extrusion profile.
pub const MAX_EXTRUSION_PROFILE_POINTS: usize = 256;

/// A deterministic request to add a cuboid-backed semantic component.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateCuboidComponent {
    pub scene_id: EntityId,
    pub parent_id: EntityId,
    pub component_id: EntityId,
    pub name: String,
    /// Full edge lengths in meters.
    pub size_meters: Vec3,
    pub transform: Transform,
}

/// Result of a committed semantic geometry operation.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AuthoringReceipt {
    pub scene_id: u64,
    pub component_id: u64,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub summary: String,
}

/// Failure while planning or applying a semantic geometry operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthoringError {
    InvalidParameters(String),
    MissingScene(u64),
    Scene(String),
    Project(String),
}

impl fmt::Display for AuthoringError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidParameters(message) => {
                write!(formatter, "invalid authoring parameters: {message}")
            }
            Self::MissingScene(id) => write!(formatter, "scene {id} does not exist"),
            Self::Scene(message) => write!(formatter, "scene authoring failed: {message}"),
            Self::Project(message) => write!(formatter, "project validation failed: {message}"),
        }
    }
}

impl std::error::Error for AuthoringError {}

impl From<SceneError> for AuthoringError {
    fn from(error: SceneError) -> Self {
        Self::Scene(error.to_string())
    }
}

impl From<ProjectError> for AuthoringError {
    fn from(error: ProjectError) -> Self {
        Self::Project(error.to_string())
    }
}

/// Validates a cuboid creation request without changing the source project.
///
/// The candidate is built on a clone and checked against project-wide ID uniqueness.
pub fn preview_create_cuboid_component(
    project: &Project,
    request: &CreateCuboidComponent,
) -> Result<ProjectInspection, AuthoringError> {
    let mut candidate = project.clone();
    apply_create_cuboid_component(&mut candidate, request.clone())?;
    inspect_project(&candidate).map_err(|error| AuthoringError::Project(error.to_string()))
}

/// Atomically creates a mesh-backed component under an existing semantic parent.
///
/// The caller supplies the stable ID. A failed operation leaves the original project
/// byte-for-byte equivalent at the domain-model level.
pub fn apply_create_cuboid_component(
    project: &mut Project,
    request: CreateCuboidComponent,
) -> Result<AuthoringReceipt, AuthoringError> {
    if request.name.trim().is_empty() {
        return Err(AuthoringError::InvalidParameters(
            "component name cannot be empty".into(),
        ));
    }
    if !request.size_meters.is_finite()
        || request.size_meters.x <= 0.0
        || request.size_meters.y <= 0.0
        || request.size_meters.z <= 0.0
    {
        return Err(AuthoringError::InvalidParameters(
            "cuboid dimensions must be finite and positive meters".into(),
        ));
    }
    request
        .transform
        .validate()
        .map_err(|error| AuthoringError::InvalidParameters(error.to_string()))?;

    let mesh = Mesh::cuboid(request.size_meters)
        .map_err(|error| AuthoringError::InvalidParameters(error.to_string()))?;
    let vertex_count = mesh.vertices().len();
    let triangle_count = mesh.triangles().len();

    let mut candidate = project.clone();
    let scene = candidate
        .scene_mut(request.scene_id)
        .ok_or(AuthoringError::MissingScene(request.scene_id.get()))?;
    scene.add_component(
        request.component_id,
        request.parent_id,
        request.name.clone(),
        request.transform,
        mesh,
    )?;
    candidate.validate()?;
    *project = candidate;

    Ok(AuthoringReceipt {
        scene_id: request.scene_id.get(),
        component_id: request.component_id.get(),
        vertex_count,
        triangle_count,
        summary: format!("Created cuboid component '{}'", request.name),
    })
}

/// A deterministic request to extrude a convex polygon into a semantic component.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateExtrudedPolygonComponent {
    pub scene_id: EntityId,
    pub parent_id: EntityId,
    pub component_id: EntityId,
    pub name: String,
    /// Ordered XY profile points in meters. The profile is centered around the local origin.
    pub profile_points_meters: Vec<[f64; 2]>,
    /// Full extrusion depth in meters, centered around local Z = 0.
    pub depth_meters: f64,
    pub transform: Transform,
}

/// Validates an extrusion request without changing the source project.
///
/// The candidate is built on a clone and checked against project-wide ID uniqueness.
pub fn preview_create_extruded_polygon_component(
    project: &Project,
    request: &CreateExtrudedPolygonComponent,
) -> Result<ProjectInspection, AuthoringError> {
    let mut candidate = project.clone();
    apply_create_extruded_polygon_component(&mut candidate, request.clone())?;
    inspect_project(&candidate).map_err(|error| AuthoringError::Project(error.to_string()))
}

/// Atomically extrudes a convex profile and attaches its mesh to an existing semantic parent.
///
/// The caller supplies the stable ID. A failed operation leaves the original project unchanged.
pub fn apply_create_extruded_polygon_component(
    project: &mut Project,
    request: CreateExtrudedPolygonComponent,
) -> Result<AuthoringReceipt, AuthoringError> {
    if request.name.trim().is_empty() {
        return Err(AuthoringError::InvalidParameters(
            "component name cannot be empty".into(),
        ));
    }
    if !(3..=MAX_EXTRUSION_PROFILE_POINTS).contains(&request.profile_points_meters.len()) {
        return Err(AuthoringError::InvalidParameters(format!(
            "extrusion profile must contain between 3 and {MAX_EXTRUSION_PROFILE_POINTS} points"
        )));
    }
    if request
        .profile_points_meters
        .iter()
        .any(|point| !point[0].is_finite() || !point[1].is_finite())
    {
        return Err(AuthoringError::InvalidParameters(
            "extrusion profile coordinates must be finite meters".into(),
        ));
    }
    if !request.depth_meters.is_finite() || request.depth_meters <= 0.0 {
        return Err(AuthoringError::InvalidParameters(
            "extrusion depth must be finite and positive meters".into(),
        ));
    }
    request
        .transform
        .validate()
        .map_err(|error| AuthoringError::InvalidParameters(error.to_string()))?;

    let mesh = Mesh::extruded_polygon_xy(&request.profile_points_meters, request.depth_meters)
        .map_err(|error| AuthoringError::InvalidParameters(error.to_string()))?;
    let vertex_count = mesh.vertices().len();
    let triangle_count = mesh.triangles().len();

    let mut candidate = project.clone();
    let scene = candidate
        .scene_mut(request.scene_id)
        .ok_or(AuthoringError::MissingScene(request.scene_id.get()))?;
    scene.add_component(
        request.component_id,
        request.parent_id,
        request.name.clone(),
        request.transform,
        mesh,
    )?;
    candidate.validate()?;
    *project = candidate;

    Ok(AuthoringReceipt {
        scene_id: request.scene_id.get(),
        component_id: request.component_id.get(),
        vertex_count,
        triangle_count,
        summary: format!(
            "Created extruded polygon component '{}' from {} profile points",
            request.name,
            request.profile_points_meters.len()
        ),
    })
}

/// Camera configuration saved next to each diagnostic render.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct DiagnosticCamera {
    pub target: Vec3,
    pub yaw_radians: f64,
    pub pitch_radians: f64,
    pub distance_meters: f64,
    pub vertical_fov_radians: f64,
}

/// Pixel and geometry statistics without embedding the image buffer.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct DiagnosticRenderStats {
    pub node_count: usize,
    pub mesh_count: usize,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub covered_pixels: usize,
    pub coverage_ratio: f64,
}

/// One deterministic view; its RGBA frame is saved as a separate artifact.
#[derive(Clone, Debug)]
pub struct DiagnosticView {
    pub name: &'static str,
    pub camera: DiagnosticCamera,
    pub stats: DiagnosticRenderStats,
    pub frame: ViewportFrame,
}

/// Renders front, right, top, and three-quarter views using the bounded CPU renderer.
pub fn render_diagnostic_views(
    scene: &Scene,
    width: usize,
    height: usize,
) -> Result<Vec<DiagnosticView>, RenderError> {
    const PRESETS: [(&str, f64, f64); 4] = [
        ("front", 0.0, 0.65),
        ("right", std::f64::consts::FRAC_PI_2, 0.65),
        ("top", 0.0, 1.48),
        ("three-quarter", 0.72, 0.65),
    ];

    let mut views = Vec::with_capacity(PRESETS.len());
    for (name, yaw, pitch) in PRESETS {
        let mut camera = Camera::new();
        camera.frame_scene(scene);
        camera.yaw = yaw;
        camera.pitch = pitch;
        let settings = ViewportSettings {
            width,
            height,
            mode: ViewMode::Solid,
            selected: None,
            show_grid: false,
        };
        let frame = render_scene(scene, &camera, settings)?;
        let pixel_count = width.saturating_mul(height).max(1);
        let stats = DiagnosticRenderStats {
            node_count: frame.stats.node_count,
            mesh_count: frame.stats.mesh_count,
            vertex_count: frame.stats.vertex_count,
            triangle_count: frame.stats.triangle_count,
            covered_pixels: frame.stats.covered_pixels,
            coverage_ratio: frame.stats.covered_pixels as f64 / pixel_count as f64,
        };
        views.push(DiagnosticView {
            name,
            camera: DiagnosticCamera {
                target: camera.target,
                yaw_radians: camera.yaw,
                pitch_radians: camera.pitch,
                distance_meters: camera.distance,
                vertical_fov_radians: camera.vertical_fov,
            },
            stats,
            frame,
        });
    }
    Ok(views)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::{EntityId, Transform};
    use vre_geometry::Mesh;

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero identifier")
    }

    fn fixture_project() -> Project {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(
                id(2),
                "test asset",
                Transform {
                    translation: Vec3::new(2.0, 0.0, 0.0),
                    ..Transform::IDENTITY
                },
            )
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "test component",
                Transform {
                    translation: Vec3::new(0.0, 3.0, 0.0),
                    ..Transform::IDENTITY
                },
                Mesh::cuboid(Vec3::new(1.0, 1.0, 1.0)).expect("cube"),
            )
            .expect("component");
        let mut project = Project::new(id(100), "Inspection fixture").expect("project");
        project.add_scene(scene).expect("scene");
        project
    }

    #[test]
    fn report_preserves_semantics_world_transform_and_geometry_summary() {
        let project = fixture_project();
        let report = inspect_project(&project).expect("inspection");
        assert_eq!(report.schema_version, INSPECTION_SCHEMA_VERSION);
        assert_eq!(report.coordinate_system.up_axis, "Z");
        assert_eq!(report.project.id, 100);
        assert_eq!(report.scenes[0].node_count, 2);
        assert_eq!(report.scenes[0].mesh_count, 1);
        assert_eq!(report.scenes[0].triangle_count, 12);
        assert_eq!(report.scenes[0].nodes[1].parent_id, Some(2));
        assert_eq!(
            report.scenes[0].nodes[1].world_position,
            Vec3::new(2.0, 3.0, 0.0)
        );
        let mesh = report.scenes[0].nodes[1]
            .mesh
            .as_ref()
            .expect("mesh report");
        assert_eq!(mesh.vertex_count, 8);
        assert_eq!(mesh.degenerate_triangle_count, 0);
        let local_bounds = mesh.local_bounds.expect("local bounds");
        let world_bounds = mesh.world_bounds.expect("world bounds");
        assert_eq!(local_bounds.size, Vec3::ONE);
        assert_eq!(world_bounds.center, Vec3::new(2.0, 3.0, 0.0));
        assert_eq!(world_bounds.size, Vec3::ONE);
        assert!((mesh.surface_area_local_square_meters - 6.0).abs() < 1.0e-9);
        assert!((mesh.surface_area_world_square_meters - 6.0).abs() < 1.0e-9);
    }

    #[test]
    fn cuboid_authoring_preview_does_not_mutate_and_apply_commits() {
        let mut project = fixture_project();
        let request = CreateCuboidComponent {
            scene_id: id(1),
            parent_id: id(2),
            component_id: id(4),
            name: "pommel".into(),
            size_meters: Vec3::new(0.12, 0.12, 0.18),
            transform: Transform::IDENTITY,
        };

        let preview = preview_create_cuboid_component(&project, &request).expect("preview");
        assert_eq!(project.scenes()[0].node_count(), 2);
        assert_eq!(preview.scenes[0].node_count, 3);

        let receipt = apply_create_cuboid_component(&mut project, request).expect("apply");
        assert_eq!(receipt.component_id, 4);
        assert_eq!(receipt.vertex_count, 8);
        assert_eq!(receipt.triangle_count, 12);
        assert_eq!(project.scenes()[0].node_count(), 3);
        assert_eq!(
            project.scenes()[0]
                .node(id(4))
                .expect("new component")
                .name(),
            "pommel"
        );
        project.validate().expect("valid project");
    }

    #[test]
    fn failed_authoring_is_atomic_for_duplicate_project_identity() {
        let mut project = fixture_project();
        let before = project.clone();
        let request = CreateCuboidComponent {
            scene_id: id(1),
            parent_id: id(2),
            component_id: id(100),
            name: "duplicate project id".into(),
            size_meters: Vec3::ONE,
            transform: Transform::IDENTITY,
        };
        assert!(apply_create_cuboid_component(&mut project, request).is_err());
        assert_eq!(project, before);
    }

    #[test]
    fn invalid_cuboid_dimensions_are_rejected_without_mutation() {
        let mut project = fixture_project();
        let before = project.clone();
        let request = CreateCuboidComponent {
            scene_id: id(1),
            parent_id: id(2),
            component_id: id(4),
            name: "invalid".into(),
            size_meters: Vec3::new(1.0, 0.0, 1.0),
            transform: Transform::IDENTITY,
        };
        assert!(matches!(
            apply_create_cuboid_component(&mut project, request),
            Err(AuthoringError::InvalidParameters(_))
        ));
        assert_eq!(project, before);
    }

    #[test]
    fn extruded_polygon_authoring_preview_does_not_mutate_and_apply_commits() {
        let mut project = fixture_project();
        let request = CreateExtrudedPolygonComponent {
            scene_id: id(1),
            parent_id: id(2),
            component_id: id(4),
            name: "arched stone trim".into(),
            profile_points_meters: vec![
                [-0.5, -0.5],
                [0.5, -0.5],
                [0.7, 0.2],
                [0.0, 0.7],
                [-0.7, 0.2],
            ],
            depth_meters: 0.08,
            transform: Transform::IDENTITY,
        };

        let preview =
            preview_create_extruded_polygon_component(&project, &request).expect("preview");
        assert_eq!(project.scenes()[0].node_count(), 2);
        assert_eq!(preview.scenes[0].node_count, 3);
        let preview_mesh = preview.scenes[0].nodes[2]
            .mesh
            .as_ref()
            .expect("extruded mesh summary");
        assert_eq!(preview_mesh.vertex_count, 10);
        assert_eq!(preview_mesh.triangle_count, 16);

        let receipt =
            apply_create_extruded_polygon_component(&mut project, request).expect("apply");
        assert_eq!(receipt.component_id, 4);
        assert_eq!(receipt.vertex_count, 10);
        assert_eq!(receipt.triangle_count, 16);
        assert_eq!(project.scenes()[0].node_count(), 3);
        project.validate().expect("valid project");
    }

    #[test]
    fn invalid_extrusion_profile_is_rejected_without_mutation() {
        let mut project = fixture_project();
        let before = project.clone();
        let request = CreateExtrudedPolygonComponent {
            scene_id: id(1),
            parent_id: id(2),
            component_id: id(4),
            name: "invalid profile".into(),
            profile_points_meters: vec![
                [0.0, 0.0],
                [2.0, 0.0],
                [1.0, 1.0],
                [2.0, 2.0],
                [0.0, 2.0],
            ],
            depth_meters: 0.1,
            transform: Transform::IDENTITY,
        };

        assert!(matches!(
            apply_create_extruded_polygon_component(&mut project, request),
            Err(AuthoringError::InvalidParameters(_))
        ));
        assert_eq!(project, before);
    }

    #[test]
    fn extrusion_profile_point_limit_is_enforced_before_mesh_creation() {
        let mut project = fixture_project();
        let before = project.clone();
        let request = CreateExtrudedPolygonComponent {
            scene_id: id(1),
            parent_id: id(2),
            component_id: id(4),
            name: "oversized profile".into(),
            profile_points_meters: vec![[0.0, 0.0]; MAX_EXTRUSION_PROFILE_POINTS + 1],
            depth_meters: 0.1,
            transform: Transform::IDENTITY,
        };

        assert!(matches!(
            apply_create_extruded_polygon_component(&mut project, request),
            Err(AuthoringError::InvalidParameters(_))
        ));
        assert_eq!(project, before);
    }

    #[test]
    fn report_serialization_is_deterministic() {
        let project = fixture_project();
        let first =
            serde_json::to_string(&inspect_project(&project).expect("report")).expect("JSON");
        let second =
            serde_json::to_string(&inspect_project(&project).expect("report")).expect("JSON");
        assert_eq!(first, second);
    }

    #[test]
    fn diagnostic_views_are_bounded_and_include_camera_metadata() {
        let project = fixture_project();
        let views = render_diagnostic_views(&project.scenes()[0], 96, 96).expect("views");
        assert_eq!(
            views.iter().map(|view| view.name).collect::<Vec<_>>(),
            vec!["front", "right", "top", "three-quarter"]
        );
        for view in views {
            assert_eq!(view.frame.width, 96);
            assert_eq!(view.frame.height, 96);
            assert_eq!(view.stats.mesh_count, 1);
            assert!(view.stats.coverage_ratio.is_finite());
            assert!(view.stats.covered_pixels > 0);
            assert!((0.0..=1.0).contains(&view.stats.coverage_ratio));
            assert!(view.camera.distance_meters.is_finite());
        }
    }
}
