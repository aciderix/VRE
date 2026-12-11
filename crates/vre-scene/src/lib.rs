//! Semantic scene graph with stable node identities and validated relationships.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use vre_core::{EntityId, Mat4, Transform, TransformError};
use vre_geometry::{GeometryError, Mesh};

/// Semantic role of a node in the scene graph.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum NodeKind {
    /// Top-level authored or reconstructed object.
    Asset,
    /// Named, independently editable component of an asset.
    Component,
}

/// A named scene node. Mesh geometry is optional for organizational asset nodes.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneNode {
    id: EntityId,
    name: String,
    kind: NodeKind,
    parent: Option<EntityId>,
    transform: Transform,
    mesh: Option<Mesh>,
}

impl SceneNode {
    /// Creates a node value. Structural validation occurs when it is inserted into a scene.
    #[must_use]
    pub fn new(
        id: EntityId,
        name: impl Into<String>,
        kind: NodeKind,
        parent: Option<EntityId>,
        transform: Transform,
        mesh: Option<Mesh>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            kind,
            parent,
            transform,
            mesh,
        }
    }

    /// Stable node identifier.
    #[must_use]
    pub const fn id(&self) -> EntityId {
        self.id
    }

    /// Human-readable semantic name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Node role.
    #[must_use]
    pub const fn kind(&self) -> NodeKind {
        self.kind
    }

    /// Parent node ID.
    #[must_use]
    pub const fn parent(&self) -> Option<EntityId> {
        self.parent
    }

    /// Local transform.
    #[must_use]
    pub const fn transform(&self) -> Transform {
        self.transform
    }

    /// Optional local mesh.
    #[must_use]
    pub fn mesh(&self) -> Option<&Mesh> {
        self.mesh.as_ref()
    }

    /// Mutable local transform for validated domain operations.
    pub fn transform_mut(&mut self) -> &mut Transform {
        &mut self.transform
    }

    /// Mutable semantic name for validated domain operations.
    pub fn name_mut(&mut self) -> &mut String {
        &mut self.name
    }
}

mod node_map {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::{EntityId, SceneNode};

    pub fn serialize<S>(
        nodes: &BTreeMap<EntityId, SceneNode>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        nodes.values().collect::<Vec<_>>().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<BTreeMap<EntityId, SceneNode>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let nodes = Vec::<SceneNode>::deserialize(deserializer)?;
        let mut result = BTreeMap::new();
        for node in nodes {
            let id = node.id();
            if result.insert(id, node).is_some() {
                return Err(serde::de::Error::custom(format!(
                    "duplicate scene node identifier {id}"
                )));
            }
        }
        Ok(result)
    }
}

/// Scene graph and its project-stable identity.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    id: EntityId,
    #[serde(with = "node_map")]
    nodes: BTreeMap<EntityId, SceneNode>,
}

/// Scene insertion or validation failure.
#[derive(Clone, Debug, PartialEq)]
pub enum SceneError {
    /// A node ID is already present.
    DuplicateNode(EntityId),
    /// The requested node does not exist.
    MissingNode(EntityId),
    /// A component parent must already exist and be an asset or component.
    InvalidParent(EntityId),
    /// An asset must be a root node.
    AssetCannotHaveParent,
    /// A name must contain at least one non-whitespace character.
    EmptyName,
    /// The transform failed validation.
    InvalidTransform(String),
    /// A mesh failed validation.
    InvalidMesh(String),
    /// Parent relationships contain a cycle.
    HierarchyCycle(EntityId),
    /// A node cannot be removed while it still has children.
    NodeHasChildren(EntityId),
}

impl fmt::Display for SceneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateNode(id) => write!(formatter, "node {id} already exists"),
            Self::MissingNode(id) => write!(formatter, "node {id} does not exist"),
            Self::InvalidParent(id) => write!(formatter, "node {id} cannot be used as a parent"),
            Self::AssetCannotHaveParent => formatter.write_str("asset nodes must be scene roots"),
            Self::EmptyName => formatter.write_str("node name cannot be empty"),
            Self::InvalidTransform(message) => {
                write!(formatter, "invalid node transform: {message}")
            }
            Self::InvalidMesh(message) => write!(formatter, "invalid node mesh: {message}"),
            Self::HierarchyCycle(id) => {
                write!(formatter, "hierarchy contains a cycle at node {id}")
            }
            Self::NodeHasChildren(id) => {
                write!(
                    formatter,
                    "node {id} cannot be removed while it has children"
                )
            }
        }
    }
}

impl std::error::Error for SceneError {}

impl From<TransformError> for SceneError {
    fn from(value: TransformError) -> Self {
        Self::InvalidTransform(value.to_string())
    }
}

impl From<GeometryError> for SceneError {
    fn from(value: GeometryError) -> Self {
        Self::InvalidMesh(value.to_string())
    }
}

impl Scene {
    /// Creates an empty scene with a stable identifier.
    #[must_use]
    pub fn new(id: EntityId) -> Self {
        Self {
            id,
            nodes: BTreeMap::new(),
        }
    }

