//! VRE demo scene and simple OBJ export.

use std::fmt::Write as _;
use vre_core::{EntityId, Transform, Vec3};
use vre_geometry::Mesh;
use vre_scene::Scene;
use vre_project::Project;

fn id(value: u64) -> EntityId {
    EntityId::new(value).expect("demo identifiers are nonzero")
}

/// Builds a multi-component fantasy relic to exercise semantic scene creation.
pub fn build_demo_scene() -> Result<Scene, String> {
    let mut scene = Scene::new(id(1));
    scene
        .add_asset(id(2), "Aether Relic", Transform::IDENTITY)
        .map_err(|error| error.to_string())?;

    let blade = Mesh::extruded_polygon_xy(
        &[
            [-0.15, 0.0],
            [0.15, 0.0],
            [0.115, 0.82],
            [0.0, 1.12],
            [-0.115, 0.82],
        ],
        0.045,
    )
    .map_err(|error| error.to_string())?;
    add_part(
        &mut scene,
        3,
        "blade",
        Transform {
            translation: Vec3::new(0.0, 0.16, 0.0),
            ..Transform::IDENTITY
        },
        blade,
    )?;

    let ridge = Mesh::extruded_polygon_xy(
        &[
            [-0.025, 0.08],
            [0.025, 0.08],
            [0.018, 0.78],
            [0.0, 0.94],
            [-0.018, 0.78],
        ],
        0.012,
    )
    .map_err(|error| error.to_string())?;
    add_part(
        &mut scene,
        4,
        "raised central ridge",
        Transform {
            translation: Vec3::new(0.0, 0.18, 0.028),
            ..Transform::IDENTITY
        },
        ridge,
    )?;

    let guard = Mesh::cuboid(Vec3::new(0.66, 0.105, 0.12)).map_err(|error| error.to_string())?;
    add_part(
        &mut scene,
        5,
        "crossguard",
        Transform {
            translation: Vec3::new(0.0, 0.045, 0.0),
            ..Transform::IDENTITY
        },
        guard,
    )?;

    let guard_gem = Mesh::extruded_polygon_xy(
        &[[-0.055, 0.0], [0.0, 0.075], [0.055, 0.0], [0.0, -0.075]],
        0.025,
    )
    .map_err(|error| error.to_string())?;
    add_part(
        &mut scene,
        6,
        "guard inlay",
        Transform {
            translation: Vec3::new(0.0, 0.105, 0.075),
            ..Transform::IDENTITY
        },
        guard_gem,
    )?;

    let grip = Mesh::cuboid(Vec3::new(0.13, 0.42, 0.105)).map_err(|error| error.to_string())?;
    add_part(
        &mut scene,
        7,
        "grip",
        Transform {
            translation: Vec3::new(0.0, -0.255, 0.0),
            ..Transform::IDENTITY
        },
        grip,
    )?;

    for (index, y) in [-0.10, -0.20, -0.30, -0.40].into_iter().enumerate() {
        let binding =
            Mesh::cuboid(Vec3::new(0.145, 0.018, 0.118)).map_err(|error| error.to_string())?;
        add_part(
            &mut scene,
            8 + index as u64,
            &format!("grip binding {}", index + 1),
            Transform {
                translation: Vec3::new(0.0, y, 0.0),
                ..Transform::IDENTITY
            },
            binding,
        )?;
    }

    let pommel = Mesh::extruded_polygon_xy(
        &[
            [-0.075, -0.035],
            [-0.035, -0.075],
            [0.035, -0.075],
            [0.075, -0.035],
            [0.075, 0.035],
            [0.035, 0.075],
            [-0.035, 0.075],
            [-0.075, 0.035],
        ],
        0.13,
    )
    .map_err(|error| error.to_string())?;
    add_part(
        &mut scene,
        12,
        "octagonal pommel",
        Transform {
            translation: Vec3::new(0.0, -0.52, 0.0),
            ..Transform::IDENTITY
        },
        pommel,
    )?;

    let pommel_inlay = Mesh::extruded_polygon_xy(
        &[
            [-0.035, -0.02],
            [0.0, -0.05],
            [0.035, -0.02],
            [0.035, 0.02],
            [0.0, 0.05],
            [-0.035, 0.02],
        ],
        0.012,
    )
    .map_err(|error| error.to_string())?;
    add_part(
        &mut scene,
        13,
        "pommel medallion",
        Transform {
            translation: Vec3::new(0.0, -0.52, 0.071),
            ..Transform::IDENTITY
        },
        pommel_inlay,
    )?;

    scene.validate().map_err(|error| error.to_string())?;
    Ok(scene)
}

