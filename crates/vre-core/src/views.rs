//! A reference workspace: any number of views of one subject, cut from
//! sheets or taken from separate images, each with its window in the
//! original pixels.
//!
//! A workspace is its own JSON file beside its images, apart from any
//! project. One set of evidence can then serve several candidate builds, and
//! held-out views can stay in a file the builder never receives. This module
//! validates the record and applies edits. Reading pixels, detecting panels
//! and cropping belong to the application, which fills in each source's
//! digest and size from the bytes.
use crate::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The only format this build reads and writes.
pub const VIEWS_FORMAT: &str = "vre-views-1";
pub const MAX_SOURCES: usize = 64;
pub const MAX_VIEWS: usize = 512;
pub const MAX_LANDMARKS: usize = 64;
/// Smallest window side in pixels.
pub const MIN_SIDE_PX: u32 = 8;
/// Two windows on one source overlapping by at least this share of the
/// smaller one show the same panel twice.
pub const DUPLICATE_OVERLAP: f64 = 0.9;
const JOURNAL: usize = 256;

/// Views of one subject and the images they come from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    /// Always `vre-views-1`.
    pub format: String,
    /// The subject, such as `mechanical_cube`.
    pub id: String,
    /// Advances with each edit. An edit names the revision it was planned at.
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub views: Vec<View>,
    /// Applied edits, oldest first: each change's operation and ID, and what
    /// it replaced. The latest 256 are kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub journal: Vec<Value>,
}

/// One original image, kept byte for byte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    /// File name in the workspace's directory, without directories.
    pub file: String,
    /// SHA-256 of the file, lowercase hexadecimal.
    pub sha256: String,
    /// Width and height in pixels.
    pub size_px: [u32; 2],
    pub kind: SourceKind,
    /// Who may use it and how, as supplied.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rights: String,
    /// Where it came from, such as an archive and the name inside it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// Several views on one image.
    Sheet,
    /// One view.
    Image,
}

/// What a view may be used for.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Construction and fitting.
    Fit,
    /// Evaluation only: never for masks, correspondences or fitting.
    Holdout,
    /// Kept as evidence, used for nothing, for example a duplicate viewpoint.
    Unused,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    #[default]
    Complete,
    /// Part of the subject is outside the image or cut by a neighbour.
    Partial,
    /// Something hides part of the subject.
    Occluded,
}

/// Who or what set a view's window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViewOrigin {
    /// Proposed by `detect_views` and accepted unchanged.
    Detected,
    #[default]
    Agent,
    Human,
    /// Converted from an earlier record.
    Imported,
}

/// A camera hypothesis relative to the subject, not a calibration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CameraHint {
    /// Turn about +Y in degrees, −180 to 180. 0 looks at the front (+Z).
    pub yaw_deg: f64,
    /// Elevation in degrees, −90 to 90. Positive looks down from above.
    pub pitch_deg: f64,
}

/// An approved outline in source pixels: closed loops on the pixel-corner
/// lattice, the subject's outer loops and its holes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Silhouette {
    pub outer: Vec<Vec<[f64; 2]>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[f64; 2]>>,
}

/// Points an outline may hold in all.
pub const MAX_OUTLINE_POINTS: usize = 4096;

/// One view: a window on one source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub id: String,
    pub source: String,
    /// `[left, top, right, bottom)` in source pixels, at least 8 × 8.
    pub window_px: [u32; 4],
    pub role: Role,
    /// Free text, such as `front` or `rear three-quarter from above`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraHint>,
    #[serde(default)]
    pub visibility: Visibility,
    /// Named points in source pixels, inside the window, at most 64.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub landmarks: BTreeMap<String, [f64; 2]>,
    /// Details the view shows, in free text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    #[serde(default)]
    pub origin: ViewOrigin,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The subject's outline in this view, once approved, for example from
    /// `view_mask`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silhouette: Option<Silhouette>,
}

impl View {
    pub fn width(&self) -> u32 {
        self.window_px[2].saturating_sub(self.window_px[0])
    }

    pub fn height(&self) -> u32 {
        self.window_px[3].saturating_sub(self.window_px[1])
    }

