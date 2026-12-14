//! Tools over a reference workspace: list its views, propose windows on a
//! sheet, show one view's crop and edit the record.
//!
//! The host chooses the workspace file. Sources are named by ID, and their
//! files only by plain names in the workspace's directory, so tool arguments
//! never carry paths. Every read checks a source's bytes against its
//! digest before using its pixels.
use crate::tools::query::{Detail, MAX_LIMIT, Page};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use vre_core::views::{Role, Source, SourceKind, View, ViewChange, Workspace};
use vre_core::{Error, ErrorCode, Result};

pub mod blueprint;
mod registration;

/// Decoded pixels of one source.
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<[u8; 4]>,
}

const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// Decode one static PNG, bounded like reference images.
pub fn decode(png: &[u8]) -> Result<Raster> {
    if png.len() > crate::reference::MAX_PNG_BYTES {
        return Err(Error::limit("a source PNG may hold at most 16 MiB"));
    }
    let mut decoder = png::Decoder::new_with_limits(
        png,
        png::Limits {
            bytes: 256 * 1024 * 1024,
        },
    );
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let err = |e: png::DecodingError| Error::invalid(format!("invalid source PNG: {e}"));
    let mut reader = decoder.read_info().map_err(err)?;
    let (width, height) = (reader.info().width, reader.info().height);
    if reader.info().animation_control.is_some()
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(Error::limit(
            "expected one static PNG of at most 64 megapixels",
        ));
    }
    let mut bytes = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut bytes).map_err(err)?;
    let rgba = bytes[..frame.buffer_size()]
        .chunks_exact(frame.color_type.samples())
        .map(|px| match *px {
            [g] => [g, g, g, 255],
            [g, a] => [g, g, g, a],
            [r, g, b] => [r, g, b, 255],
            [r, g, b, a] => [r, g, b, a],
            _ => [0, 0, 0, 0],
        })
        .collect();
    Ok(Raster {
        width,
        height,
        rgba,
    })
}

impl Raster {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        self.rgba[(y * self.width + x) as usize]
    }

    /// The backdrop: the median colour of the outermost pixels, and whether
    /// it is transparent.
    pub fn background(&self) -> ([u8; 3], bool) {
        let mut border = Vec::new();
        for x in 0..self.width {
            border.push(self.at(x, 0));
            border.push(self.at(x, self.height - 1));
        }
        for y in 0..self.height {
            border.push(self.at(0, y));
            border.push(self.at(self.width - 1, y));
        }
        let median = |c: usize| {
            let mut v: Vec<u8> = border.iter().map(|p| p[c]).collect();
            v.sort_unstable();
            v[v.len() / 2]
        };
        ([median(0), median(1), median(2)], median(3) < 128)
    }

    /// Whether each pixel differs from the backdrop by more than `tolerance`
    /// in some channel, or is opaque on a transparent backdrop.
    pub fn foreground(&self, tolerance: u8) -> Vec<bool> {
        let (bg, transparent) = self.background();
        self.rgba
            .iter()
            .map(|p| {
                if transparent {
                    p[3] >= 128
                } else {
                    p[3] >= 128 && (0..3).any(|c| p[c].abs_diff(bg[c]) > tolerance)
                }
            })
            .collect()
    }
}

/// Arguments of `detect_views`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Detect {
    /// The source to cut into views.
    pub source: String,
    /// Largest difference from the backdrop, per 8-bit channel, that still
    /// counts as backdrop. 0 to 128. Default 24.
    #[serde(default = "tolerance")]
    #[schemars(range(max = 128))]
    pub tolerance: u8,
    /// Smallest object kept, in source pixels. 1 to 1,000,000. Default 400.
    #[serde(default = "min_area")]
    #[schemars(range(min = 1, max = 1000000))]
    pub min_area_px: u32,
    /// Objects closer than this many pixels form one view, such as a part and
    /// its shadow. 0 to 256. Default 16.
    #[serde(default = "merge_gap")]
    #[schemars(range(max = 256))]
    pub merge_gap_px: u32,
    /// Backdrop kept around each object, never across a neighbour. 0 to 256.
    /// Default 12.
    #[serde(default = "margin")]
    #[schemars(range(max = 256))]
    pub margin_px: u32,
}

fn tolerance() -> u8 {
    24
}
fn min_area() -> u32 {
    400
}
fn merge_gap() -> u32 {
    16
}
fn margin() -> u32 {
    12
}

/// One proposed view.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The object and its shadow, `[left, top, right, bottom)`.
    pub object_px: [u32; 4],
    pub window_px: [u32; 4],
    pub area_px: u64,
    pub row: usize,
    pub column: usize,
    pub touches_border: bool,
}

