//! Versioned native project document and safe file storage.

use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use vre_core::EntityId;
use vre_scene::{Scene, SceneError};

/// Native VRE document format identifier.
pub const PROJECT_FORMAT: &str = "VRE_PROJECT";

/// Current native project schema version.
pub const PROJECT_SCHEMA_VERSION: u32 = 1;

/// Maximum accepted uncompressed project JSON size (256 MiB).
pub const MAX_PROJECT_FILE_BYTES: u64 = 256 * 1024 * 1024;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// An editable VRE project containing one or more semantic scenes.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    id: EntityId,
    name: String,
    scenes: Vec<Scene>,
}

impl Project {
    /// Creates an empty project.
    pub fn new(id: EntityId, name: impl Into<String>) -> Result<Self, ProjectError> {
        let project = Self {
            id,
            name: name.into(),
            scenes: Vec::new(),
        };
        project.validate()?;
        Ok(project)
    }

    /// Stable project identifier.
    #[must_use]
    pub const fn id(&self) -> EntityId {
        self.id
    }

    /// Project display name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Scenes in stable project order.
    #[must_use]
    pub fn scenes(&self) -> &[Scene] {
        &self.scenes
    }

    /// Returns a scene by stable identifier.
    #[must_use]
    pub fn scene(&self, id: EntityId) -> Option<&Scene> {
        self.scenes.iter().find(|scene| scene.id() == id)
    }

    /// Returns a mutable scene by stable identifier.
    ///
    /// Callers that need project-wide identity guarantees should validate the project
    /// after editing, or perform the edit on a clone and commit it atomically.
    pub fn scene_mut(&mut self, id: EntityId) -> Option<&mut Scene> {
        self.scenes.iter_mut().find(|scene| scene.id() == id)
    }

    /// Adds a scene if all project-wide identities remain unique.
    pub fn add_scene(&mut self, scene: Scene) -> Result<(), ProjectError> {
        self.scenes.push(scene);
        if let Err(error) = self.validate() {
            self.scenes.pop();
            return Err(error);
        }
        Ok(())
    }

    /// Validates scene structure and project-wide identifier uniqueness.
    pub fn validate(&self) -> Result<(), ProjectError> {
        if self.name.trim().is_empty() {
            return Err(ProjectError::InvalidName);
        }

        let mut identifiers = BTreeSet::new();
        if !identifiers.insert(self.id) {
            return Err(ProjectError::DuplicateIdentifier(self.id));
        }

        for scene in &self.scenes {
            scene
                .validate()
                .map_err(|error| ProjectError::InvalidScene(error.to_string()))?;
            if !identifiers.insert(scene.id()) {
                return Err(ProjectError::DuplicateIdentifier(scene.id()));
            }
            for node in scene.nodes() {
                if !identifiers.insert(node.id()) {
                    return Err(ProjectError::DuplicateIdentifier(node.id()));
                }
            }
        }
        Ok(())
    }

    /// Builds a bounded summary suitable for agent context.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "Project {}: {} ({} scene(s))",
            self.id,
            self.name,
            self.scenes.len()
        )
    }
}

/// Project loading, saving, or validation failure.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectError {
    /// Project names must contain at least one non-whitespace character.
    InvalidName,
    /// An identifier is repeated across project, scenes, or nodes.
    DuplicateIdentifier(EntityId),
    /// A contained scene failed validation.
    InvalidScene(String),
    /// File format marker is not a VRE project.
    InvalidFormat,
    /// The file uses a schema version this build does not support.
    UnsupportedSchemaVersion(u32),
    /// The input or output file exceeds the configured size limit.
    FileTooLarge,
    /// The supplied path has no file name.
    InvalidPath,
    /// File-system operation failed.
    Io(String),
    /// Project JSON could not be encoded or decoded.
    Serialization(String),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => formatter.write_str("project name cannot be empty"),
            Self::DuplicateIdentifier(id) => {
                write!(
                    formatter,
                    "identifier {id} is used more than once in this project"
                )
            }
            Self::InvalidScene(message) => write!(formatter, "invalid scene: {message}"),
            Self::InvalidFormat => formatter.write_str("file is not a VRE project"),
            Self::UnsupportedSchemaVersion(version) => {
                write!(
                    formatter,
                    "unsupported VRE project schema version {version}"
                )
            }
            Self::FileTooLarge => {
                write!(
                    formatter,
                    "project file exceeds the {MAX_PROJECT_FILE_BYTES}-byte limit"
                )
            }
            Self::InvalidPath => formatter.write_str("project path must include a file name"),
            Self::Io(message) => write!(formatter, "project file operation failed: {message}"),
            Self::Serialization(message) => {
                write!(formatter, "project serialization failed: {message}")
            }
        }
    }
}