    /// Scene identifier.
    #[must_use]
    pub const fn id(&self) -> EntityId {
        self.id
    }

    /// Inserts a top-level asset node.
    pub fn add_asset(
        &mut self,
        id: EntityId,
        name: impl Into<String>,
        transform: Transform,
    ) -> Result<(), SceneError> {
        self.insert_node(SceneNode::new(
            id,
            name,
            NodeKind::Asset,
            None,
            transform,
            None,
        ))
    }

    /// Inserts a mesh-backed component under an existing asset or component.
    pub fn add_component(
        &mut self,
        id: EntityId,
        parent: EntityId,
        name: impl Into<String>,
        transform: Transform,
        mesh: Mesh,
    ) -> Result<(), SceneError> {
        self.insert_node(SceneNode::new(
            id,
            name,
            NodeKind::Component,
            Some(parent),
            transform,
            Some(mesh),
        ))
    }

    /// Inserts a prebuilt node after checking its structural invariants.
    pub fn insert_node(&mut self, node: SceneNode) -> Result<(), SceneError> {
        if self.nodes.contains_key(&node.id) {
            return Err(SceneError::DuplicateNode(node.id));
        }
        if node.name.trim().is_empty() {
            return Err(SceneError::EmptyName);
        }
        node.transform.validate()?;
        if let Some(mesh) = &node.mesh {
            mesh.validate()?;
        }
        match node.kind {
            NodeKind::Asset if node.parent.is_some() => {
                return Err(SceneError::AssetCannotHaveParent);
            }
            NodeKind::Asset => {}
            NodeKind::Component => {
                let parent = node.parent.ok_or(SceneError::InvalidParent(node.id))?;
                let parent_node = self
                    .nodes
                    .get(&parent)
                    .ok_or(SceneError::MissingNode(parent))?;
                if !matches!(parent_node.kind, NodeKind::Asset | NodeKind::Component) {
                    return Err(SceneError::InvalidParent(parent));
                }
            }
        }
        self.nodes.insert(node.id, node);
        Ok(())
    }

    /// Returns a node by stable ID.
    #[must_use]
    pub fn node(&self, id: EntityId) -> Option<&SceneNode> {
        self.nodes.get(&id)
    }

    /// Returns a mutable node by stable ID.
    pub fn node_mut(&mut self, id: EntityId) -> Result<&mut SceneNode, SceneError> {
        self.nodes.get_mut(&id).ok_or(SceneError::MissingNode(id))
    }

    /// Removes a leaf node and returns its semantic data.
    ///
    /// Refusing to remove a parent prevents accidental loss of its component subtree.
    pub fn remove_node(&mut self, id: EntityId) -> Result<SceneNode, SceneError> {
        if !self.nodes.contains_key(&id) {
            return Err(SceneError::MissingNode(id));
        }
        if self.nodes.values().any(|node| node.parent == Some(id)) {
            return Err(SceneError::NodeHasChildren(id));
        }
        self.nodes.remove(&id).ok_or(SceneError::MissingNode(id))
    }

    /// Iterates nodes in stable ID order.
    pub fn nodes(&self) -> impl Iterator<Item = &SceneNode> {
        self.nodes.values()
    }

    /// Iterates direct children of a node.
    pub fn children(&self, parent: EntityId) -> impl Iterator<Item = &SceneNode> {
        self.nodes
            .values()
            .filter(move |node| node.parent == Some(parent))
    }

    /// Number of nodes in the scene.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of top-level assets.
    #[must_use]
    pub fn asset_count(&self) -> usize {
        self.nodes
            .values()
            .filter(|node| node.kind == NodeKind::Asset)
            .count()
    }

    /// Number of component nodes.
    #[must_use]
    pub fn component_count(&self) -> usize {
        self.nodes
            .values()
            .filter(|node| node.kind == NodeKind::Component)
            .count()
    }

    /// Resolves the node's complete world transform as an affine matrix.
    ///
    /// Keeping this as a matrix preserves shear produced by combinations of parent
    /// non-uniform scale and child rotation. A TRS tuple cannot represent that result.
    pub fn world_transform(&self, id: EntityId) -> Result<Mat4, SceneError> {
        let mut chain = Vec::new();
        let mut cursor = Some(id);

        while let Some(node_id) = cursor {
            let node = self
                .nodes
                .get(&node_id)
                .ok_or(SceneError::MissingNode(node_id))?;
            chain.push(node.transform);
            cursor = node.parent;
            if chain.len() > self.nodes.len() {
                return Err(SceneError::HierarchyCycle(node_id));
            }
        }

        let mut world = Mat4::IDENTITY;
        for local in chain.into_iter().rev() {
            let local_matrix = local.to_matrix()?;
            world = world.multiply(local_matrix);
        }

        if !world.is_valid() {
            return Err(SceneError::InvalidTransform(
                "composed world matrix is not finite and affine".to_owned(),
            ));
        }
        Ok(world)
    }

