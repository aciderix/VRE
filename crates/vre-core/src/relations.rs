//! VCL 4 joint intent. Compilation checks the declarations and binds IDs.
//! Whether the current surfaces meet is an assembly measurement.
use crate::{Error, Node, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Provenance is an author statement for this part. The evidence names
/// the source or explains the inference, completion or design choice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartProvenance {
    pub kind: Origin,
    #[schemars(length(min = 1, max = 512))]
    pub evidence: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Observed,
    Inferred,
    Completed,
    Designed,
    Imported,
}

fn tolerance() -> f64 {
    0.002
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Relation {
    /// Bottom on the target's top along world +Y. Tolerance in metres.
    RestsOn {
        target: String,
        #[serde(default = "tolerance")]
        #[schemars(range(min = 0.0, max = 0.05))]
        tolerance_m: f64,
    },
    /// Surfaces meet in any direction. Tolerance in metres.
    AttachedTo {
        target: String,
        #[serde(default = "tolerance")]
        #[schemars(range(min = 0.0, max = 0.05))]
        tolerance_m: f64,
    },
    /// An edge must strictly pierce a face.
    InsetInto { target: String },
    /// This component should have no path to ground.
    Free {},
}

impl Relation {
    pub fn target(&self) -> Option<&str> {
        match self {
            Self::RestsOn { target, .. }
            | Self::AttachedTo { target, .. }
            | Self::InsetInto { target } => Some(target),
            Self::Free {} => None,
        }
    }

    pub(crate) fn resolve(&mut self, bind: impl FnOnce(&str) -> String) {
        match self {
            Self::RestsOn { target, .. }
            | Self::AttachedTo { target, .. }
            | Self::InsetInto { target } => *target = bind(target),
            Self::Free {} => {}
        }
    }
}

impl Node {
    pub(crate) fn validate_intent(&self) -> Result<()> {
        if let Some(role) = &self.role
            && (role.trim().is_empty()
                || role.len() > 80
                || role.trim() != role
                || role.contains(char::is_control))
        {
            return Err(Error::document(
                "role needs 1 to 80 bytes without padding or control characters",
            )
            .with_target(&self.id));
        }
        if let Some(origin) = &self.provenance
            && (origin.evidence.trim().is_empty() || origin.evidence.len() > 512)
        {
            return Err(Error::document("part evidence needs 1 to 512 bytes").with_target(&self.id));
        }
        if self.relations.len() > 16 {
            return Err(Error::limit("at most 16 relations per part").with_target(&self.id));
        }
        if self.shape.is_none() && !self.relations.is_empty() {
            return Err(Error::document("relations require a mesh").with_target(&self.id));
        }
        let mut targets = BTreeSet::new();
        for r in &self.relations {
            if let Relation::RestsOn { tolerance_m, .. } | Relation::AttachedTo { tolerance_m, .. } =
                r
                && !(0.0..=0.05).contains(tolerance_m)
            {
                return Err(
                    Error::range("relation tolerance_m must be in [0, 0.05]").with_target(&self.id)
                );
            }
            if let Some(target) = r.target() {
                crate::vcl::identifier(target)?;
                if target == self.id || !targets.insert(target) {
                    return Err(
                        Error::document("self or duplicate relation target").with_target(&self.id)
                    );
                }
            } else if self.relations.len() != 1 {
                return Err(Error::document("free must be the only relation").with_target(&self.id));
            }
        }
        Ok(())
    }
}