impl std::error::Error for ProjectError {}

impl From<SceneError> for ProjectError {
    fn from(value: SceneError) -> Self {
        Self::InvalidScene(value.to_string())
    }
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct ProjectWriteDocument<'a> {
    format: &'static str,
    schema_version: u32,
    project_id: EntityId,
    name: &'a str,
    scenes: &'a [Scene],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectReadDocument {
    format: String,
    schema_version: u32,
    project_id: EntityId,
    name: String,
    scenes: Vec<Scene>,
}

/// Reads and writes native VRE project files.
pub struct ProjectStore;

impl ProjectStore {
    /// Saves a project using a temporary file followed by a platform-aware replacement.
    ///
    /// The project is validated and serialized fully before the destination is replaced.
    /// On Unix-like systems rename is atomic. On Windows the previous file is retained as
    /// a temporary backup until the new file has been moved into place.
    pub fn save(path: impl AsRef<Path>, project: &Project) -> Result<(), ProjectError> {
        project.validate()?;
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let file_name = path.file_name().ok_or(ProjectError::InvalidPath)?;

        let document = ProjectWriteDocument {
            format: PROJECT_FORMAT,
            schema_version: PROJECT_SCHEMA_VERSION,
            project_id: project.id,
            name: &project.name,
            scenes: &project.scenes,
        };
        let bytes = serde_json::to_vec_pretty(&document)
            .map_err(|error| ProjectError::Serialization(error.to_string()))?;
        if bytes.len() as u64 > MAX_PROJECT_FILE_BYTES {
            return Err(ProjectError::FileTooLarge);
        }

        fs::create_dir_all(parent).map_err(io_error)?;
        let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_name = format!(
            ".{}.tmp-{}-{counter}",
            file_name.to_string_lossy(),
            std::process::id()
        );
        let temp_path = parent.join(temp_name);

        let write_result = write_temp_file(&temp_path, &bytes);
        if let Err(error) = write_result {
            let _ = fs::remove_file(&temp_path);
            return Err(error);
        }

        if let Err(error) = replace_file(&temp_path, path) {
            let _ = fs::remove_file(&temp_path);
            return Err(io_error(error));
        }

        #[cfg(unix)]
        if let Ok(directory) = File::open(parent) {
            let _ = directory.sync_all();
        }

        Ok(())
    }

    /// Loads, decodes, and validates a native VRE project.
    pub fn load(path: impl AsRef<Path>) -> Result<Project, ProjectError> {
        let file = File::open(path).map_err(io_error)?;
        let mut bytes = Vec::new();
        file.take(MAX_PROJECT_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(io_error)?;
        if bytes.len() as u64 > MAX_PROJECT_FILE_BYTES {
            return Err(ProjectError::FileTooLarge);
        }

        let document: ProjectReadDocument = serde_json::from_slice(&bytes)
            .map_err(|error| ProjectError::Serialization(error.to_string()))?;
        if document.format != PROJECT_FORMAT {
            return Err(ProjectError::InvalidFormat);
        }
        if document.schema_version != PROJECT_SCHEMA_VERSION {
            return Err(ProjectError::UnsupportedSchemaVersion(
                document.schema_version,
            ));
        }

        let project = Project {
            id: document.project_id,
            name: document.name,
            scenes: document.scenes,
        };
        project.validate()?;
        Ok(project)
    }
}

fn write_temp_file(path: &Path, bytes: &[u8]) -> Result<(), ProjectError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(io_error)?;
    file.write_all(bytes).map_err(io_error)?;
    file.sync_all().map_err(io_error)
}

