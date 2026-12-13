//! VRE's editable document and checked evaluation boundary. All world coordinates
//! are in metres, right-handed, with +Y up and the front camera on +Z.
mod control;
mod dependencies;
mod error;
pub mod expr;
pub mod geometry;
pub mod instances;
mod modifiers;
mod parameter;
mod project;
mod relations;
mod requirements;
pub use relations::{Origin, PartProvenance, Relation};
pub use requirements::{Intent, Requirement, Requirements};
pub mod review;
mod storage;
mod vcl;
pub mod view;
pub mod views;

pub use control::{Control, Progress};
pub use error::{Error, ErrorCode, Result};
pub use instances::{Along, Instance, Mirror, Rename, Repeat, Spacing};
pub use modifiers::{Axis, Modifier};
pub use parameter::{Parameter, Unit};
pub use project::{Change, Event, EventKind, FORMAT_VERSION, Operation, Project};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
pub use storage::{
    Fingerprint, Lock, MAX_BYTES, ProjectFile, lock, read_bytes, read_json, write_atomic,
};
pub use vcl::{Derived, Document, Node, Recipe, VCL_VERSION, identifier};
pub use view::Camera;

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
    /// Fraction of light transmitted by a dielectric, in `[0,1]`.
    #[serde(skip_serializing_if = "is_zero")]
    pub transmission: f32,
    /// Strength of self-illumination in the base color, in `[0,1]`.
    #[serde(skip_serializing_if = "is_zero")]
    pub emission: f32,
    /// Intensity of fine world-space surface variation in the studio render.
    #[serde(skip_serializing_if = "is_zero")]
    pub grain: f32,
    /// Interpolate normals over soft edges while preserving creases.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub smooth: bool,
    /// Disable backface culling on open sheets such as leaves and cloth.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub double_sided: bool,
}

fn is_zero(x: &f32) -> bool {
    *x == 0.0
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: [0.7; 3],
            metallic: 0.,
            roughness: 0.6,
            transmission: 0.,
            emission: 0.,
            grain: 0.,
            smooth: false,
            double_sided: false,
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
    /// VCL 4 relations with scene IDs after expansion.
    pub relations: Vec<Relation>,
    pub role: Option<String>,
    pub provenance: Option<PartProvenance>,
    pub material: Material,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub brief: String,
    pub parts: Vec<Part>,
}