struct Region {
    bounds: [u32; 4],
    area: u64,
}

fn gap(a: [u32; 4], b: [u32; 4]) -> u32 {
    let dx = a[0].max(b[0]).saturating_sub(a[2].min(b[2]));
    let dy = a[1].max(b[1]).saturating_sub(a[3].min(b[3]));
    dx.max(dy)
}

/// Propose one window per object on a sheet, in reading order: rows from
/// the top, then left to right. Any number of panels, unequal rows and
/// columns, and gaps where a panel is missing.
pub fn detect(raster: &Raster, settings: &Detect) -> Result<(Vec<Panel>, usize)> {
    if settings.tolerance > 128 || settings.merge_gap_px > 256 || settings.margin_px > 256 {
        return Err(Error::range(
            "tolerance, merge_gap_px or margin_px is out of range",
        ));
    }
    if !(1..=1_000_000).contains(&settings.min_area_px) {
        return Err(Error::range("min_area_px must be 1 to 1,000,000").with_target("min_area_px"));
    }
    let (w, h) = (raster.width, raster.height);
    let mask = raster.foreground(settings.tolerance);
    // A grid of at most 1024 cells a side keeps the search bounded.
    let cell = w.max(h).div_ceil(1024).max(1);
    let (gw, gh) = (w.div_ceil(cell), h.div_ceil(cell));
    let mut counts = vec![0u32; (gw * gh) as usize];
    for y in 0..h {
        for x in 0..w {
            if mask[(y * w + x) as usize] {
                counts[((y / cell) * gw + x / cell) as usize] += 1;
            }
        }
    }
    let mut seen = vec![false; counts.len()];
    let mut regions = Vec::new();
    for start in 0..counts.len() {
        if counts[start] == 0 || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut queue = VecDeque::from([start]);
        let (mut lo, mut hi) = ([u32::MAX; 2], [0u32; 2]);
        let mut area = 0u64;
        while let Some(i) = queue.pop_front() {
            let (cx, cy) = (i as u32 % gw, i as u32 / gw);
            area += u64::from(counts[i]);
            lo = [lo[0].min(cx), lo[1].min(cy)];
            hi = [hi[0].max(cx), hi[1].max(cy)];
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (nx, ny) = (i64::from(cx) + dx, i64::from(cy) + dy);
                    if nx < 0 || ny < 0 || nx >= i64::from(gw) || ny >= i64::from(gh) {
                        continue;
                    }
                    let j = (ny as u32 * gw + nx as u32) as usize;
                    if counts[j] > 0 && !seen[j] {
                        seen[j] = true;
                        queue.push_back(j);
                    }
                }
            }
        }
        regions.push(Region {
            bounds: [
                lo[0] * cell,
                lo[1] * cell,
                ((hi[0] + 1) * cell).min(w),
                ((hi[1] + 1) * cell).min(h),
            ],
            area,
        });
    }
    // Join regions closer than the gap until none are.
    loop {
        let mut merged = false;
        'search: for i in 0..regions.len() {
            for j in i + 1..regions.len() {
                if gap(regions[i].bounds, regions[j].bounds) <= settings.merge_gap_px {
                    let other = regions.swap_remove(j);
                    let r = &mut regions[i];
                    r.bounds = [
                        r.bounds[0].min(other.bounds[0]),
                        r.bounds[1].min(other.bounds[1]),
                        r.bounds[2].max(other.bounds[2]),
                        r.bounds[3].max(other.bounds[3]),
                    ];
                    r.area += other.area;
                    merged = true;
                    break 'search;
                }
            }
        }
        if !merged {
            break;
        }
    }
    let before = regions.len();
    regions.retain(|r| r.area >= u64::from(settings.min_area_px));
    let specks = before - regions.len();
    if regions.len() > vre_core::views::MAX_VIEWS {
        return Err(Error::limit(format!(
            "{} objects found; raise min_area_px or merge_gap_px",
            regions.len()
        )));
    }

    // Rows: a region joins the current row when it overlaps the row's span
    // by half its own height.
    regions.sort_by_key(|r| (r.bounds[1] + r.bounds[3], r.bounds[0]));
    let mut rows: Vec<Vec<Region>> = Vec::new();
    for region in regions {
        let joins = rows.last().is_some_and(|row| {
            let top = row.iter().map(|r| r.bounds[1]).min().unwrap_or(0);
            let bottom = row.iter().map(|r| r.bounds[3]).max().unwrap_or(0);
            let shared = bottom
                .min(region.bounds[3])
                .saturating_sub(top.max(region.bounds[1]));
            2 * shared >= region.bounds[3] - region.bounds[1]
        });
        if joins {
            rows.last_mut().expect("a row").push(region);
        } else {
            rows.push(vec![region]);
        }
    }
    let mut panels = Vec::new();
    for (row, regions) in rows.iter_mut().enumerate() {
        regions.sort_by_key(|r| r.bounds[0]);
        for (column, r) in regions.iter().enumerate() {
            let b = r.bounds;
            panels.push(Panel {
                object_px: b,
                window_px: b,
                area_px: r.area,
                row,
                column,
                touches_border: b[0] == 0 || b[1] == 0 || b[2] == w || b[3] == h,
            });
        }
    }
    // Pad each window by the margin, but stop halfway to a neighbour.
    let objects: Vec<[u32; 4]> = panels.iter().map(|p| p.object_px).collect();
    for (i, panel) in panels.iter_mut().enumerate() {
        let b = panel.object_px;
        let m = settings.margin_px;
        let mut win = [
            b[0].saturating_sub(m),
            b[1].saturating_sub(m),
            (b[2] + m).min(w),
            (b[3] + m).min(h),
        ];
        for (j, o) in objects.iter().enumerate() {
            if i == j {
                continue;
            }
            let rows_meet = o[1] < b[3] && b[1] < o[3];
            let cols_meet = o[0] < b[2] && b[0] < o[2];
            if rows_meet && o[2] <= b[0] {
                win[0] = win[0].max((o[2] + b[0]).div_ceil(2));
            }
            if rows_meet && o[0] >= b[2] {
                win[2] = win[2].min((o[0] + b[2]) / 2);
            }
            if cols_meet && o[3] <= b[1] {
                win[1] = win[1].max((o[3] + b[1]).div_ceil(2));
            }
            if cols_meet && o[1] >= b[3] {
                win[3] = win[3].min((o[1] + b[3]) / 2);
            }
        }
        panel.window_px = win;
    }
    Ok((panels, specks))
}