    /// Rechecks the complete hierarchy and all attached meshes.
    pub fn validate(&self) -> Result<(), SceneError> {
        for node in self.nodes.values() {
            if node.name.trim().is_empty() {
                return Err(SceneError::EmptyName);
            }
            node.transform.validate()?;
            if let Some(mesh) = &node.mesh {
                mesh.validate()?;
            }
            match node.kind {
                NodeKind::Asset if node.parent.is_some() => {
                    return Err(SceneError::AssetCannotHaveParent);
                }
                NodeKind::Asset => {}
                NodeKind::Component => {
                    let parent = node.parent.ok_or(SceneError::InvalidParent(node.id))?;
                    let parent_node = self
                        .nodes
                        .get(&parent)
                        .ok_or(SceneError::MissingNode(parent))?;
                    if !matches!(parent_node.kind, NodeKind::Asset | NodeKind::Component) {
                        return Err(SceneError::InvalidParent(parent));
                    }
                }
            }
            let mut visited = BTreeSet::new();
            let mut cursor = node.parent;
            while let Some(parent) = cursor {
                if parent == node.id || !visited.insert(parent) {
                    return Err(SceneError::HierarchyCycle(node.id));
                }
                cursor = self.nodes.get(&parent).and_then(SceneNode::parent);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vre_core::Vec3;
    use vre_geometry::Mesh;

    fn id(value: u64) -> EntityId {
        EntityId::new(value).expect("nonzero ID")
    }

    #[test]
    fn scene_accepts_asset_with_mesh_component() {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(id(2), "relic", Transform::IDENTITY)
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "blade",
                Transform::IDENTITY,
                Mesh::cuboid(Vec3::ONE).expect("mesh"),
            )
            .expect("component");
        scene.validate().expect("valid scene");
        assert_eq!(scene.asset_count(), 1);
        assert_eq!(scene.component_count(), 1);
    }

    #[test]
    fn component_requires_existing_parent() {
        let mut scene = Scene::new(id(1));
        let result = scene.add_component(
            id(3),
            id(2),
            "part",
            Transform::IDENTITY,
            Mesh::cuboid(Vec3::ONE).expect("mesh"),
        );
        assert!(matches!(result, Err(SceneError::MissingNode(_))));
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(id(2), "first", Transform::IDENTITY)
            .expect("first");
        assert_eq!(
            scene.add_asset(id(2), "second", Transform::IDENTITY),
            Err(SceneError::DuplicateNode(id(2)))
        );
    }

    #[test]
    fn world_transform_composes_parent_and_child() {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(
                id(2),
                "asset",
                Transform {
                    translation: Vec3::new(1.0, 0.0, 0.0),
                    ..Transform::IDENTITY
                },
            )
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "part",
                Transform {
                    translation: Vec3::new(0.0, 2.0, 0.0),
                    ..Transform::IDENTITY
                },
                Mesh::cuboid(Vec3::ONE).expect("mesh"),
            )
            .expect("part");

        let world = scene.world_transform(id(3)).expect("world transform");
        assert_eq!(world.transform_point(Vec3::ZERO), Vec3::new(1.0, 2.0, 0.0));
    }

    #[test]
    fn world_transform_preserves_shear_from_parent_scale_and_child_rotation() {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(
                id(2),
                "scaled parent",
                Transform {
                    scale: Vec3::new(2.0, 1.0, 1.0),
                    ..Transform::IDENTITY
                },
            )
            .expect("parent");
        scene
            .add_component(
                id(3),
                id(2),
                "rotated child",
                Transform {
                    rotation: vre_core::Quat::from_axis_angle(
                        Vec3::new(0.0, 0.0, 1.0),
                        std::f64::consts::FRAC_PI_2,
                    )
                    .expect("rotation"),
                    ..Transform::IDENTITY
                },
                Mesh::cuboid(Vec3::ONE).expect("mesh"),
            )
            .expect("child");

        let world = scene.world_transform(id(3)).expect("world matrix");
        let transformed = world.transform_point(Vec3::new(1.0, 0.0, 0.0));
        assert!(transformed.x.abs() < 1.0e-10);
        assert!((transformed.y - 1.0).abs() < 1.0e-10);
    }
    #[test]
    fn remove_node_refuses_parents_and_removes_leaves() {
        let mut scene = Scene::new(id(1));
        scene
            .add_asset(id(2), "root", Transform::IDENTITY)
            .expect("asset");
        scene
            .add_component(
                id(3),
                id(2),
                "child",
                Transform::IDENTITY,
                Mesh::cuboid(Vec3::ONE).expect("mesh"),
            )
            .expect("component");
        assert_eq!(
            scene.remove_node(id(2)),
            Err(SceneError::NodeHasChildren(id(2)))
        );
        let removed = scene.remove_node(id(3)).expect("remove leaf");
        assert_eq!(removed.id(), id(3));
        scene.validate().expect("remaining scene is valid");
    }
}
