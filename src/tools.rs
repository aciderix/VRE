//! The agent-facing operations shared by the MCP server, the CLI `call`
//! command and Rust callers. Every tool has a typed input schema, a
//! description, behaviour hints and a bounded default response, so the same
//! request means the same thing through every interface.
//!
//! The host chooses the project path and the optional GLB destination;
//! callers never pass filesystem paths. Edits are applied under the project
//! lock and attributed to the host's actor in the journal.
use crate::render::{self, Camera};
use crate::{Edit, delivery, summary};
use base64::{Engine, engine::general_purpose::STANDARD};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use vre_core::{Document, Error, ErrorCode, Project, ProjectFile, Result};

pub mod query;
use query::{
    AffectsQuery, CritiqueQuery, Detail, HistoryQuery, InspectQuery, ReviewsQuery, SourceQuery,
};

/// Where a tool reads and writes, chosen by the host rather than the caller.
pub struct Host<'a> {
    pub project: &'a Path,
    pub export: Option<&'a Path>,
    /// Journal attribution, for example `cli` or `mcp:CLIENT`.
    pub actor: &'a str,
    /// Progress and cancellation of this call. Long tools report steps to
    /// it and stop at the next step once it is cancelled.
    pub control: vre_core::Control,
    /// Background tasks of a long-lived host. `None` where tasks cannot
    /// outlive the call, as in the one-shot CLI.
    pub tasks: Option<&'a crate::tasks::Tasks>,
    /// The reference workspace the host chose for view operations.
    pub views: Option<&'a Path>,
}

/// What a host offers beyond the project's own tools.
#[derive(Clone, Copy, Debug, Default)]
pub struct Features {
    /// A GLB destination: `export_glb`.
    pub export: bool,
    /// Background tasks: `start`, `task`, `cancel`.
    pub tasks: bool,
    /// A reference workspace for measuring and editing views.
    pub views: bool,
}

/// A tool result: JSON data and any PNG images it produced.
#[derive(Debug, Default)]
pub struct Output {
    pub data: Value,
    pub images: Vec<Vec<u8>>,
    /// The project revision a read-only tool worked on.
    pub revision: Option<u64>,
}

/// Behaviour hints, mirrored in MCP tool annotations.
#[derive(Clone, Copy, Debug)]
pub struct Hints {
    /// The tool never changes the project or any file.
    pub read_only: bool,
    /// The tool can remove or replace existing content.
    pub destructive: bool,
    /// Repeating the call with the same arguments has no further effect.
    pub idempotent: bool,
}