/// Arguments of `views`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct List {
    /// `summary`: sources, counts and the first views. `parts`: a page of
    /// views. `full`: every view with its landmarks.
    #[serde(default)]
    pub detail: Detail,
    #[serde(default)]
    pub offset: usize,
    /// Views per page, 1..=200. Default 50.
    #[serde(default = "fifty")]
    pub limit: usize,
}

fn fifty() -> usize {
    50
}

impl Default for List {
    fn default() -> Self {
        Self {
            detail: Detail::Summary,
            offset: 0,
            limit: fifty(),
        }
    }
}

/// Arguments of `view_image`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    pub view: String,
    /// Longest side of the returned image in pixels, 64 to 2048. Default 768.
    /// The crop is reduced, never enlarged.
    #[serde(default = "max_px")]
    #[schemars(range(min = 64, max = 2048))]
    pub max_px: u32,
    /// Mark the view's landmarks. Default true.
    #[serde(default = "yes")]
    pub landmarks: bool,
}

fn max_px() -> u32 {
    768
}
fn yes() -> bool {
    true
}

/// One change of `views_edit`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    /// Register a PNG already in the workspace's directory. VRE records its
    /// digest and size.
    AddSource {
        id: String,
        /// Plain file name in the workspace's directory.
        file: String,
        kind: SourceKind,
        #[serde(default)]
        rights: String,
        #[serde(default)]
        origin: String,
    },
    /// Insert a view or replace the one with the same ID.
    PutView {
        view: View,
    },
    RemoveView {
        id: String,
    },
    /// Remove a source no view uses.
    RemoveSource {
        id: String,
    },
}

/// Arguments of `views_edit`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// The workspace revision this edit was planned at, 0 for a new file.
    pub revision: u64,
    pub label: String,
    /// The subject's ID when the edit creates the workspace. Default: the
    /// file name without extension.
    #[serde(default)]
    pub subject: Option<String>,
    pub changes: Vec<Change>,
}

