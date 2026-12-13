//! VCL 5 delivery requirements. Check structure and stable mesh targets at
//! compile time. An unfinished model may still miss the requested values.
use crate::{Axis, Error, Part, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    FaithfulReconstruction,
    StylePreservingEnhancement,
    Redesign,
    PartialPreservation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    pub intent: Intent,
    /// Reference viewing distances in metres. Context for the reviewer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 4))]
    pub viewing_distances_m: Vec<f64>,
    /// Up to eight items outside the design brief, 160 bytes each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub exclusions: Vec<String>,
    /// One to sixteen independently required checks keyed by stable IDs.
    pub checks: BTreeMap<String, Requirement>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Requirement {
    /// World-axis span of the whole asset or one resolved mesh, in metres.
    Extent {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
        axis: Axis,
        min_m: f64,
        max_m: f64,
    },
    /// Minimum unsigned surface distance between two resolved mesh IDs.
    Gap {
        a: String,
        b: String,
        min_m: f64,
    },
    Triangles {
        max: u32,
    },
    Bytes {
        max: u32,
    },
    /// At least one declared joint, all satisfied.
    Joints {},
    /// Unexplained floating parts at the default graph tolerance (2 mm).
    Floating {
        max: u32,
    },
    /// Require texture coordinates compatible with the VRE AO atlas.
    UvAtlas {},
}

impl Requirements {
    pub(crate) fn validate(&self, parts: &[Part]) -> Result<()> {
        if !(1..=16).contains(&self.checks.len())
            || self.exclusions.len() > 8
            || self.viewing_distances_m.len() > 4
        {
            return Err(Error::range(
                "expected 1..16 checks, up to 8 exclusions and up to 4 viewing distances",
            )
            .with_target("requirements"));
        }
        if self
            .exclusions
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 160)
        {
            return Err(
                Error::document("each exclusion needs 1..160 nonblank bytes")
                    .with_target("exclusions"),
            );
        }
        if self
            .viewing_distances_m
            .iter()
            .any(|d| !d.is_finite() || *d <= 0.)
        {
            return Err(Error::range("viewing distances must be positive")
                .with_target("viewing_distances_m"));
        }
        let meshes: BTreeSet<_> = parts
            .iter()
            .filter(|p| p.mesh.is_some())
            .map(|p| p.id.as_str())
            .collect();
        for (id, check) in &self.checks {
            crate::vcl::identifier(id)?;
            let mesh = |target: &str| {
                if meshes.contains(target) {
                    Ok(())
                } else {
                    Err(Error::not_found("required mesh", target).context(id))
                }
            };
            let valid = match check {
                Requirement::Extent {
                    part, min_m, max_m, ..
                } => {
                    if let Some(part) = part {
                        mesh(part)?;
                    }
                    min_m.is_finite() && max_m.is_finite() && *min_m >= 0. && min_m <= max_m
                }
                Requirement::Gap { a, b, min_m } => {
                    mesh(a)?;
                    mesh(b)?;
                    a != b && min_m.is_finite() && *min_m > 0.
                }
                Requirement::Triangles { max } | Requirement::Bytes { max } => *max > 0,
                Requirement::Joints {} | Requirement::Floating { .. } | Requirement::UvAtlas {} => {
                    true
                }
            };
            if !valid {
                return Err(Error::range("expected ordered nonnegative extents, a positive gap between distinct meshes, or a positive budget").with_target(id));
            }
        }
        Ok(())
    }
}
