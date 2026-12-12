//! Newline-delimited JSON-RPC on stdio. The host chooses the only two writable
//! paths, never the caller. A tool request works on a fresh snapshot of one project.
use base64::{Engine, engine::general_purpose::STANDARD};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{BufRead, Read, Write};
use std::path::Path;
use vre::{
    Edit, delivery,
    render::{self, Camera},
    summary,
};
use vre_core::{Document, Error, Project, ProjectFile, Result};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AtRevision {
    revision: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Pick {
    camera: Camera,
    pixel: [u32; 2],
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Show {
    #[serde(default)]
    camera: Camera,
    #[serde(default)]
    preview: Option<Edit>,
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
    settings: vre::reference::Registration,
    /// Base64-encoded PNG, without data URI prefix. No file paths.
    png_base64: String,
    #[serde(default)]
    include_sheet: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Compare {
    settings: vre::reference::Review,
    /// Base64-encoded PNG, without data URI prefix. No file paths.
    png_base64: String,
    #[serde(default)]
    include_sheet: bool,
}

fn tools(export: bool) -> Value {
    macro_rules! tool {
        ($name:literal,$ty:ty,$help:literal)=>{json!({"name":$name,"description":$help,"inputSchema":schemars::schema_for!($ty)})}
    }
    let mut list = vec![
        tool!(
            "create",
            Document,
            "Create the host project from a VCL v1 document. Fails if it exists. See vre://schema for shape types."
        ),
        tool!(
            "summary",
            Empty,
            "Read the current revision, brief, numeric parameters and undo state."
        ),
        tool!(
            "inspect",
            Empty,
            "Inspect named parts, world bounds in metres, topology and candidate contacts."
        ),
        tool!(
            "preview",
            Edit,
            "Validate an edit against its revision and report geometry changes without writing."
        ),
        tool!(
            "apply",
            Edit,
            "Commit the entire validated edit to the current revision. Use preview before applying."
        ),
        tool!(
            "render",
            Show,
            "Return a PNG and visible part IDs at the given camera. An optional preview edit is never committed."
        ),
        tool!(
            "pick",
            Pick,
            "Identify the nearest visible part and world point at a pixel. Origin is upper left."
        ),
        tool!(
            "assess",
            vre::assessment::Assessment,
            "Check an evidence-based five-criterion critique and regressions per feature in two distinct views. Missing grades remain pending."
        ),
        tool!(
            "register",
            Register,
            "Verify an original PNG by SHA-256, fit an orthographic camera from named part landmarks and return settings for compare. Read-only."
        ),
        tool!(
            "compare",
            Compare,
            "Measure a registered reference PNG and rank local edits without modifying the project. Optional four-panel image."
        ),
        tool!(
            "clearance",
            vre::clearance::Clearance,
            "Measure minimum unsigned surface separation and locate witnesses on two named mesh parts in metres."
        ),
        tool!(
            "inlay",
            vre::annotation::Inlay,
            "Propose a raised trim as a new child of one visible target. Checks every pixel traversed by the centerline. Preview before applying."
        ),
        tool!(
            "stroke",
            Stroke,
            "Propose a local sculpt edit along the picked surface normal. Radius and signed displacement in metres."
        ),
        tool!(
            "fit",
            vre::fit::Goal,
            "Propose a change to fit one parameter to a normalized silhouette, with before and after IoU."
        ),
        tool!(
            "critique",
            Empty,
            "Review projected coverage and geometry, returning localized findings for visual review."
        ),
        tool!(
            "explore",
            vre::review::Search,
            "Evaluate isolated parameter alternatives. Return changes and comparable views' metrics."
        ),
        tool!(
            "age",
            vre::aging::Aging,
            "Propose a reversible material edit based on exposure and a high-water mark."
        ),
        tool!(
            "undo",
            AtRevision,
            "Undo the last commit at the specified project revision."
        ),
        tool!(
            "redo",
            AtRevision,
            "Redo one undone commit at the specified project revision."
        ),
    ];
    if export {
        list.push(tool!(
            "export_glb",
            AtRevision,
            "Write the current scene to the GLB path set by the host, replacing that export."
        ))
    }
    json!({"tools":list})
}

fn decode<T: serde::de::DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|e| Error::invalid(format!("invalid arguments: {e}")))
}

fn content(value: Value) -> Value {
    json!({"type":"text","text":value.to_string()})
}

struct Host<'a> {
    project: &'a Path,
    export: Option<&'a str>,
    /// Journal attribution, `mcp:CLIENT` once the client has introduced itself.
    actor: RefCell<String>,
}
impl Host<'_> {
    /// Apply one change under the project lock, attributed to the client.
    fn update(&self, change: impl FnOnce(&mut Project) -> Result<()>) -> Result<Value> {
        ProjectFile::update(self.project, |project| {
            project.set_actor(&self.actor.borrow());
            change(project)?;
            Ok(summary(project))
        })
    }

    fn call(&self, name: &str, args: Value) -> Result<Value> {
        let mut blocks = Vec::new();
        let data = if name == "create" {
            let project = Project::new(decode(args)?)?;
            ProjectFile::create(self.project, &project).map_err(|e| match e.code {
                vre_core::ErrorCode::AlreadyExists => e.context("project already exists"),
                _ => e,
            })?;
            summary(&project)
        } else {
            let project = Project::load(self.project)?;
            let doc = project.document();
            match name {
                "summary" | "inspect" => {
                    let _: Empty = decode(args)?;
                    if name == "summary" {
                        summary(&project)
                    } else {
                        vre::inspect(&project)?
                    }
                }
                "preview" => {
                    let edit: Edit = decode(args)?;
                    vre::diff(&project.scene()?, &edit.preview(&project)?)
                }
                "apply" => {
                    let edit: Edit = decode(args)?;
                    self.update(|project| edit.commit(project))?
                }
                "render" => {
                    let Show { camera, preview } = decode(args)?;
                    let scene = if let Some(edit) = preview {
                        edit.preview(&project)?
                    } else {
                        project.scene()?
                    };
                    let frame = render::render(&scene, &camera)?;
                    blocks.push(json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(frame.png()?)}));
                    frame.report()
                }
                "pick" => {
                    let Pick {
                        camera,
                        pixel: [x, y],
                    } = decode(args)?;
                    render::render(&project.scene()?, &camera)?.inspect(x, y)?
                }
                "assess" => vre::assessment::assess(&project, &decode(args)?)?,
                "clearance" => vre::clearance::measure(&project.scene()?, &decode(args)?)?,
                "register" => {
                    let Register {
                        settings,
                        png_base64,
                        include_sheet,
                    } = decode(args)?;
                    let png = STANDARD
                        .decode(png_base64)
                        .map_err(|_| "invalid base64 reference PNG")?;
                    if include_sheet {
                        let result = vre::reference::diagnose(&project, &png, &settings)?;
                        blocks.push(json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(result.sheet)}));
                        json!(result.alignment)
                    } else {
                        json!(vre::reference::register(&project, &png, &settings)?)
                    }
                }
                "compare" => {
                    let Compare {
                        settings,
                        png_base64,
                        include_sheet,
                    } = decode(args)?;
                    let png = STANDARD
                        .decode(png_base64)
                        .map_err(|_| "invalid base64 reference PNG")?;
                    let comparison =
                        vre::reference::compare(&project, &png, &settings, include_sheet)?;
                    if let Some(sheet) = comparison.sheet_png {
                        blocks.push(json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(sheet)}));
                    }
                    comparison.report
                }
                "inlay" => json!(vre::annotation::inlay(&project, &decode(args)?)?),
                "stroke" => {
                    let Stroke {
                        camera,
                        pixel,
                        radius_m,
                        displacement_m,
                    } = decode(args)?;
                    let change =
                        vre::annotation::stroke(doc, &camera, pixel, radius_m, displacement_m)?;
                    json!(Edit {
                        revision: project.revision(),
                        label: "Projected stroke".into(),
                        changes: vec![change]
                    })
                }
                "critique" => {
                    let _: Empty = decode(args)?;
                    vre::review::critique(doc)?
                }
                "explore" => vre::review::explore(doc, &decode(args)?)?,
                "age" => json!(Edit {
                    revision: project.revision(),
                    label: "Rain and high-water patina".into(),
                    changes: vre::aging::propose(doc, &decode(args)?)?
                }),
                "fit" => vre::fit::solve(doc, &decode(args)?)?,
                "undo" | "redo" => {
                    let AtRevision { revision } = decode(args)?;
                    self.update(|project| {
                        if revision != project.revision() {
                            return Err(Error::stale(revision, project.revision()));
                        }
                        if name == "undo" {
                            project.undo()
                        } else {
                            project.redo()
                        }
                    })?
                }
                "export_glb" => {
                    let AtRevision { revision } = decode(args)?;
                    if revision != project.revision() {
                        return Err(Error::stale(revision, project.revision()));
                    }
                    {
                        let path = self.export.ok_or_else(|| {
                            Error::precondition("no GLB destination was configured")
                                .with_hint("start the server as `vre mcp PROJECT OUTPUT.glb`")
                        })?;
                        super::artifact(self.project, path, delivery::glb(&project.scene()?)?)?
                    }
                }
                _ => return Err(Error::not_found("tool", name)),
            }
        };
        blocks.insert(0, content(data));
        Ok(json!({"content":blocks,"isError":false}))
    }

    fn request(&self, method: &str, mut params: Value) -> Result<Value, (i32, String)> {
        match method {
            "initialize" => {
                if let Some(client) = params["clientInfo"]["name"].as_str() {
                    let version = params["clientInfo"]["version"].as_str().unwrap_or("");
                    *self.actor.borrow_mut() = if version.is_empty() {
                        format!("mcp:{client}")
                    } else {
                        format!("mcp:{client}/{version}")
                    };
                }
                let supported = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
                let version = params["protocolVersion"]
                    .as_str()
                    .filter(|v| supported.contains(v))
                    .unwrap_or(supported[0]);
                Ok(
                    json!({"protocolVersion":version,"capabilities":{"tools":{},"resources":{}},
                    "serverInfo":{"name":"vre","version":env!("CARGO_PKG_VERSION")}}),
                )
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(tools(self.export.is_some())),
            "tools/call" => {
                let args = params
                    .get_mut("arguments")
                    .map(Value::take)
                    .unwrap_or_else(|| json!({}));
                let name = params["name"]
                    .as_str()
                    .ok_or((-32602, "missing tool name".into()))?;
                Ok(self.call(name, args).unwrap_or_else(
                    |e| json!({"isError":true,"content":[content(json!({"error": e}))]}),
                ))
            }
            "resources/list" => Ok(json!({"resources":[
                {"uri":"vre://schema","name":"VCL and operation schemas","mimeType":"application/json"},
                {"uri":"vre://source","name":"Active VCL document","mimeType":"application/json"}
            ]})),
            "resources/read" => {
                let uri = params["uri"]
                    .as_str()
                    .ok_or((-32602, "expected uri".into()))?;
                let data = match uri {
                    "vre://schema" => vre::schemas(),
                    "vre://source" => json!(
                        Project::load(self.project)
                            .map_err(|e| (-32002, e.message))?
                            .document()
                    ),
                    _ => return Err((-32002, "unknown resource".into())),
                };
                Ok(
                    json!({"contents":[{"uri":uri,"mimeType":"application/json","text":data.to_string()}]}),
                )
            }
            _ => Err((-32601, "method not found".into())),
        }
    }

    fn respond(&self, line: &[u8]) -> Option<Value> {
        let request: Value = match serde_json::from_slice(line) {
            Ok(v) => v,
            Err(_) => return Some(failure(Value::Null, -32700, "parse error")),
        };
        let id = request["id"].clone();
        if request["jsonrpc"] != "2.0"
            || !request["method"].is_string()
            || !(id.is_null() || id.is_string() || id.is_number())
        {
            return Some(failure(id, -32600, "invalid request"));
        }
        // Never run an edit in response to a notification.
        request.get("id")?;
        let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
        if !params.is_object() {
            return Some(failure(id, -32602, "expected object parameters"));
        }
        Some(match self.request(request["method"].as_str()?, params) {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err((code, message)) => failure(id, code, &message),
        })
    }
}
fn failure(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub fn serve(project: &Path, export: Option<&str>) -> Result<()> {
    let host = Host {
        project,
        export,
        actor: RefCell::new("mcp".into()),
    };
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    let mut line = Vec::new();
    const LIMIT: u64 = 8 * 1024 * 1024;
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(LIMIT + 1)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        if n as u64 > LIMIT {
            return Err(Error::limit("MCP request exceeds 8 MiB"));
        }
        if let Some(response) = host.respond(&line) {
            writeln!(output, "{response}")
                .and_then(|_| output.flush())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