    /// A source point in the view's crop scaled by `scale`.
    pub fn to_crop(&self, point: [f64; 2], scale: f64) -> [f64; 2] {
        [
            (point[0] - f64::from(self.window_px[0])) * scale,
            (point[1] - f64::from(self.window_px[1])) * scale,
        ]
    }

    /// A point of the view's crop scaled by `scale`, back in source pixels.
    pub fn to_source(&self, point: [f64; 2], scale: f64) -> [f64; 2] {
        [
            f64::from(self.window_px[0]) + point[0] / scale,
            f64::from(self.window_px[1]) + point[1] / scale,
        ]
    }
}

/// One change of a workspace edit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ViewChange {
    /// Register an image. Its digest and size come from its bytes.
    AddSource {
        source: Source,
    },
    /// Insert a view, or replace the view with the same ID.
    PutView {
        view: View,
    },
    RemoveView {
        id: String,
    },
    /// Remove a source no view uses any more.
    RemoveSource {
        id: String,
    },
}

fn identifier(id: &str, what: &str) -> Result<()> {
    crate::vcl::identifier(id).map_err(|e| e.context(format_args!("{what} ID")))
}

/// A plain file name: no directory, no parent, no hidden or empty name.
pub fn file_name(name: &str) -> Result<()> {
    let plain = !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0']);
    if plain {
        Ok(())
    } else {
        Err(Error::invalid(format!(
            "{name:.80} must be a plain file name in the workspace's directory"
        ))
        .with_target("file"))
    }
}

/// Overlap of two windows as a share of the smaller one.
pub fn overlap(a: [u32; 4], b: [u32; 4]) -> f64 {
    let w = a[2].min(b[2]).saturating_sub(a[0].max(b[0]));
    let h = a[3].min(b[3]).saturating_sub(a[1].max(b[1]));
    let area = |r: [u32; 4]| f64::from(r[2] - r[0]) * f64::from(r[3] - r[1]);
    let smaller = area(a).min(area(b));
    if smaller <= 0. {
        return 0.;
    }
    f64::from(w) * f64::from(h) / smaller
}

impl Workspace {
    pub fn new(id: &str) -> Result<Self> {
        identifier(id, "workspace")?;
        Ok(Self {
            format: VIEWS_FORMAT.into(),
            id: id.into(),
            revision: 0,
            sources: Vec::new(),
            views: Vec::new(),
            journal: Vec::new(),
        })
    }