fn directory(path: &Path) -> PathBuf {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Put every array of plain numbers on one line, so a point or a window
/// reads as `[12, 40]` and an outline stays a few lines per loop.
fn inline_numbers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        out.push('[');
        let tail = &rest[open + 1..];
        rest = tail;
        let Some(end) = tail.find([']', '[', '{', '"']) else {
            continue;
        };
        if tail.as_bytes()[end] != b']' {
            continue;
        }
        let items: Vec<&str> = tail[..end].split(',').map(str::trim).collect();
        let numbers = items.iter().all(|item| {
            !item.is_empty()
                && item
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E'))
        });
        if numbers {
            out.push_str(&items.join(", "));
            out.push(']');
            rest = &tail[end + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// Read and validate the workspace at `path`.
pub fn load(path: &Path) -> Result<Workspace> {
    let workspace: Workspace = vre_core::read_json(path)?;
    workspace.validate()?;
    Ok(workspace)
}

/// Verified pixels of the sources these views use, each read once.
pub(crate) fn sources_for(
    path: &Path,
    workspace: &Workspace,
    ids: &[String],
    control: &vre_core::Control,
) -> Result<BTreeMap<String, Raster>> {
    let mut out = BTreeMap::new();
    for id in ids {
        control.check()?;
        let view = workspace.view(id)?;
        if !out.contains_key(&view.source) {
            let raster = source_raster(path, workspace.source(&view.source)?)?;
            out.insert(view.source.clone(), raster);
        }
    }
    Ok(out)
}

/// The bytes of a source, checked against its digest and size.
fn source_raster(path: &Path, source: &Source) -> Result<Raster> {
    let file = directory(path).join(&source.file);
    let bytes = vre_core::read_bytes(&file)?;
    let digest = crate::reference::sha256(&bytes);
    if digest != source.sha256 {
        return Err(Error::integrity(format!(
            "{} no longer matches its recorded SHA-256",
            source.file
        ))
        .with_target(&source.id)
        .with_details(json!({"expected": source.sha256, "found": digest})));
    }
    let raster = decode(&bytes)?;
    if [raster.width, raster.height] != source.size_px {
        return Err(
            Error::integrity("the source's size differs from its record").with_target(&source.id),
        );
    }
    Ok(raster)
}

fn brief(view: &View) -> Value {
    json!({
        "id": view.id, "source": view.source, "window_px": view.window_px, "role": view.role,
        "orientation": view.orientation, "visibility": view.visibility,
        "landmarks": view.landmarks.len(),
    })
}

/// `views`: sources with their digest checked, counts by role, overlapping
/// windows and the views, paged.
pub fn list(path: &Path, query: &List) -> Result<Value> {
    if !(1..=MAX_LIMIT).contains(&query.limit) {
        return Err(Error::range(format!("limit must be 1..={MAX_LIMIT}")).with_target("limit"));
    }
    let workspace = load(path)?;
    let dir = directory(path);
    let sources: Vec<Value> = workspace
        .sources
        .iter()
        .map(|s| {
            let check = match vre_core::read_bytes(&dir.join(&s.file)) {
                Ok(bytes) if crate::reference::sha256(&bytes) == s.sha256 => "verified",
                Ok(_) => "changed",
                Err(_) => "missing",
            };
            json!({"id": s.id, "file": s.file, "kind": s.kind, "size_px": s.size_px,
                "sha256": s.sha256, "bytes": check,
                "views": workspace.views.iter().filter(|v| v.source == s.id).count()})
        })
        .collect();
    let mut roles = BTreeMap::new();
    for view in &workspace.views {
        *roles.entry(view.role).or_insert(0) += 1;
    }
    let overlaps: Vec<Value> = workspace
        .overlaps()
        .into_iter()
        .map(|(a, b, share)| json!({"a": a, "b": b, "share": share}))
        .collect();
    let mut report = json!({
        "id": workspace.id, "revision": workspace.revision, "sources": sources,
        "views_total": workspace.views.len(),
        "workspace_sha256": crate::likeness::digest(&workspace)?,
        "roles": {
            "fit": roles.get(&Role::Fit).copied().unwrap_or(0),
            "holdout": roles.get(&Role::Holdout).copied().unwrap_or(0),
            "unused": roles.get(&Role::Unused).copied().unwrap_or(0),
        },
        "overlaps": overlaps,
    });
    report["views"] = match query.detail {
        Detail::Summary => json!(
            workspace
                .views
                .iter()
                .take(24)
                .map(brief)
                .collect::<Vec<_>>()
        ),
        Detail::Parts => Page {
            offset: query.offset,
            limit: query.limit,
        }
        .apply(workspace.views.iter().map(brief).collect())?,
        Detail::Full => json!(workspace.views),
    };
    Ok(report)
}

/// `detect_views`: proposed windows for one source, matched to the views
/// already on it, so a missing or extra panel shows.
pub fn propose(path: &Path, settings: &Detect) -> Result<Value> {
    let workspace = load(path)?;
    let source = workspace.source(&settings.source)?;
    let raster = source_raster(path, source)?;
    let (panels, specks) = detect(&raster, settings)?;
    let existing: Vec<&View> = workspace
        .views
        .iter()
        .filter(|v| v.source == source.id)
        .collect();
    let mut matched = vec![false; existing.len()];
    let proposals: Vec<Value> = panels
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let best = existing
                .iter()
                .enumerate()
                .map(|(i, v)| (i, vre_core::views::overlap(v.window_px, p.object_px)))
                .filter(|&(_, share)| share >= 0.5)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = best {
                matched[i] = true;
            }
            json!({
                "index": index, "row": p.row, "column": p.column, "window_px": p.window_px,
                "object_px": p.object_px, "area_px": p.area_px, "touches_border": p.touches_border,
                "view": best.map(|(i, _)| existing[i].id.clone()),
            })
        })
        .collect();
    let unmatched: Vec<&str> = existing
        .iter()
        .zip(&matched)
        .filter(|(_, m)| !**m)
        .map(|(v, _)| v.id.as_str())
        .collect();
    let (background, transparent) = raster.background();
    Ok(json!({
        "source": source.id, "size_px": source.size_px, "background_rgb": background,
        "transparent_background": transparent, "proposals": proposals, "specks_ignored": specks,
        "views_without_object": unmatched,
        "note": "Proposals are not stored. Accept, correct, split or merge them with views_edit put_view.",
    }))
}

/// `view_image`: one view's crop, reduced to `max_px`, with its landmarks
/// and the transform back to source pixels.
pub fn crop(path: &Path, request: &Crop) -> Result<(Value, Vec<u8>)> {
    if !(64..=2048).contains(&request.max_px) {
        return Err(Error::range("max_px must be 64 to 2048").with_target("max_px"));
    }
    let workspace = load(path)?;
    let view = workspace.view(&request.view)?;
    let raster = source_raster(path, workspace.source(&view.source)?)?;
    let (mut out, ow, oh, scale) = reduce(&raster, view.window_px, request.max_px);
    let mut marks = BTreeMap::new();
    for (name, &point) in &view.landmarks {
        let [x, y] = view.to_crop(point, scale);
        marks.insert(name.clone(), [x, y]);
        if request.landmarks {
            let (cx, cy) = (x.round() as i64, y.round() as i64);
            for d in -6i64..=6 {
                for (px, py) in [(cx + d, cy), (cx, cy + d)] {
                    if px >= 0 && py >= 0 && px < i64::from(ow) && py < i64::from(oh) {
                        let at = ((py as u32 * ow + px as u32) * 4) as usize;
                        out[at..at + 4].copy_from_slice(&[255, 0, 64, 255]);
                    }
                }
            }
        }
    }
    let png = encode(&out, ow, oh)?;
    let data = json!({
        "view": view.id, "source": view.source, "window_px": view.window_px, "role": view.role,
        "image_px": [ow, oh], "scale": scale,
        "to_source": "source = window_px[0..2] + image / scale",
        "landmarks_image_px": marks,
    });
    Ok((data, png))
}

/// A window of `raster` reduced so its longest side is at most `max_px`,
/// averaging the source pixels each output pixel covers. Returns RGBA bytes,
/// the output size and the scale from source to output.
pub(crate) fn reduce(raster: &Raster, window: [u32; 4], max_px: u32) -> (Vec<u8>, u32, u32, f64) {
    let (w, h) = (window[2] - window[0], window[3] - window[1]);
    let scale = (f64::from(max_px) / f64::from(w.max(h))).min(1.0);
    let ow = ((f64::from(w) * scale).round() as u32).max(1);
    let oh = ((f64::from(h) * scale).round() as u32).max(1);
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for oy in 0..oh {
        let y0 = window[1] + (f64::from(oy) / scale) as u32;
        let y1 = (window[1] + (f64::from(oy + 1) / scale).ceil() as u32).min(window[3]);
        for ox in 0..ow {
            let x0 = window[0] + (f64::from(ox) / scale) as u32;
            let x1 = (window[0] + (f64::from(ox + 1) / scale).ceil() as u32).min(window[2]);
            let mut sum = [0u64; 4];
            let mut n = 0u64;
            for y in y0..y1.max(y0 + 1) {
                for x in x0..x1.max(x0 + 1) {
                    let p = raster.at(x.min(raster.width - 1), y.min(raster.height - 1));
                    for c in 0..4 {
                        sum[c] += u64::from(p[c]);
                    }
                    n += 1;
                }
            }
            let at = ((oy * ow + ox) * 4) as usize;
            for c in 0..4 {
                out[at + c] = (sum[c] / n.max(1)) as u8;
            }
        }
    }
    (out, ow, oh, scale)
}

/// RGBA bytes as a PNG.
pub(crate) fn encode(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| Error::internal(e.to_string()))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| Error::internal(e.to_string()))?;
    drop(writer);
    Ok(png)
}

