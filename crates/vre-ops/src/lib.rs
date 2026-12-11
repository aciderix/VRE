//! Typed scene operations with an in-memory undo/redo history.

use std::fmt;

use vre_core::{EntityId, Transform, Vec3};
use vre_scene::{Scene, SceneError};

/// A semantic edit applied to a scene.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneOperation {
    /// Moves a node in its parent's local coordinate system.
    Translate { target: EntityId, delta: Vec3 },
    /// Changes a node's display and semantic name.
    Rename { target: EntityId, name: String },
    /// Replaces a node's complete local transform.
    SetTransform {
        target: EntityId,
        transform: Transform,
    },
}

/// Result of a successfully committed operation.
#[derive(Clone, Debug, PartialEq)]
pub struct OperationReceipt {
    /// Short human-readable summary.
    pub summary: String,
    /// Stable IDs affected by this operation.
    pub affected_nodes: Vec<EntityId>,
}

/// Operation engine failure.
#[derive(Clone, Debug, PartialEq)]
pub enum OperationError {
    /// The target node could not be found or inspected.
    Scene(String),
    /// Numeric input is invalid.
    InvalidParameters(String),
    /// There is no operation to undo.
    NothingToUndo,
    /// There is no operation to redo.
    NothingToRedo,
}

impl fmt::Display for OperationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scene(message) => write!(formatter, "scene operation failed: {message}"),
            Self::InvalidParameters(message) => {
                write!(formatter, "invalid operation parameters: {message}")
            }
            Self::NothingToUndo => formatter.write_str("there is no operation to undo"),
            Self::NothingToRedo => formatter.write_str("there is no operation to redo"),
        }
    }
}

impl std::error::Error for OperationError {}

impl From<SceneError> for OperationError {
    fn from(value: SceneError) -> Self {
        Self::Scene(value.to_string())
    }
}

#[derive(Clone, Debug)]
enum UndoToken {
    Transform {
        target: EntityId,
        previous: Transform,
    },
    Name {
        target: EntityId,
        previous: String,
    },
}