    pub fn source(&self, id: &str) -> Result<&Source> {
        self.sources
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| Error::not_found("source", id))
    }

    pub fn view(&self, id: &str) -> Result<&View> {
        self.views
            .iter()
            .find(|v| v.id == id)
            .ok_or_else(|| Error::not_found("view", id))
    }

    /// Check the whole record. Windows overlapping on one source are
    /// allowed but listed by [`Workspace::overlaps`].
    pub fn validate(&self) -> Result<()> {
        if self.format != VIEWS_FORMAT {
            return Err(Error::unsupported(format!(
                "unsupported views format {:.40}, expected {VIEWS_FORMAT}",
                self.format
            )));
        }
        identifier(&self.id, "workspace")?;
        if self.sources.len() > MAX_SOURCES || self.views.len() > MAX_VIEWS {
            return Err(Error::limit(format!(
                "a workspace holds at most {MAX_SOURCES} sources and {MAX_VIEWS} views"
            )));
        }
        let mut sources = BTreeMap::new();
        for source in &self.sources {
            identifier(&source.id, "source")?;
            file_name(&source.file).map_err(|e| e.with_target(&source.id))?;
            let hex = source.sha256.len() == 64
                && source
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if !hex {
                return Err(
                    Error::invalid("sha256 must be 64 lowercase hexadecimal digits")
                        .with_target(&source.id),
                );
            }
            if source.size_px.contains(&0) {
                return Err(Error::invalid("a source has no pixels").with_target(&source.id));
            }
            if sources.insert(source.id.as_str(), source).is_some() {
                return Err(
                    Error::exists(format!("source {} is declared twice", source.id))
                        .with_target(&source.id),
                );
            }
        }
        let mut ids = BTreeSet::new();
        for (i, view) in self.views.iter().enumerate() {
            identifier(&view.id, "view")?;
            if !ids.insert(view.id.as_str()) {
                return Err(Error::exists(format!("view {} is declared twice", view.id))
                    .with_target(&view.id));
            }
            let source = sources
                .get(view.source.as_str())
                .ok_or_else(|| Error::not_found("source", &view.source).with_target(&view.id))?;
            let [l, t, r, b] = view.window_px;
            let [w, h] = source.size_px;
            if r > w || b > h || l >= r || t >= b {
                return Err(Error::range(format!(
                    "window [{l}, {t}, {r}, {b}) is empty or leaves the {w} × {h} source"
                ))
                .with_target(&view.id));
            }
            if view.width() < MIN_SIDE_PX || view.height() < MIN_SIDE_PX {
                return Err(Error::range(format!(
                    "a window needs at least {MIN_SIDE_PX} × {MIN_SIDE_PX} pixels"
                ))
                .with_target(&view.id));
            }
            if view.landmarks.len() > MAX_LANDMARKS {
                return Err(Error::limit(format!(
                    "a view holds at most {MAX_LANDMARKS} landmarks"
                ))
                .with_target(&view.id));
            }
            for (name, &[x, y]) in &view.landmarks {
                identifier(name, "landmark")?;
                let inside = x.is_finite()
                    && y.is_finite()
                    && x >= f64::from(l)
                    && x < f64::from(r)
                    && y >= f64::from(t)
                    && y < f64::from(b);
                if !inside {
                    return Err(Error::range(format!(
                        "landmark {name} at [{x}, {y}] lies outside the window"
                    ))
                    .with_target(&view.id));
                }
            }
            if let Some(camera) = view.camera
                && (!(-180.0..=180.0).contains(&camera.yaw_deg)
                    || !(-90.0..=90.0).contains(&camera.pitch_deg))
            {
                return Err(Error::range(
                    "camera yaw_deg must be −180 to 180 and pitch_deg −90 to 90",
                )
                .with_target(&view.id));
            }
            if view.orientation.as_ref().is_some_and(|o| o.len() > 120)
                || view.note.len() > 1024
                || view.features.len() > 32
                || view.features.iter().any(|f| f.len() > 80)
            {
                return Err(
                    Error::limit("orientation, note or features exceed their limits")
                        .with_target(&view.id),
                );
            }
            if let Some(outline) = &view.silhouette {
                let loops = outline.outer.iter().chain(&outline.holes);
                let points: usize = loops.clone().map(Vec::len).sum();
                if outline.outer.is_empty() || points > MAX_OUTLINE_POINTS {
                    return Err(Error::limit(format!(
                        "a silhouette needs an outer loop and at most {MAX_OUTLINE_POINTS} points"
                    ))
                    .with_target(&view.id));
                }
                for points in loops {
                    let inside = points.iter().all(|&[x, y]| {
                        x.is_finite()
                            && y.is_finite()
                            && x >= f64::from(l)
                            && x <= f64::from(r)
                            && y >= f64::from(t)
                            && y <= f64::from(b)
                    });
                    if points.len() < 3 || !inside {
                        return Err(Error::range(
                            "each silhouette loop needs 3 points or more inside the window",
                        )
                        .with_target(&view.id));
                    }
                }
            }
            for other in &self.views[..i] {
                if other.source == view.source
                    && overlap(other.window_px, view.window_px) >= DUPLICATE_OVERLAP
                {
                    return Err(Error::exists(format!(
                        "view {} repeats the panel of view {}",
                        view.id, other.id
                    ))
                    .with_target(&view.id)
                    .with_hint("correct or remove one of the two windows"));
                }
            }
        }
        Ok(())
    }

    /// Pairs of views whose windows overlap on one source, with the share of
    /// the smaller window.
    pub fn overlaps(&self) -> Vec<(String, String, f64)> {
        let mut pairs = Vec::new();
        for (i, a) in self.views.iter().enumerate() {
            for b in &self.views[i + 1..] {
                let share = overlap(a.window_px, b.window_px);
                if a.source == b.source && share > 0. {
                    pairs.push((a.id.clone(), b.id.clone(), share));
                }
            }
        }
        pairs
    }

    /// Apply `changes` at `revision`, all or none. Each journal entry keeps
    /// what its changes replaced, so a correction can be reversed.
    pub fn apply(
        &mut self,
        revision: u64,
        label: &str,
        actor: &str,
        changes: &[ViewChange],
    ) -> Result<Value> {
        if revision != self.revision {
            return Err(Error::stale(revision, self.revision));
        }
        if changes.is_empty() || changes.len() > MAX_VIEWS {
            return Err(Error::invalid(format!(
                "an edit needs 1 to {MAX_VIEWS} changes"
            )));
        }
        if label.trim().is_empty() || label.len() > 200 {
            return Err(Error::invalid(
                "an edit needs a label of 1 to 200 characters",
            ));
        }
        let mut next = self.clone();
        let mut replaced = Vec::new();
        for change in changes {
            replaced.push(match change {
                ViewChange::AddSource { source } => {
                    if next.sources.iter().any(|s| s.id == source.id) {
                        return Err(Error::exists(format!("source {} exists", source.id))
                            .with_target(&source.id));
                    }
                    next.sources.push(source.clone());
                    Value::Null
                }
                ViewChange::PutView { view } => {
                    match next.views.iter_mut().find(|v| v.id == view.id) {
                        Some(old) => json!(std::mem::replace(old, view.clone())),
                        None => {
                            next.views.push(view.clone());
                            Value::Null
                        }
                    }
                }
                ViewChange::RemoveView { id } => {
                    let at = next
                        .views
                        .iter()
                        .position(|v| &v.id == id)
                        .ok_or_else(|| Error::not_found("view", id))?;
                    json!(next.views.remove(at))
                }
                ViewChange::RemoveSource { id } => {
                    if let Some(view) = next.views.iter().find(|v| &v.source == id) {
                        return Err(Error::precondition(format!(
                            "view {} still uses source {id}",
                            view.id
                        ))
                        .with_target(id));
                    }
                    let at = next
                        .sources
                        .iter()
                        .position(|s| &s.id == id)
                        .ok_or_else(|| Error::not_found("source", id))?;
                    json!(next.sources.remove(at))
                }
            });
        }
        next.validate()?;
        next.revision += 1;
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        // The new values are in the record already; the journal keeps what
        // each change replaced, so a correction can be reversed.
        let summary: Vec<Value> = changes
            .iter()
            .map(|change| match change {
                ViewChange::AddSource { source } => json!({"op": "add_source", "id": source.id}),
                ViewChange::PutView { view } => json!({"op": "put_view", "id": view.id}),
                ViewChange::RemoveView { id } => json!({"op": "remove_view", "id": id}),
                ViewChange::RemoveSource { id } => json!({"op": "remove_source", "id": id}),
            })
            .collect();
        next.journal.push(json!({
            "revision": next.revision, "label": label, "actor": actor, "at": at,
            "changes": summary, "replaced": replaced,
        }));
        let excess = next.journal.len().saturating_sub(JOURNAL);
        next.journal.drain(..excess);
        *self = next;
        Ok(
            json!({"revision": self.revision, "views": self.views.len(), "sources": self.sources.len()}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorCode;

    fn sheet() -> Workspace {
        let mut w = Workspace::new("cube").unwrap();
        w.sources.push(Source {
            id: "sheet".into(),
            file: "sheet.png".into(),
            sha256: "0".repeat(64),
            size_px: [400, 200],
            kind: SourceKind::Sheet,
            rights: String::new(),
            origin: String::new(),
        });
        w
    }

    fn view(id: &str, window_px: [u32; 4], role: Role) -> View {
        View {
            id: id.into(),
            source: "sheet".into(),
            window_px,
            role,
            orientation: None,
            camera: None,
            visibility: Visibility::Complete,
            landmarks: BTreeMap::new(),
            features: Vec::new(),
            origin: ViewOrigin::Agent,
            note: String::new(),
            silhouette: None,
        }
    }

    #[test]
    fn any_number_of_views_and_roles_validate_and_edits_keep_what_they_replace() {
        let mut w = sheet();
        // Twelve views, three of them held out: no fixed count or split.
        let changes: Vec<ViewChange> = (0..12)
            .map(|i| ViewChange::PutView {
                view: view(
                    &format!("v{i}"),
                    [i * 32, 10, i * 32 + 30, 190],
                    if i % 4 == 3 { Role::Holdout } else { Role::Fit },
                ),
            })
            .collect();
        w.apply(0, "twelve panels", "test", &changes).unwrap();
        assert_eq!(w.views.len(), 12);
        // Correct one crop, then remove a view: the journal keeps the old ones.
        let mut corrected = w.view("v2").unwrap().clone();
        corrected.window_px = [66, 12, 94, 188];
        w.apply(
            1,
            "tighter crop",
            "test",
            &[ViewChange::PutView { view: corrected }],
        )
        .unwrap();
        w.apply(
            2,
            "drop a view",
            "test",
            &[ViewChange::RemoveView { id: "v5".into() }],
        )
        .unwrap();
        assert_eq!(w.revision, 3);
        assert_eq!(
            w.journal[1]["replaced"][0]["window_px"],
            json!([64, 10, 94, 190])
        );
        assert_eq!(w.journal[2]["replaced"][0]["id"], "v5");
        // A stale edit changes nothing.
        let stale = w
            .apply(
                1,
                "late",
                "test",
                &[ViewChange::RemoveView { id: "v0".into() }],
            )
            .unwrap_err();
        assert_eq!(stale.code, ErrorCode::StaleRevision);
        assert_eq!(w.views.len(), 11);
    }

    #[test]
    fn empty_duplicate_or_misplaced_views_are_refused_with_their_id() {
        let w = sheet();
        let cases = [
            (
                view("thin", [10, 10, 14, 100], Role::Fit),
                ErrorCode::OutOfRange,
            ),
            (
                view("outside", [300, 10, 420, 100], Role::Fit),
                ErrorCode::OutOfRange,
            ),
            (
                view("inverted", [100, 10, 50, 100], Role::Fit),
                ErrorCode::OutOfRange,
            ),
        ];
        for (bad, code) in cases {
            let mut next = w.clone();
            let id = bad.id.clone();
            let error = next
                .apply(0, "bad", "test", &[ViewChange::PutView { view: bad }])
                .unwrap_err();
            assert_eq!(
                (error.code, error.target.as_deref()),
                (code, Some(id.as_str()))
            );
        }
        let mut twice = w.clone();
        let a = view("a", [10, 10, 110, 110], Role::Fit);
        let b = view("b", [12, 12, 110, 110], Role::Holdout);
        let error = twice
            .apply(
                0,
                "same panel",
                "test",
                &[
                    ViewChange::PutView { view: a },
                    ViewChange::PutView { view: b },
                ],
            )
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::AlreadyExists);
        assert_eq!(error.target.as_deref(), Some("b"));
        let mut far = view("far", [10, 10, 110, 110], Role::Fit);
        far.landmarks.insert("hub".into(), [200., 50.]);
        let error = w
            .clone()
            .apply(0, "landmark", "test", &[ViewChange::PutView { view: far }])
            .unwrap_err();
        assert_eq!(error.target.as_deref(), Some("far"));
        assert!(file_name("../sheet.png").is_err() && file_name("sheet.png").is_ok());
        let mut used = w.clone();
        used.apply(
            0,
            "one",
            "test",
            &[ViewChange::PutView {
                view: view("one", [0, 0, 50, 50], Role::Fit),
            }],
        )
        .unwrap();
        let error = used
            .apply(
                1,
                "orphan",
                "test",
                &[ViewChange::RemoveSource { id: "sheet".into() }],
            )
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Precondition);
    }

    #[test]
    fn landmarks_round_trip_through_a_scaled_crop() {
        let mut v = view("front", [9, 118, 369, 511], Role::Fit);
        v.landmarks.insert("hub".into(), [192.3125, 311.09]);
        for scale in [1.0, 0.75, 0.3, 2.5] {
            let crop = v.to_crop(v.landmarks["hub"], scale);
            let back = v.to_source(crop, scale);
            assert!((back[0] - 192.3125).abs() < 1e-9 && (back[1] - 311.09).abs() < 1e-9);
            // Rounded to the crop's pixel grid, the error stays within a
            // source pixel when the crop is at least half size.
            if scale >= 0.5 {
                let snapped = v.to_source(crop.map(f64::round), scale);
                assert!((snapped[0] - 192.3125).abs() <= 1.0 && (snapped[1] - 311.09).abs() <= 1.0);
            }
        }
    }
}