/// Arguments of `view_mask`.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaskRequest {
    pub view: String,
    #[serde(default)]
    pub settings: crate::vision::Settings,
    /// Longest side of the returned overlay, 64 to 2048. Default 768.
    #[serde(default = "max_px")]
    #[schemars(range(min = 64, max = 2048))]
    pub max_px: u32,
}

pub(crate) fn line(out: &mut [u8], w: u32, h: u32, a: [f64; 2], b: [f64; 2], colour: [u8; 4]) {
    let steps = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil() as usize).max(1);
    for k in 0..=steps {
        let t = k as f64 / steps as f64;
        let (x, y) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
        let (x, y) = (x.round() as i64, y.round() as i64);
        if x >= 0 && y >= 0 && x < i64::from(w) && y < i64::from(h) {
            let at = ((y as u32 * w + x as u32) * 4) as usize;
            out[at..at + 4].copy_from_slice(&colour);
        }
    }
}

/// `view_mask`: the subject's mask in one view, its outline and holes as
/// polygons in source pixels, mirror axes, and an overlay for approval.
pub fn mask(path: &Path, request: &MaskRequest) -> Result<(Value, Vec<u8>)> {
    if !(64..=2048).contains(&request.max_px) {
        return Err(Error::range("max_px must be 64 to 2048").with_target("max_px"));
    }
    let workspace = load(path)?;
    let view = workspace.view(&request.view)?;
    let raster = source_raster(path, workspace.source(&view.source)?)?;
    let (mut data, seg, outer, holes) =
        crate::vision::report(&raster, view.window_px, &request.settings)?;
    let (mut out, ow, oh, scale) = reduce(&raster, view.window_px, request.max_px);
    // Backdrop in pink, holes in amber; outlines on top.
    for oy in 0..oh {
        for ox in 0..ow {
            let x = ((f64::from(ox) + 0.5) / scale) as u32;
            let y = ((f64::from(oy) + 0.5) / scale) as u32;
            let i = (y.min(seg.height - 1) * seg.width + x.min(seg.width - 1)) as usize;
            let tint: Option<[u8; 3]> = if seg.hole[i] {
                Some([255, 176, 0])
            } else if !seg.inside[i] {
                Some([255, 105, 180])
            } else {
                None
            };
            if let Some(tint) = tint {
                let at = ((oy * ow + ox) * 4) as usize;
                for c in 0..3 {
                    out[at + c] = ((u32::from(out[at + c]) * 3 + u32::from(tint[c]) * 2) / 5) as u8;
                }
            }
        }
    }
    for (loops, colour) in [(&outer, [0, 200, 70, 255]), (&holes, [255, 140, 0, 255])] {
        for points in loops {
            for k in 0..points.len() {
                let (a, b) = (points[k], points[(k + 1) % points.len()]);
                line(
                    &mut out,
                    ow,
                    oh,
                    [a[0] * scale, a[1] * scale],
                    [b[0] * scale, b[1] * scale],
                    colour,
                );
            }
        }
    }
    if let Some(at) = data["symmetry"]["vertical"]["at_px"].as_f64() {
        let x = (at - f64::from(view.window_px[0])) * scale;
        for y in (0..oh).step_by(6) {
            line(
                &mut out,
                ow,
                oh,
                [x, f64::from(y)],
                [x, f64::from(y + 2)],
                [0, 190, 255, 255],
            );
        }
    }
    data["view"] = json!(view.id);
    data["role"] = json!(view.role);
    data["image_px"] = json!([ow, oh]);
    data["scale"] = json!(scale);
    data["note"] = json!(
        "Nothing is stored. Approve the outline by putting it in the view's silhouette with views_edit. Adjust step, drift or holes if the overlay shows a shadow inside the subject or a light panel outside it."
    );
    Ok((data, encode(&out, ow, oh)?))
}

