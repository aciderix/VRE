//! VRE's editable document and checked evaluation boundary. All world coordinates
//! are in metres, right-handed, with +Y up and the front camera on +Z.
pub mod geometry;
mod modifiers;
mod project;
mod vcl;

pub use modifiers::{Axis, Modifier};
pub use project::{Change, Project, read_json, write_atomic};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
pub use vcl::{Document, Node, Recipe};

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<[u32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Material {
    /// sRGB components, each in `[0, 1]`.
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: [0.7; 3],
            metallic: 0.,
            roughness: 0.6,
        }
    }
}

/// Evaluated geometry lives in world space. Parents carry identity, not a second transform.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub mesh: Option<Mesh>,
    pub material: Material,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub brief: String,
    pub parts: Vec<Part>,
}