fn io_error(error: std::io::Error) -> ProjectError {
    ProjectError::Io(error.to_string())
}

#[cfg(not(windows))]
fn replace_file(temp: &Path, destination: &Path) -> std::io::Result<()> {
    fs::rename(temp, destination)
}

#[cfg(windows)]
fn replace_file(temp: &Path, destination: &Path) -> std::io::Result<()> {
    let file_name = destination
        .file_name()
        .ok_or_else(|| std::io::Error::other("destination has no file name"))?;
    let backup_name = format!(
        ".{}.backup-{}",
        file_name.to_string_lossy(),
        std::process::id()
    );
    let backup_path: PathBuf = destination
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(backup_name);

    if backup_path.exists() {
        fs::remove_file(&backup_path)?;
    }
    let had_destination = destination.exists();
    if had_destination {
        fs::rename(destination, &backup_path)?;
    }

    if let Err(error) = fs::rename(temp, destination) {
        if had_destination {
            let _ = fs::rename(&backup_path, destination);
        }
        return Err(error);
    }

    if had_destination {
        fs::remove_file(backup_path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use vre_core::{Transform, Vec3};
    use vre_geometry::Mesh;
    use vre_scene::Scene;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero identifier")
    }

    fn sample_project(name: &str) -> Project {
        let mut scene = Scene::new(id(10));
        scene
            .add_asset(id(11), "Aether Relic", Transform::IDENTITY)
            .expect("asset");
        scene
            .add_component(
                id(12),
                id(11),
                "blade",
                Transform::IDENTITY,
                Mesh::cuboid(Vec3::new(0.2, 1.0, 0.04)).expect("mesh"),
            )
            .expect("component");

        let mut project = Project::new(id(1), name).expect("project");
        project.add_scene(scene).expect("scene");
        project
    }

    fn temp_project_path() -> PathBuf {
        let number = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("vre-project-{}-{number}.vre", std::process::id()))
    }

    #[test]
    fn project_round_trip_preserves_scene_and_geometry() {
        let path = temp_project_path();
        let original = sample_project("Round-trip asset");
        ProjectStore::save(&path, &original).expect("save");
        let loaded = ProjectStore::load(&path).expect("load");
        assert_eq!(loaded, original);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn saving_twice_replaces_the_existing_project_file() {
        let path = temp_project_path();
        let first = sample_project("First revision");
        let second = sample_project("Second revision");
        ProjectStore::save(&path, &first).expect("first save");
        ProjectStore::save(&path, &second).expect("replacement save");
        let loaded = ProjectStore::load(&path).expect("load replacement");
        assert_eq!(loaded.name(), "Second revision");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn project_wide_duplicate_identifiers_are_rejected() {
        let mut scene = Scene::new(id(10));
        scene
            .add_asset(id(10), "duplicate scene id", Transform::IDENTITY)
            .expect("scene accepts local node id");

        let mut project = Project::new(id(1), "invalid").expect("project");
        assert!(matches!(
            project.add_scene(scene),
            Err(ProjectError::DuplicateIdentifier(value)) if value == id(10)
        ));
        assert!(project.scenes().is_empty());
    }

    #[test]
    fn unsupported_schema_versions_are_rejected() {
        let path = temp_project_path();
        fs::write(
            &path,
            r#"{"format":"VRE_PROJECT","schema_version":999,"project_id":1,"name":"x","scenes":[]}"#,
        )
        .expect("write fixture");
        assert_eq!(
            ProjectStore::load(&path),
            Err(ProjectError::UnsupportedSchemaVersion(999))
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn wrong_document_format_is_rejected() {
        let path = temp_project_path();
        fs::write(
            &path,
            r#"{"format":"NOT_VRE","schema_version":1,"project_id":1,"name":"x","scenes":[]}"#,
        )
        .expect("write fixture");
        assert_eq!(ProjectStore::load(&path), Err(ProjectError::InvalidFormat));
        let _ = fs::remove_file(path);
    }
}