/// `fit_cameras`: parallel cameras and the subject's relative bounding box
/// from each view's camera hypothesis and silhouette. A view without an
/// approved silhouette is measured with default mask settings.
pub fn fit_cameras(path: &Path, fit: &crate::cameras::Fit) -> Result<Value> {
    let workspace = load(path)?;
    for (id, &[x, y]) in &fit.track_px {
        let view = workspace.view(id)?;
        if view.role != Role::Fit
            || view.camera.is_none()
            || (!fit.views.is_empty() && !fit.views.contains(id))
        {
            return Err(
                Error::precondition("track needs a selected fit view with a camera")
                    .with_target(id),
            );
        }
        let [l, t, r, b] = view.window_px.map(f64::from);
        if !(l..r).contains(&x) || !(t..b).contains(&y) {
            return Err(Error::range("track point outside view window").with_target(id));
        }
    }
    let observations = crate::cameras::observations(&workspace, fit, |view| {
        let raster = source_raster(path, workspace.source(&view.source)?)?;
        let (data, ..) =
            crate::vision::report(&raster, view.window_px, &crate::vision::Settings::default())?;
        serde_json::from_value(data["mask"]["bounds_px"].clone()).map_err(|_| {
            Error::precondition("no subject found in this view's window").with_target(&view.id)
        })
    })?;
    let solution = crate::cameras::solve(&observations, fit.tolerance)?;
    let mut report = crate::cameras::report(&solution);
    if !fit.track_px.is_empty() {
        let mut checked = std::collections::BTreeSet::new();
        for camera in &solution.cameras {
            let view = workspace.view(&camera.id)?;
            if view.silhouette.is_some() && checked.insert(&view.source) {
                source_raster(path, workspace.source(&view.source)?)?;
            }
        }
        crate::cameras::track::check(&solution, &fit.track_px, &mut report)?;
    }
    report["revision"] = json!(workspace.revision);
    Ok(report)
}

