//! Portable review evidence. Only the host chooses a destination. Captures are
//! immutable through this API and are never consulted during ordinary edits.
use crate::{
    assessment::direction,
    reference::{self, Registration, sha256},
    render::{self, Camera},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use vre_core::{Error, Project, Result, write_atomic};

const FILES: [&str; 9] = [
    "project.vre",
    "reference.png",
    "registration.json",
    "alignment.json",
    "compare.json",
    "primary.png",
    "secondary.png",
    "landmarks.png",
    "decision.json",
];
const LIMIT: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Baseline,
    Accepted,
    Rejected,
}

/// A reviewer decision on this revision only. Acceptance records a choice of
/// working baseline and conveys no automatic artistic or technical grade.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub revision: u64,
    pub status: Status,
    pub note: String,
    pub secondary: Camera,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    pub asset: String,
    pub reference_id: String,
    pub decision: Decision,
    pub sha256: BTreeMap<String, String>,
}

fn encode<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(v).map_err(|e| vre_core::Error::internal(e.to_string()))
}

/// Register the original, freeze two views and save the complete native history.
/// A manifest written last distinguishes complete directories from partial ones.
pub fn save(
    project: &Project,
    png: &[u8],
    spec: &Registration,
    decision: &Decision,
    dir: &Path,
) -> Result<Manifest> {
    if project.revision() != decision.revision {
        return Err(vre_core::Error::stale(
            decision.revision,
            project.revision(),
        ));
    }
    if decision.note.trim().is_empty() || decision.note.len() > 2048 {
        return Err("checkpoint note must be 1..2048 bytes of nonblank text".into());
    }
    if dir.try_exists().map_err(|e| e.to_string())? {
        return Err(
            vre_core::Error::exists("checkpoint directory already exists")
                .with_target(dir.display().to_string()),
        );
    }
    let reference::Diagnostic {
        alignment,
        primary: first,
        sheet,
    } = reference::diagnose(project, png, spec)?;
    let primary = &alignment.comparison.camera;
    if direction(primary).dot(direction(&decision.secondary)) > 15f32.to_radians().cos() + 1e-6 {
        return Err("checkpoint needs a second view at least 15 degrees away".into());
    }
    let scene = project.scene()?;
    let snapshot = serde_json::to_vec(project).map_err(|e| e.to_string())?;
    if snapshot.len() > LIMIT {
        return Err(Error::limit("project exceeds 32 MiB"));
    }
    let second = render::render(&scene, &decision.secondary)?;
    if !second.silhouette().any(|v| v) {
        return Err("empty secondary checkpoint view".into());
    }
    let mut decision = decision.clone();
    decision.secondary = second.fixed_camera();
    let files = [
        snapshot,
        png.to_vec(),
        encode(spec)?,
        encode(&alignment)?,
        encode(&alignment.comparison)?,
        first,
        second.png()?,
        sheet,
        encode(&decision)?,
    ];
    let mut manifest = Manifest {
        version: 1,
        asset: project.document().id.clone(),
        reference_id: spec.review.reference_id.clone(),
        decision,
        sha256: BTreeMap::new(),
    };
    fs::create_dir(dir).map_err(|e| format!("cannot create checkpoint: {e}"))?;
    for (name, bytes) in FILES.into_iter().zip(files) {
        write_atomic(&dir.join(name), &bytes)?;
        manifest.sha256.insert(name.into(), sha256(&bytes));
    }
    write_atomic(&dir.join("manifest.json"), &encode(&manifest)?)?;
    Ok(manifest)
}

fn read_file(dir: &Path, name: &str, limit: usize) -> Result<Vec<u8>> {
    let path = dir.join(name);
    let meta =
        fs::symlink_metadata(&path).map_err(|e| format!("missing checkpoint file {name}: {e}"))?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(
            vre_core::Error::integrity(format!("invalid checkpoint file {name}")).with_target(name),
        );
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(
            vre_core::Error::integrity(format!("oversize checkpoint file {name}"))
                .with_target(name),
        );
    }
    Ok(bytes)
}

/// Verify the stored bytes before exposing a restored project. Never resolve a
/// path supplied by a manifest. Checksums detect corruption, not authorship.
pub fn verify(dir: &Path) -> Result<(Project, Manifest)> {
    let manifest: Manifest = serde_json::from_slice(&read_file(dir, "manifest.json", 64 * 1024)?)
        .map_err(|e| e.to_string())?;
    if manifest.version != 1 || manifest.sha256.len() != FILES.len() {
        return Err(vre_core::Error::integrity(
            "invalid or unsupported checkpoint manifest",
        ));
    }
    let mut snapshot = Vec::new();
    for name in FILES {
        let bytes = read_file(dir, name, LIMIT)?;
        if manifest.sha256.get(name) != Some(&sha256(&bytes)) {
            return Err(
                Error::integrity(format!("checkpoint SHA-256 mismatch for {name}"))
                    .with_target(name),
            );
        }
        if name == "decision.json" && bytes != encode(&manifest.decision)? {
            return Err(vre_core::Error::integrity(
                "checkpoint decision differs from the manifest",
            ));
        }
        if name == "compare.json" {
            let settings: reference::Review =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if settings.reference_id != manifest.reference_id
                || settings.asset.as_ref() != Some(&manifest.asset)
                || settings.sha256.as_ref() != manifest.sha256.get("reference.png")
            {
                return Err(vre_core::Error::integrity(
                    "checkpoint reference identity mismatch",
                ));
            }
        }
        if name == "project.vre" {
            snapshot = bytes;
        }
    }
    let project = Project::from_bytes(&snapshot)?;
    if manifest.asset != project.document().id || manifest.decision.revision != project.revision() {
        return Err(vre_core::Error::integrity(
            "checkpoint asset or revision mismatch",
        ));
    }
    Ok((project, manifest))
}