impl UndoToken {
    fn restore(self, scene: &mut Scene) -> Result<(), OperationError> {
        match self {
            Self::Transform { target, previous } => {
                *scene.node_mut(target)?.transform_mut() = previous;
            }
            Self::Name { target, previous } => {
                *scene.node_mut(target)?.name_mut() = previous;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct HistoryEntry {
    operation: SceneOperation,
    undo: UndoToken,
}

/// Applies semantic operations and maintains a local undo/redo stack.
///
/// The initial implementation is deliberately in-memory. Durable, branchable history
/// will be connected to the native project format in a later milestone.
#[derive(Clone, Debug, Default)]
pub struct OperationEngine {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<SceneOperation>,
}

impl OperationEngine {
    /// Creates an empty operation history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of operations that can currently be undone.
    #[must_use]
    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }

    /// Number of operations that can currently be redone.
    #[must_use]
    pub fn redo_depth(&self) -> usize {
        self.redo_stack.len()
    }

    /// Validates and commits an operation. A new edit clears the redo branch.
    pub fn apply(
        &mut self,
        scene: &mut Scene,
        operation: SceneOperation,
    ) -> Result<OperationReceipt, OperationError> {
        self.apply_internal(scene, operation, true)
    }

    fn apply_internal(
        &mut self,
        scene: &mut Scene,
        operation: SceneOperation,
        clear_redo: bool,
    ) -> Result<OperationReceipt, OperationError> {
        let (receipt, undo) = match &operation {
            SceneOperation::Translate { target, delta } => {
                if !delta.is_finite() {
                    return Err(OperationError::InvalidParameters(
                        "translation must be finite".into(),
                    ));
                }
                let node = scene.node(*target).ok_or_else(|| {
                    OperationError::Scene(format!("node {target} does not exist"))
                })?;
                let previous = node.transform();
                let mut next = previous;
                next.translation += *delta;
                next.validate()
                    .map_err(|error| OperationError::InvalidParameters(error.to_string()))?;
                scene.node_mut(*target)?.transform_mut().translation = next.translation;
                (
                    OperationReceipt {
                        summary: format!("Translated node {target}"),
                        affected_nodes: vec![*target],
                    },
                    UndoToken::Transform {
                        target: *target,
                        previous,
                    },
                )
            }
            SceneOperation::Rename { target, name } => {
                if name.trim().is_empty() {
                    return Err(OperationError::InvalidParameters(
                        "name cannot be empty".into(),
                    ));
                }
                let previous = scene
                    .node(*target)
                    .ok_or_else(|| OperationError::Scene(format!("node {target} does not exist")))?
                    .name()
                    .to_owned();
                *scene.node_mut(*target)?.name_mut() = name.clone();
                (
                    OperationReceipt {
                        summary: format!("Renamed node {target}"),
                        affected_nodes: vec![*target],
                    },
                    UndoToken::Name {
                        target: *target,
                        previous,
                    },
                )
            }
            SceneOperation::SetTransform { target, transform } => {
                transform
                    .validate()
                    .map_err(|error| OperationError::InvalidParameters(error.to_string()))?;
                let previous = scene
                    .node(*target)
                    .ok_or_else(|| OperationError::Scene(format!("node {target} does not exist")))?
                    .transform();
                *scene.node_mut(*target)?.transform_mut() = *transform;
                (
                    OperationReceipt {
                        summary: format!("Updated transform for node {target}"),
                        affected_nodes: vec![*target],
                    },
                    UndoToken::Transform {
                        target: *target,
                        previous,
                    },
                )
            }
        };

        if let Err(error) = scene.validate() {
            undo.clone().restore(scene)?;
            return Err(OperationError::Scene(error.to_string()));
        }

        self.undo_stack.push(HistoryEntry { operation, undo });
        if clear_redo {
            self.redo_stack.clear();
        }
        Ok(receipt)
    }

    /// Reverts the most recent committed operation.
    pub fn undo_last(&mut self, scene: &mut Scene) -> Result<OperationReceipt, OperationError> {
        let entry = self.undo_stack.pop().ok_or(OperationError::NothingToUndo)?;
        let affected_nodes = match &entry.operation {
            SceneOperation::Translate { target, .. }
            | SceneOperation::Rename { target, .. }
            | SceneOperation::SetTransform { target, .. } => vec![*target],
        };
        entry.undo.restore(scene)?;
        scene
            .validate()
            .map_err(|error| OperationError::Scene(error.to_string()))?;
        self.redo_stack.push(entry.operation);
        Ok(OperationReceipt {
            summary: "Reverted the most recent operation".into(),
            affected_nodes,
        })
    }

    /// Reapplies the most recently undone operation.
    pub fn redo_last(&mut self, scene: &mut Scene) -> Result<OperationReceipt, OperationError> {
        let operation = self.redo_stack.pop().ok_or(OperationError::NothingToRedo)?;
        self.apply_internal(scene, operation, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::Transform;
    use vre_geometry::Mesh;
    use vre_scene::Scene;

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero ID")
    }

    fn sample_scene() -> Scene {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(id(2), "asset", Transform::IDENTITY)
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "blade",
                Transform::IDENTITY,
                Mesh::cuboid(Vec3::new(1.0, 1.0, 0.1)).expect("mesh"),
            )
            .expect("component");
        scene
    }

    #[test]
    fn translate_can_be_undone_and_redone() {
        let mut scene = sample_scene();
        let mut engine = OperationEngine::new();
        engine
            .apply(
                &mut scene,
                SceneOperation::Translate {
                    target: id(3),
                    delta: Vec3::new(1.0, 2.0, 3.0),
                },
            )
            .expect("translate");
        assert_eq!(
            scene.node(id(3)).expect("node").transform().translation,
            Vec3::new(1.0, 2.0, 3.0)
        );
        engine.undo_last(&mut scene).expect("undo");
        assert_eq!(
            scene.node(id(3)).expect("node").transform(),
            Transform::IDENTITY
        );
        engine.redo_last(&mut scene).expect("redo");
        assert_eq!(
            scene.node(id(3)).expect("node").transform().translation,
            Vec3::new(1.0, 2.0, 3.0)
        );
    }

    #[test]
    fn new_edit_clears_redo_history() {
        let mut scene = sample_scene();
        let mut engine = OperationEngine::new();
        engine
            .apply(
                &mut scene,
                SceneOperation::Rename {
                    target: id(3),
                    name: "edge".into(),
                },
            )
            .expect("rename");
        engine.undo_last(&mut scene).expect("undo");
        engine
            .apply(
                &mut scene,
                SceneOperation::Rename {
                    target: id(3),
                    name: "blade".into(),
                },
            )
            .expect("rename");
        assert_eq!(engine.redo_depth(), 0);
    }

    #[test]
    fn invalid_rename_does_not_change_scene() {
        let mut scene = sample_scene();
        let mut engine = OperationEngine::new();
        let result = engine.apply(
            &mut scene,
            SceneOperation::Rename {
                target: id(3),
                name: "  ".into(),
            },
        );
        assert!(matches!(result, Err(OperationError::InvalidParameters(_))));
        assert_eq!(scene.node(id(3)).expect("node").name(), "blade");
        assert_eq!(engine.undo_depth(), 0);
    }

    #[test]
    fn unknown_targets_are_rejected_without_history() {
        let mut scene = sample_scene();
        let mut engine = OperationEngine::new();
        let result = engine.apply(
            &mut scene,
            SceneOperation::Translate {
                target: id(99),
                delta: Vec3::ONE,
            },
        );
        assert!(result.is_err());
        assert_eq!(engine.undo_depth(), 0);
    }
}