fn add_part(
    scene: &mut Scene,
    raw_id: u64,
    name: &str,
    transform: Transform,
    mesh: Mesh,
) -> Result<(), String> {
    scene
        .add_component(id(raw_id), id(2), name, transform, mesh)
        .map_err(|error| error.to_string())
}

/// Builds a saveable native VRE project containing the demonstration relic.
pub fn build_demo_project() -> Result<Project, String> {
    let mut project = Project::new(id(100), "Aether Relic Demo")
        .map_err(|error| error.to_string())?;
    project
        .add_scene(build_demo_scene()?)
        .map_err(|error| error.to_string())?;
    Ok(project)
}

/// Exports mesh-backed components to a basic Wavefront OBJ file.
pub fn export_obj(scene: &Scene) -> Result<String, String> {
    scene.validate().map_err(|error| error.to_string())?;
    let mut output = String::from("# VRE development OBJ export\n");
    let mut vertex_offset = 1_u64;

    for node in scene.nodes().filter(|node| node.mesh().is_some()) {
        let transform = scene
            .world_transform(node.id())
            .map_err(|error| error.to_string())?;
        let mesh = node
            .mesh()
            .expect("filtered mesh node")
            .transformed_by(transform)
            .map_err(|error| error.to_string())?;
        let safe_name = node
            .name()
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || character == '_' {
                    character
                } else {
                    '_'
                }
            })
            .collect::<String>();
        writeln!(&mut output, "o {safe_name}").map_err(|error| error.to_string())?;
        for vertex in mesh.vertices() {
            writeln!(
                &mut output,
                "v {:.8} {:.8} {:.8}",
                vertex.x, vertex.y, vertex.z
            )
            .map_err(|error| error.to_string())?;
        }
        for triangle in mesh.triangles() {
            writeln!(
                &mut output,
                "f {} {} {}",
                u64::from(triangle[0]) + vertex_offset,
                u64::from(triangle[1]) + vertex_offset,
                u64::from(triangle[2]) + vertex_offset,
            )
            .map_err(|error| error.to_string())?;
        }
        vertex_offset += mesh.vertices().len() as u64;
    }
    Ok(output)
}

/// Returns a concise, agent-friendly scene summary.
pub fn scene_summary(scene: &Scene) -> String {
    let mut output = format!(
        "Scene {}: {} asset(s), {} component(s)\n",
        scene.id(),
        scene.asset_count(),
        scene.component_count(),
    );
    for node in scene.nodes() {
        let geometry = node.mesh().map_or_else(
            || "no mesh".to_owned(),
            |mesh| {
                format!(
                    "{} vertices / {} triangles",
                    mesh.vertices().len(),
                    mesh.triangles().len()
                )
            },
        );
        let _ = writeln!(
            &mut output,
            "- [{}] {} — {}",
            node.id(),
            node.name(),
            geometry
        );
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_scene_is_semantically_structured_and_valid() {
        let scene = build_demo_scene().expect("demo scene");
        assert_eq!(scene.asset_count(), 1);
        assert_eq!(scene.component_count(), 11);
        scene.validate().expect("scene validation");
        assert!(scene.node(id(3)).is_some());
        assert!(scene.node(id(13)).is_some());
    }

    #[test]
    fn demo_project_contains_the_validated_scene() {
        let project = build_demo_project().expect("demo project");
        project.validate().expect("project validation");
        assert_eq!(project.name(), "Aether Relic Demo");
        assert_eq!(project.scenes().len(), 1);
        assert_eq!(project.scenes()[0].component_count(), 11);
    }

    #[test]
    fn obj_export_contains_vertices_faces_and_named_parts() {
        let scene = build_demo_scene().expect("demo scene");
        let obj = export_obj(&scene).expect("OBJ export");
        assert!(obj.contains("o blade"));
        assert!(obj.contains("o crossguard"));
        assert!(obj.contains("\nv "));
        assert!(obj.contains("\nf "));
    }
}