/// `views_edit`: apply changes at the workspace's revision under its lock,
/// all or none, and write the file atomically.
pub fn edit(path: &Path, actor: &str, edit: &Edit) -> Result<Value> {
    let _lock = vre_core::lock(path)?;
    let mut workspace = if path.exists() {
        load(path)?
    } else {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("views");
        let subject = edit
            .subject
            .clone()
            .unwrap_or_else(|| stem.split('.').next().unwrap_or(stem).replace(' ', "_"));
        Workspace::new(&subject)?
    };
    let dir = directory(path);
    let mut rasters: BTreeMap<String, Raster> = BTreeMap::new();
    let mut changes = Vec::new();
    for change in &edit.changes {
        changes.push(match change {
            Change::AddSource {
                id,
                file,
                kind,
                rights,
                origin,
            } => {
                vre_core::views::file_name(file).map_err(|e| e.with_target(id))?;
                let bytes = vre_core::read_bytes(&dir.join(file)).map_err(|e| e.with_target(id))?;
                let raster = decode(&bytes).map_err(|e| e.with_target(id))?;
                let source = Source {
                    id: id.clone(),
                    file: file.clone(),
                    sha256: crate::reference::sha256(&bytes),
                    size_px: [raster.width, raster.height],
                    kind: *kind,
                    rights: rights.clone(),
                    origin: origin.clone(),
                };
                rasters.insert(id.clone(), raster);
                ViewChange::AddSource { source }
            }
            Change::PutView { view } => ViewChange::PutView { view: view.clone() },
            Change::RemoveView { id } => ViewChange::RemoveView { id: id.clone() },
            Change::RemoveSource { id } => ViewChange::RemoveSource { id: id.clone() },
        });
    }
    let mut next = workspace.clone();
    let result = next.apply(edit.revision, &edit.label, actor, &changes)?;
    // A window that holds nothing but backdrop is an empty crop.
    for change in &changes {
        let ViewChange::PutView { view } = change else {
            continue;
        };
        if !rasters.contains_key(&view.source) {
            let raster = source_raster(path, next.source(&view.source)?)?;
            rasters.insert(view.source.clone(), raster);
        }
        let raster = &rasters[&view.source];
        let mask = raster.foreground(tolerance());
        let [l, t, r, b] = view.window_px;
        let filled = (t..b)
            .flat_map(|y| (l..r).map(move |x| (x, y)))
            .filter(|&(x, y)| mask[(y * raster.width + x) as usize])
            .count();
        if filled * 1000 < (view.width() * view.height()) as usize {
            return Err(Error::precondition(format!(
                "the window of {} holds only backdrop",
                view.id
            ))
            .with_target(&view.id)
            .with_hint("move the window onto the object, or run detect_views"));
        }
    }
    workspace = next;
    let text =
        serde_json::to_string_pretty(&workspace).map_err(|e| Error::internal(e.to_string()))?;
    vre_core::write_atomic(path, format!("{}\n", inline_numbers(&text)).as_bytes())?;
    let overlaps: Vec<Value> = workspace
        .overlaps()
        .into_iter()
        .map(|(a, b, share)| json!({"a": a, "b": b, "share": share}))
        .collect();
    let mut result = result;
    result["overlaps"] = json!(overlaps);
    Ok(result)
}