/// One entry of the tool catalog.
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Value,
    pub hints: Hints,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AtRevision {
    /// The revision the caller last read. A different current revision fails with stale_revision.
    revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Pick {
    camera: Camera,
    /// Pixel column and row from the upper left.
    pixel: [u32; 2],
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Show {
    #[serde(default)]
    camera: Camera,
    /// An uncommitted edit to render instead of the current revision.
    #[serde(default)]
    preview: Option<Edit>,
    /// `summary` (default) reports the 24 parts covering most pixels; `full` reports every part.
    #[serde(default)]
    detail: Detail,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Stroke {
    camera: Camera,
    pixel: [u32; 2],
    radius_m: f32,
    displacement_m: f32,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Register {
    settings: crate::reference::Registration,
    /// Base64-encoded PNG, without data URI prefix. No file paths.
    png_base64: String,
    #[serde(default)]
    include_sheet: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Compare {
    settings: crate::reference::Review,
    /// Base64-encoded PNG, without data URI prefix. No file paths.
    png_base64: String,
    #[serde(default)]
    include_sheet: bool,
}

/// Node features described by a schema resource rather than repeated in
/// every tool that accepts a node, as shapes already are.
const RESOURCES: [(&str, &str); 4] = [
    (
        "#/$defs/View",
        "A view: id, source, window_px [left, top, right, bottom) in source pixels, role fit, holdout or unused, and optional orientation, camera, visibility, landmarks, features, origin, note and silhouette. Schema: vre://schema/workspace.",
    ),
    (
        "#/$defs/Requirements",
        "VCL 5 intent, viewing_distances_m, exclusions and named checks. See vre://schema/requirements.",
    ),
    (
        "#/$defs/Repeat",
        "VCL 3: instantiate the node and its subtree count times, optionally along a line, arc or path. Schema: vre://schema/repeat.",
    ),
    (
        "#/$defs/Mirror",
        "VCL 3: add a reflected twin of the node and its subtree with renamed IDs. Schema: vre://schema/mirror.",
    ),
];

/// Replace references listed in `table` by a short object with a pointer.
fn point(value: &mut Value, table: &[(&str, &str)]) {
    match value {
        Value::Object(map) => {
            let shared = map.get("$ref").and_then(Value::as_str).and_then(|r| {
                table
                    .iter()
                    .find(|(name, _)| *name == r)
                    .map(|(_, text)| *text)
            });
            if let Some(description) = shared {
                *value = json!({"type": "object", "description": description});
                return;
            }
            map.values_mut().for_each(|v| point(v, table));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| point(v, table)),
        _ => {}
    }
}

/// `apply` takes exactly what `preview` takes: its changes point there.
const CHANGES: [(&str, &str); 1] = [(
    "#/$defs/Change",
    "One change, exactly as accepted in the changes of the preview tool: set, define, describe, put, remove, material, recipe, brief, requirements, clear_requirements, derive, undefine or upgrade.",
)];

/// Nested schemas that another tool already describes in full.
const SHARED: [(&str, &str); 2] = [
    (
        "#/$defs/Edit",
        "An uncommitted edit, exactly as accepted by the preview tool: revision, label and changes.",
    ),
    (
        "#/$defs/Assessment",
        "A critique of the current revision, exactly as accepted by the assess tool, without preview.",
    ),
];

/// Replace nested edit and assessment schemas by a pointer to the tool that
/// owns them. Several tools accept an edit; repeating its 8 KB schema in
/// each would cost every session thousands of tokens.
fn point_to_edit(value: &mut Value) {
    point(value, &SHARED);
}

/// Drop `$defs` entries that nothing reachable from the root refers to.
fn prune_definitions(schema: &mut Value) {
    fn refs(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(name) = map
                    .get("$ref")
                    .and_then(Value::as_str)
                    .and_then(|r| r.strip_prefix("#/$defs/"))
                {
                    out.push(name.to_owned());
                }
                for (key, v) in map {
                    if key != "$defs" {
                        refs(v, out);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|v| refs(v, out)),
            _ => {}
        }
    }
    let Some(Value::Object(defs)) = schema.get("$defs").cloned() else {
        return;
    };
    let mut pending = Vec::new();
    refs(schema, &mut pending);
    let mut reachable = std::collections::BTreeSet::new();
    while let Some(name) = pending.pop() {
        if reachable.insert(name.clone())
            && let Some(def) = defs.get(&name)
        {
            refs(def, &mut pending);
        }
    }
    let kept: serde_json::Map<String, Value> = defs
        .into_iter()
        .filter(|(name, _)| reachable.contains(name))
        .collect();
    if let Value::Object(map) = schema {
        if kept.is_empty() {
            map.remove("$defs");
        } else {
            map.insert("$defs".into(), Value::Object(kept));
        }
    }
}

/// Remove schema noise that costs agent context without adding meaning:
/// the `$schema` URI, the root title and numeric `format` annotations that
/// repeat what `type` and `minimum` already say.
fn compact(mut schema: Value, tool: &str) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                if map.get("format").and_then(Value::as_str).is_some_and(|f| {
                    matches!(
                        f,
                        "float"
                            | "double"
                            | "uint"
                            | "uint8"
                            | "uint16"
                            | "uint32"
                            | "uint64"
                            | "int32"
                            | "int64"
                    )
                }) {
                    map.remove("format");
                }
                if map.get("default").is_some_and(Value::is_null) {
                    map.remove("default");
                }
                for v in map.values_mut() {
                    strip(v);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    if let Value::Object(map) = &mut schema {
        map.remove("$schema");
        map.remove("title");
        // Tool descriptions already introduce each request. Preserve field
        // descriptions and the full schema resources.
        map.remove("description");
    }
    strip(&mut schema);
    point(&mut schema, &RESOURCES);
    // Compare already describes the full review nested inside registration.
    if tool == "register" {
        point(
            &mut schema,
            &[(
                "#/$defs/Review",
                "The settings object of compare, including the seed camera. See vre://schema/comparison.",
            )],
        );
    }
    // Cross-reference the same camera schema from analysis tools. Keep
    // full constraints on render, pick and pixel authoring operations.
    if matches!(tool, "assess" | "compare" | "delivery" | "fit") {
        point(
            &mut schema,
            &[("#/$defs/Camera", "Render camera. See vre://schema/camera.")],
        );
    }
    if matches!(
        tool,
        "compare_depth" | "fit_views" | "inspect_details" | "compare_face"
    ) {
        point(
            &mut schema,
            &[(
                "#/$defs/Camera",
                "Fixed camera with target and span. See vre://schema/camera.",
            )],
        );
    }
    if matches!(tool, "compare_face" | "check_face") {
        point(
            &mut schema,
            &[(
                "#/$defs/Request",
                "Use measure_face settings. See vre://schema/measure_face.",
            )],
        );
    }
    // Keep typed camera settings and range checks in the render tools. Describe
    // every camera property once, on render and in the full schema resource.
    if tool != "render"
        && let Some(camera) = schema.pointer_mut("/$defs/Camera")
        && let Some(props) = camera["properties"].as_object_mut()
    {
        for prop in props.values_mut().filter_map(Value::as_object_mut) {
            prop.remove("description");
            prop.remove("default");
        }
        camera["description"] = json!("See render or vre://schema/camera for units and defaults.");
    }
    if tool == "blueprint" {
        point(
            &mut schema,
            &[(
                "#/$defs/Evidence",
                "Optional relative field. See vre://schema/depth_evidence.",
            )],
        );
    }
    // Preserve the mode choices. Render and the full schema describe beauty.
    if tool != "render"
        && let Some(mode) = schema.pointer_mut("/$defs/Mode")
        && let Some(choices) = mode.get("oneOf").and_then(Value::as_array)
        && choices.len() == 2
        && let Some(mut names) = choices[0].get("enum").and_then(Value::as_array).cloned()
        && let Some(last) = choices[1].get("const")
    {
        names.push(last.clone());
        *mode = json!({"type":"string","enum":names});
    }
    // Describe the shared detail levels once. Keep the enum and defaults.
    if tool != "inspect"
        && let Some(detail) = schema.pointer_mut("/$defs/Detail")
        && let Some(choices) = detail.get("oneOf").and_then(Value::as_array)
        && let Some(names) = choices
            .iter()
            .map(|v| v.get("const")?.as_str())
            .collect::<Option<Vec<_>>>()
    {
        *detail = json!({"type":"string","enum":names});
    }
    if !matches!(tool, "preview" | "apply") {
        point_to_edit(&mut schema);
    }
    prune_definitions(&mut schema);
    schema
}

const READ: Hints = Hints {
    read_only: true,
    destructive: false,
    idempotent: true,
};

/// All tools of a one-shot host. `export_glb` is listed only when the host
/// chose a destination.
pub fn catalog(export: bool) -> Vec<Tool> {
    catalog_for(Features {
        export,
        ..Features::default()
    })
}

/// All tools a host offers.
pub fn catalog_for(features: Features) -> Vec<Tool> {
    let Features {
        export,
        tasks,
        views,
    } = features;
    macro_rules! tool {
        ($name:literal, $ty:ty, $hints:expr, $help:literal) => {
            Tool {
                name: $name,
                description: $help,
                schema: compact(
                    serde_json::to_value(schemars::schema_for!($ty)).unwrap_or_default(),
                    $name,
                ),
                hints: $hints,
            }
        };
    }
    let write = |destructive, idempotent| Hints {
        read_only: false,
        destructive,
        idempotent,
    };
    let mut list: Vec<Tool> = vec![
        tool!(
            "create",
            Document,
            write(false, false),
            "Create the host project from a VCL document. Fails with already_exists if it exists. Read vre://schema/shape for shape types."
        ),
        tool!(
            "summary",
            Empty,
            READ,
            "Read the current revision, brief, declared parameters (unit, range, purpose), part count, undo state and history counts. Start here."
        ),
        tool!(
            "inspect",
            InspectQuery,
            READ,
            "Geometry report in metres. Default summary: totals, bounds, roots with triangle counts, open or conflicting topology and sample contacts. detail \"parts\" pages per-part bounds and topology (filter with parts); \"full\" returns everything and can be very large."
        ),
        tool!(
            "source",
            SourceQuery,
            READ,
            "Read VCL declarations: parameters, a page of the outline, and the complete nodes, materials or recipes you name. Fetch a node before replacing it with put."
        ),
        tool!(
            "affects",
            AffectsQuery,
            READ,
            "Before an edit, list what a control or derived quantity reaches: the derived quantities that read it and the parts that refer to it, with their descendants."
        ),
        tool!(
            "history",
            HistoryQuery,
            READ,
            "Retained undo states and the latest journal entries: who changed what, when, and from which revision."
        ),
        tool!(
            "preview",
            Edit,
            READ,
            "Validate an edit against its revision and report changed and removed part IDs without writing."
        ),
        tool!(
            "apply",
            Edit,
            write(true, false),
            "Commit a validated edit at the current revision. It can replace or remove parts; undo reverses it. Preview first."
        ),
        tool!(
            "render",
            Show,
            READ,
            "A PNG and the visible parts at a camera, optionally with an uncommitted preview edit. Lists the 24 largest parts unless detail is \"full\"."
        ),
        tool!(
            "pick",
            Pick,
            READ,
            "Identify the nearest visible part and world point at a pixel. Origin is upper left."
        ),
        tool!(
            "assess",
            crate::assessment::Assessment,
            READ,
            "Check an evidence-based five-criterion critique per feature in two distinct views, without storing it. Previous grades come from the accepted review."
        ),
        tool!(
            "review",
            crate::assessment::Record,
            write(false, false),
            "Store a critique of the current revision with the project. Grades below the standard or the accepted review need region, reference and edit. accept makes it the baseline that repair protects and revert restores; refused if a grade regressed."
        ),
        tool!(
            "reviews",
            ReviewsQuery,
            READ,
            "List stored reviews and repair passes, the accepted baseline and the remaining pass budget. number returns one review in full, with its fixed cameras."
        ),
        tool!(
            "repair",
            crate::repair::Repair,
            write(true, false),
            "Repair pass on a blocked cell of the latest review: a hypothesis and one or two changes, checked at the review's cameras for protected neighbours, occlusion, visibility, effect, topology and contacts. Commits only if every check passes; otherwise records the attempt and changes nothing."
        ),
        tool!(
            "revert",
            AtRevision,
            write(true, false),
            "Restore the accepted review's state as a new revision, after a regression. Undo reverses it."
        ),
        tool!(
            "register",
            Register,
            READ,
            "Verify an original PNG by SHA-256, fit a camera or compare perspective lenses, measure named landmark spans and return settings for compare."
        ),
        tool!(
            "compare",
            Compare,
            READ,
            "Compare a PNG using alpha, key, frame or traced contours. Rank edits with optional landmark span and opening width guards. Optional four-panel image."
        ),
        tool!(
            "clearance",
            crate::clearance::Clearance,
            READ,
            "Measure minimum unsigned surface separation and locate witnesses on two named mesh parts in metres."
        ),
        tool!(
            "assembly",
            crate::assembly::Request,
            READ,
            "Check VCL 4 relations against measured contacts: floating groups, intended free parts, failed joints, undeclared crossings."
        ),
        tool!(
            "settle",
            crate::settle::Settle,
            READ,
            "Propose an edit lowering subtrees along -Y onto the first support; crossing selections move together."
        ),
        tool!(
            "inlay",
            crate::annotation::Inlay,
            READ,
            "Propose a raised trim as a new child of one visible target. Checks every pixel traversed by the centerline. Returns an edit to preview and apply."
        ),
        tool!(
            "stroke",
            Stroke,
            READ,
            "Propose a local sculpt edit along the picked surface normal. Radius and signed displacement in metres. Returns an edit."
        ),
        tool!(
            "fit",
            crate::fit::Goal,
            READ,
            "Propose a change to fit one parameter, within its declared range, to a normalized silhouette, with before and after IoU."
        ),
        tool!(
            "fit_views",
            crate::fit::views::Request,
            READ,
            "Fit one control to isolated mesh spans in fixed views. Protect parts and reject regressions on any measured axis. Returns a preview edit."
        ),
        tool!(
            "editability",
            crate::editability::Query,
            READ,
            "Measure how much of the asset its controls can change: explicit triangle data, driven parts, duplicated shapes, inert or undeclared controls, each against a budget. probe builds every control at its bounds."
        ),
        tool!(
            "critique",
            CritiqueQuery,
            READ,
            "Localized technical and visibility findings: counts by kind and the first of each; detail \"parts\" pages through all of them."
        ),
        tool!(
            "explore",
            crate::review::Search,
            READ,
            "Evaluate up to eight isolated parameter alternatives at fixed cameras. Values must respect the declared ranges."
        ),
        tool!(
            "age",
            crate::aging::Aging,
            READ,
            "Propose a reversible material edit based on exposure and a high-water mark."
        ),
        tool!(
            "undo",
            AtRevision,
            write(false, false),
            "Undo the last commit at the specified revision. Redo reverses it."
        ),
        tool!(
            "redo",
            AtRevision,
            write(false, false),
            "Redo one undone commit at the specified revision."
        ),
    ];
    if let Some(apply) = list.iter_mut().find(|t| t.name == "apply") {
        point(&mut apply.schema, &CHANGES);
        prune_definitions(&mut apply.schema);
    }
    list.push(tool!("delivery",delivery::Request,READ,
        "Measure delivery checks, reopen a GLB in memory and optionally prove grain loss. Supports preview. No files written."));
    if export {
        list.push(tool!(
            "export_glb",
            delivery::Export,
            write(true, true),
            "Verify the brief and write the chosen GLB profile at this revision. A blocked delivery leaves the destination intact."
        ));
    }
    if tasks {
        list.push(tool!(
            "start",
            crate::tasks::Start,
            write(false, false),
            "Run a read-only tool in the background. Returns a task_id; read it with task, stop it with cancel."
        ));
        list.push(tool!(
            "task",
            crate::tasks::Query,
            READ,
            "A background task's stage and progress, then its result, revision and stale flag."
        ));
        list.push(tool!(
            "cancel",
            crate::tasks::Cancel,
            write(false, true),
            "Stop a background task at its next step."
        ));
    }
    if views {
        list.push(tool!(
            "views",
            crate::views::List,
            READ,
            "List verified sources, view roles and overlaps. Page with detail parts."
        ));
        list.push(tool!(
            "detect_views",
            crate::views::Detect,
            READ,
            "Find sheet panels in reading order and match them to views."
        ));
        list.push(tool!(
            "view_image",
            crate::views::Crop,
            READ,
            "A view's crop as PNG, reduced to max_px, with landmarks marked and the transform back to source pixels."
        ));
        list.push(tool!(
            "view_features",
            crate::features::Request,
            READ,
            "Propose lines, Béziers, circles, ellipses and parallel runs in source pixels with an overlay PNG. Page each family with offset and limit."
        ));
        list.push(tool!(
            "view_mask",
            crate::views::MaskRequest,
            READ,
            "Trace masks, holes, outlines and symmetry in source pixels with an overlay PNG."
        ));
        list.push(tool!(
            "check_face",
            crate::face::stability::Check,
            READ,
            "Check radial measurements across colour tolerances or held-out rim marks in one fit view. Review unstable claims before editing."
        ));
        list.push(tool!(
            "measure_face",
            crate::face::Request,
            READ,
            "Measure a round face from a point on one coloured ring: plane, rectified rings, rotational orders, refined centres with parallax heights and spot rings, with a sheet."
        ));
        list.push(tool!(
            "register_views",
            crate::cameras::bundle::Request,
            READ,
            "Jointly fit landmark positions and cameras before drawing. Predict separate check marks from other fit views. Full returns blueprint registrations."
        ));
        list.push(tool!(
            "blueprint",
            crate::views::blueprint::Request,
            READ,
            "Draw a curve or surface on fit images before creating a project. Snap matched rows to edges, sample colour and optional relative depth, triangulate and preview. Full returns VCL when supported."
        ));
        list.push(tool!(
            "fit_cameras",
            crate::cameras::Fit,
            READ,
            "Fit parallel cameras and relative box from yaw and pitch. Check view residuals and optionally triangulate one correspondence."
        ));
        list.push(tool!(
            "refine_camera",
            crate::cameras::refine::Request,
            READ,
            "Fit one camera from model points or triangulated donors. Compare parallel and perspective, withholding check marks."
        ));
        list.push(tool!(
            "compare_face",
            crate::face::compare::FaceComparison,
            READ,
            "Pair named rings, patterns or spots in a fit view and a fixed render. Source seeds in source pixels, render seeds in crop pixels."
        ));
        list.push(tool!(
            "inspect_details",
            crate::likeness::microscope::Request,
            READ,
            "Scan a fit image against a fixed render. Rank tiles by texture, colour, outline or detail. Optional mesh measurements."
        ));
        list.push(tool!(
            "compare_depth",
            crate::likeness::depth::Request,
            READ,
            "Compare optional local relative depth to visible surface ranks in a fit view. Returns discrepancies by part and a sheet."
        ));
        list.push(tool!(
            "fit_ovals",
            crate::fit::views::ovals::Request,
            READ,
            "Fit one control to default view_features oval IDs on construction views. Use frame and workspace_sha256 from compare_views."
        ));
        list.push(tool!(
            "evaluate_views",
            crate::likeness::Evaluation,
            READ,
            "Score frozen holdouts at supplied parallel poses without fitting. Copy hashes from compare_views."
        ));
        list.push(tool!(
            "compare_views",
            crate::likeness::Request,
            READ,
            "Measure the project against approved views in their own frames: outline, edges, part shifts and sizes, with a sheet."
        ));
        list.push(tool!(
            "visual_hull",
            crate::hull::Request,
            READ,
            "Intersect approved fit silhouettes under parallel cameras. Full detail proposes an inferred VCL surface. No writes."
        ));
        list.push(tool!(
            "views_edit",
            crate::views::Edit,
            write(true, false),
            "Atomically edit sources and views at a workspace revision. The journal preserves replaced records."
        ));
    }
    list
}

/// Decode a tool's arguments, naming the field at fault.
pub(crate) fn decode_args<T: serde::de::DeserializeOwned>(args: Value) -> Result<T> {
    decode(args)
}

fn decode<T: serde::de::DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args).map_err(|e| Error::invalid(format!("invalid arguments: {e}")))
}

fn decode_png(text: &str) -> Result<Vec<u8>> {
    STANDARD
        .decode(text)
        .map_err(|_| Error::invalid("invalid base64 reference PNG"))
}

impl Host<'_> {
    /// Apply one change under the project lock, attributed to the actor.
    fn update(&self, change: impl FnOnce(&mut Project) -> Result<()>) -> Result<Value> {
        self.update_with(|project| {
            change(project)?;
            Ok(summary(project))
        })
    }

    /// Run a writing operation under the project lock and return its report.
    fn update_with(&self, operation: impl FnOnce(&mut Project) -> Result<Value>) -> Result<Value> {
        ProjectFile::update(self.project, |project| {
            project.set_actor(self.actor);
            operation(project)
        })
    }

    fn at_revision(&self, args: Value, change: fn(&mut Project) -> Result<()>) -> Result<Value> {
        let AtRevision { revision } = decode(args)?;
        self.update(|project| {
            if revision != project.revision() {
                return Err(Error::stale(revision, project.revision()));
            }
            change(project)
        })
    }
}

/// Write fractional numbers with `f32` precision, about seven significant
/// digits, in their shortest form.
///
/// Converting an `f32` to JSON goes through `f64`, so 0.3 becomes
/// 0.30000001192092896, and derived `f64` measurements carry seventeen
/// digits that cost agent context without adding meaning at the scale of a
/// model. Each fractional number becomes the `f64` nearest to the shortest
/// decimal of its `f32` rounding, which reads back to the same `f32`.
/// Integers, and numbers outside the normal `f32` range, are untouched.
pub fn tidy(value: &mut Value) {
    match value {
        Value::Number(n) => {
            if let Some(x) = n.as_f64()
                && !n.is_i64()
                && !n.is_u64()
                && x.is_finite()
                && (x == 0.0
                    || (f64::from(f32::MIN_POSITIVE)..=f64::from(f32::MAX)).contains(&x.abs()))
                && let Ok(short) = (x as f32).to_string().parse::<f64>()
                && let Some(number) = serde_json::Number::from_f64(short)
            {
                *n = number;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(tidy),
        Value::Object(map) => {
            // Preserve replayable f64 camera parameters and keep thresholds
            // distinguishable even when a value misses its limit by less than one f32 ULP.
            for (key, field) in map {
                if !matches!(
                    key.as_str(),
                    "requirements" | "checks" | "frame" | "render_scale" | "pose"
                ) {
                    tidy(field);
                }
            }
        }
        _ => {}
    }
}

/// Run one tool. Unknown tools fail with `not_found`.
pub fn call(host: &Host, name: &str, args: Value) -> Result<Output> {
    let start = std::time::Instant::now();
    let result = dispatch(host, name, args).map(|mut output| {
        tidy(&mut output.data);
        output
    });
    if tracing::enabled!(target: "vre::tool", tracing::Level::INFO) {
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        match &result {
            Ok(output) => tracing::info!(target: "vre::tool", tool = name, actor = host.actor,
                ms, bytes = output.data.to_string().len(), images = output.images.len(), "ok"),
            Err(error) => tracing::info!(target: "vre::tool", tool = name, actor = host.actor,
                ms, code = %error.code, "error"),
        }
    }
    result
}

fn dispatch(host: &Host, name: &str, args: Value) -> Result<Output> {
    let mut images = Vec::new();
    let mut revision = None;
    let data = match name {
        "create" => {
            let project = Project::new(decode(args)?)?;
            ProjectFile::create(host.project, &project).map_err(|e| match e.code {
                ErrorCode::AlreadyExists => e.context("project already exists"),
                _ => e,
            })?;
            summary(&project)
        }
        "apply" => {
            let edit: Edit = decode(args)?;
            host.update(|project| edit.commit(project))?
        }
        "undo" => host.at_revision(args, Project::undo)?,
        "redo" => host.at_revision(args, Project::redo)?,
        "revert" => {
            let AtRevision { revision } = decode(args)?;
            host.update(|project| project.revert(revision))?
        }
        "review" => {
            let record: crate::assessment::Record = decode(args)?;
            host.update_with(|project| crate::assessment::record(project, &record))?
        }
        "repair" => {
            let repair: crate::repair::Repair = decode(args)?;
            host.update_with(|project| crate::repair::run(project, &repair))?
        }
        "views" | "detect_views" | "view_image" | "view_mask" | "view_features" | "check_face"
        | "register_views" | "blueprint" | "measure_face" | "refine_camera" | "fit_cameras"
        | "visual_hull" | "views_edit" => {
            let (data, pngs) =
                crate::views::call_controlled(host.views, host.actor, name, args, &host.control)?;
            images.extend(pngs);
            data
        }
        "start" | "task" | "cancel" => {
            let tasks = host.tasks.ok_or_else(|| {
                Error::precondition(
                    "background tasks need a long-lived host such as `vre mcp`; run the tool directly",
                )
                .with_target(name)
            })?;
            match name {
                "start" => tasks.start(host, decode(args)?)?,
                "task" => {
                    let output = tasks.status(&decode(args)?)?;
                    images.extend(output.images);
                    output.data
                }
                _ => {
                    let crate::tasks::Cancel { task_id } = decode(args)?;
                    tasks.cancel(&task_id)?
                }
            }
        }
        _ => {
            let project = Project::load(host.project)?;
            revision = Some(project.revision());
            let doc = project.document();
            match name {
                "summary" => {
                    let _: Empty = decode(args)?;
                    summary(&project)
                }
                "inspect" => {
                    let q: InspectQuery = decode(args)?;
                    query::inspect(&project, delivery::inspect(&project.scene()?), &q)?
                }
                "source" => query::source(&project, &decode(args)?)?,
                "history" => query::history(&project, &decode(args)?)?,
                "reviews" => query::reviews(&project, &decode(args)?)?,
                "affects" => query::affects(&project, &decode(args)?)?,
                "preview" => {
                    let edit: Edit = decode(args)?;
                    edit.preview_diff(&project)?.0
                }
                "render" => {
                    let Show {
                        camera,
                        preview,
                        detail,
                    } = decode(args)?;
                    let scene = match preview {
                        Some(edit) => edit.preview(&project)?,
                        None => project.scene()?,
                    };
                    let frame = render::render(&scene, &camera)?;
                    images.push(frame.png()?);
                    query::render(frame.report(), detail)
                }
                "pick" => {
                    let Pick {
                        camera,
                        pixel: [x, y],
                    } = decode(args)?;
                    render::render(&project.scene()?, &camera)?.inspect(x, y)?
                }
                "assess" => crate::assessment::assess(&project, &decode(args)?)?,
                "clearance" => crate::clearance::measure(&project.scene()?, &decode(args)?)?,
                "assembly" => {
                    decode::<crate::assembly::Request>(args)?.check_with(&project, &host.control)?
                }
                "settle" => crate::settle::propose(&project, &decode(args)?)?,
                "register" => {
                    let Register {
                        settings,
                        png_base64,
                        include_sheet,
                    } = decode(args)?;
                    let png = decode_png(&png_base64)?;
                    if include_sheet {
                        let result = crate::reference::diagnose(&project, &png, &settings)?;
                        images.push(result.sheet);
                        json!(result.alignment)
                    } else {
                        json!(crate::reference::register(&project, &png, &settings)?)
                    }
                }
                "compare" => {
                    let Compare {
                        settings,
                        png_base64,
                        include_sheet,
                    } = decode(args)?;
                    let png = decode_png(&png_base64)?;
                    let comparison = crate::reference::compare_with(
                        &project,
                        &png,
                        &settings,
                        include_sheet,
                        &host.control,
                    )?;
                    images.extend(comparison.sheet_png);
                    comparison.report
                }
                "inlay" => json!(crate::annotation::inlay(&project, &decode(args)?)?),
                "stroke" => {
                    let Stroke {
                        camera,
                        pixel,
                        radius_m,
                        displacement_m,
                    } = decode(args)?;
                    let change =
                        crate::annotation::stroke(doc, &camera, pixel, radius_m, displacement_m)?;
                    json!(Edit {
                        revision: project.revision(),
                        label: "Projected stroke".into(),
                        changes: vec![change]
                    })
                }
                "editability" => {
                    let q: crate::editability::Query = decode(args)?;
                    crate::editability::report_with(doc, &project.scene()?, &q, &host.control)?
                }
                "critique" => {
                    let q: CritiqueQuery = decode(args)?;
                    query::critique(crate::review::critique(doc)?, &q)?
                }
                "explore" => crate::review::explore_with(doc, &decode(args)?, &host.control)?,
                "age" => json!(Edit {
                    revision: project.revision(),
                    label: "Rain and high-water patina".into(),
                    changes: crate::aging::propose(doc, &decode(args)?)?
                }),
                "fit" => crate::fit::solve(doc, &decode(args)?)?,
                "fit_views" => crate::fit::views::solve(&project, &decode(args)?, &host.control)?,
                "compare_face" => {
                    let path = host.views.ok_or_else(|| {
                        Error::precondition("start the host with --views FILE").with_target(name)
                    })?;
                    let (data, png) = crate::face::compare::compare(
                        &project,
                        path,
                        &decode(args)?,
                        &host.control,
                    )?;
                    images.push(png);
                    data
                }
                "inspect_details" => {
                    let path = host.views.ok_or_else(|| {
                        Error::precondition("start the host with --views FILE").with_target(name)
                    })?;
                    let (data, png) = crate::likeness::microscope::compare(
                        &project,
                        path,
                        &decode(args)?,
                        &host.control,
                    )?;
                    images.push(png);
                    data
                }
                "compare_depth" => {
                    let path = host.views.ok_or_else(|| {
                        Error::precondition("start the host with --views FILE").with_target(name)
                    })?;
                    let (data, png) = crate::likeness::depth::compare(
                        &project,
                        path,
                        &decode(args)?,
                        &host.control,
                    )?;
                    images.push(png);
                    data
                }
                "fit_ovals" => {
                    let path = host.views.ok_or_else(|| {
                        Error::precondition("start the host with --views FILE").with_target(name)
                    })?;
                    crate::fit::views::ovals::solve(&project, path, &decode(args)?, &host.control)?
                }
                "evaluate_views" => {
                    let path = host.views.ok_or_else(|| {
                        Error::precondition("start the host with --views FILE").with_target(name)
                    })?;
                    let (data, png) =
                        crate::likeness::evaluate(&project, path, &decode(args)?, &host.control)?;
                    images.push(png);
                    data
                }
                "compare_views" => {
                    let path = host.views.ok_or_else(|| {
                        Error::precondition(
                            "no reference workspace: start the host with --views FILE",
                        )
                        .with_target(name)
                    })?;
                    let request: crate::likeness::Request = decode(args)?;
                    let workspace = crate::views::load(path)?;
                    let ids = crate::likeness::selected(&workspace, &request.views)?;
                    let rasters = crate::views::sources_for(path, &workspace, &ids, &host.control)?;
                    let (data, png) = crate::likeness::report(
                        &project,
                        &workspace,
                        &rasters,
                        &request,
                        &host.control,
                    )?;
                    images.push(png);
                    data
                }
                "delivery" => {
                    let package = delivery::prepare(&project, &decode(args)?)?;
                    images.extend(package.proof);
                    package.report
                }
                "export_glb" => {
                    let delivery::Export { revision, profile } = decode(args)?;
                    if revision != project.revision() {
                        return Err(Error::stale(revision, project.revision()));
                    }
                    let path = host.export.ok_or_else(|| {
                        Error::precondition("no GLB destination was configured")
                            .with_hint("start the server as `vre mcp PROJECT OUTPUT.glb`")
                    })?;
                    let (mut report, bytes) = delivery::prepare(
                        &project,
                        &delivery::Request {
                            profile,
                            ..Default::default()
                        },
                    )?
                    .into_export()?;
                    if path.exists()
                        && std::fs::canonicalize(path).ok()
                            == std::fs::canonicalize(host.project).ok()
                    {
                        return Err(Error::invalid("output would overwrite project"));
                    }
                    vre_core::write_atomic(path, &bytes)?;
                    report["path"] = json!(path.display().to_string());
                    report
                }
                _ => return Err(Error::not_found("tool", name)),
            }
        }
    };
    Ok(Output {
        data,
        images,
        revision,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_compact_unique_and_typed() {
        let size = |tools: &[Tool]| -> usize {
            tools
                .iter()
                .map(|t| t.schema.to_string().len() + t.description.len())
                .sum()
        };
        // What `vre mcp PROJECT OUTPUT.glb` lists: about 17,000 tokens.
        let mcp = catalog_for(Features {
            export: true,
            tasks: true,
            views: false,
        });
        assert!(size(&mcp) < 72 * 1024, "{}", size(&mcp));
        // Include the workspace tools in the larger budget, raised from 80
        // to 84 KiB for measure_face (ADR 0028).
        let tools = catalog_for(Features {
            export: true,
            tasks: true,
            views: true,
        });
        assert!(size(&tools) < 84 * 1024, "{}", size(&tools));
        let names: std::collections::BTreeSet<_> = tools.iter().map(|t| t.name).collect();
        assert_eq!(names.len(), tools.len());
        for tool in &tools {
            assert_eq!(tool.schema["type"], "object", "{}", tool.name);
            assert!(tool.schema.get("$schema").is_none());
            assert!(!tool.description.is_empty());
            // Read-only tools never claim to destroy anything.
            assert!(
                !(tool.hints.read_only && tool.hints.destructive),
                "{}",
                tool.name
            );
        }
        let render = tools.iter().find(|t| t.name == "render").unwrap();
        assert!(render.schema["$defs"].get("Edit").is_none());
        let preview = tools.iter().find(|t| t.name == "preview").unwrap();
        assert!(preview.schema["$defs"].get("Change").is_some());
        assert!(
            render
                .schema
                .pointer("/$defs/Camera/properties/fov_y_deg/description")
                .is_some()
        );
        let pick = tools.iter().find(|t| t.name == "pick").unwrap();
        assert_eq!(
            pick.schema["$defs"]["Camera"]["properties"]["fov_y_deg"]["maximum"],
            110.
        );
        let apply = tools.iter().find(|t| t.name == "apply").unwrap();
        assert!(apply.schema.get("$defs").is_none(), "{}", apply.schema);
        assert!(apply.schema["properties"]["changes"]["items"]["description"].is_string());
    }

    #[test]
    fn tidy_writes_fractions_with_f32_precision() {
        let mut value = json!({"a": 0.3f32, "b": [0.1f64, 2, -0.007f32], "c": 1.0 / 3.0});
        tidy(&mut value);
        assert_eq!(value["a"].to_string(), "0.3");
        assert_eq!(value["b"][0].to_string(), "0.1");
        assert_eq!(value["b"][1], 2);
        assert_eq!(value["b"][2].to_string(), "-0.007");
        assert_eq!(value["c"].to_string(), "0.33333334");
        assert_eq!(value["a"].as_f64().unwrap() as f32, 0.3f32);
    }

    #[test]
    fn pages_report_their_continuation() {
        let page = query::Page {
            offset: 2,
            limit: 2,
        };
        let items = (0..5).map(|i| json!(i)).collect();
        let out = page.apply(items).unwrap();
        assert_eq!(out["items"], json!([2, 3]));
        assert_eq!(out["next_offset"], 4);
        let last = query::Page {
            offset: 4,
            limit: 2,
        }
        .apply((0..5).map(|i| json!(i)).collect())
        .unwrap();
        assert!(last["next_offset"].is_null());
        assert!(
            query::Page {
                offset: 0,
                limit: 0
            }
            .apply(Vec::new())
            .is_err()
        );
    }
}