/// Run one reference tool in a host-selected workspace.
pub fn call(
    path: Option<&Path>,
    actor: &str,
    name: &str,
    args: Value,
) -> Result<(Value, Vec<Vec<u8>>)> {
    call_controlled(path, actor, name, args, &vre_core::Control::new())
}

pub(crate) fn call_controlled(
    path: Option<&Path>,
    actor: &str,
    name: &str,
    args: Value,
    control: &vre_core::Control,
) -> Result<(Value, Vec<Vec<u8>>)> {
    let path = path.ok_or_else(|| {
        Error::new(
            ErrorCode::Precondition,
            "no reference workspace: start the host with --views FILE",
        )
        .with_target(name)
    })?;
    use crate::tools::decode_args as decode;
    Ok(match name {
        "views" => (list(path, &decode(args)?)?, Vec::new()),
        "detect_views" => (propose(path, &decode(args)?)?, Vec::new()),
        "view_image" => {
            let (data, png) = crop(path, &decode(args)?)?;
            (data, vec![png])
        }
        "view_features" => {
            let request: crate::features::Request = decode(args)?;
            let workspace = load(path)?;
            let view = workspace.view(&request.view)?;
            control.check()?;
            let raster = source_raster(path, workspace.source(&view.source)?)?;
            let (mut data, png) =
                crate::features::report(&raster, view.window_px, &request, control)?;
            data["source"] = json!(view.source);
            data["role"] = json!(view.role);
            data["workspace"] = json!(workspace.id);
            data["revision"] = json!(workspace.revision);
            (data, vec![png])
        }
        "view_mask" => {
            let (data, png) = mask(path, &decode(args)?)?;
            (data, vec![png])
        }
        "check_face" => {
            let request: crate::face::stability::Check = decode(args)?;
            let workspace = load(path)?;
            let view = workspace.view(&request.measurement.view)?;
            request.validate(view)?;
            control.check()?;
            let src = workspace.source(&view.source)?;
            let raster = source_raster(path, src)?;
            let (mut data, png) = crate::face::stability::report(&raster, view, &request, control)?;
            data["source_sha256"] = json!(src.sha256);
            data["workspace_sha256"] = json!(crate::likeness::digest(&workspace)?);
            data["workspace"] = json!(workspace.id);
            data["revision"] = json!(workspace.revision);
            (data, vec![png])
        }
        "measure_face" => {
            let request: crate::face::Request = decode(args)?;
            let workspace = load(path)?;
            let view = workspace.view(&request.view)?;
            control.check()?;
            let raster = source_raster(path, workspace.source(&view.source)?)?;
            let (mut data, png) = crate::face::report(&raster, view, &request, control)?;
            data["workspace"] = json!(workspace.id);
            data["revision"] = json!(workspace.revision);
            (data, vec![png])
        }
        "refine_camera" => {
            let req: crate::cameras::refine::Request = decode(args)?;
            let workspace = load(path)?;
            req.validate(&workspace)?;
            let mut checked = std::collections::BTreeSet::new();
            for id in std::iter::once(&req.view).chain(&req.donors) {
                control.check()?;
                let view = workspace.view(id)?;
                if checked.insert(&view.source) {
                    source_raster(path, workspace.source(&view.source)?)?;
                }
            }
            (
                crate::cameras::refine::report(&workspace, &req, control)?,
                Vec::new(),
            )
        }
        "register_views" => registration::draw(path, &decode(args)?, control)?,
        "blueprint" => {
            let (data, png) = blueprint::draw(path, &decode(args)?, control)?;
            (data, vec![png])
        }
        "visual_hull" => {
            let workspace = load(path)?;
            let request = decode(args)?;
            let mut checked = std::collections::BTreeSet::new();
            for id in crate::hull::selected(&workspace, &request)? {
                control.check()?;
                let view = workspace.view(&id)?;
                if view.role != Role::Fit {
                    return Err(
                        Error::precondition("only fit views can carve the hull").with_target(id)
                    );
                }
                if checked.insert(&view.source) {
                    source_raster(path, workspace.source(&view.source)?)?;
                }
            }
            (
                crate::hull::report(&workspace, &request, control)?,
                Vec::new(),
            )
        }
        "fit_cameras" => (fit_cameras(path, &decode(args)?)?, Vec::new()),
        "views_edit" => (edit(path, actor, &decode(args)?)?, Vec::new()),
        _ => return Err(Error::not_found("tool", name)),
    })
}

#[cfg(test)]
mod tests;
