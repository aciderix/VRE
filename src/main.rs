//! Thin filesystem adapter over the same project and operation APIs used by Studio and MCP.
mod mcp;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::Path;
use vre::{delivery, reconstruction, render, summary};
use vre_core::{Document, Error, ErrorCode, Project, ProjectFile, Result, read_json, write_atomic};

const HELP: &str = r#"VRE — agent-native 3D workshop
  vre new OUTPUT.vre ID NAME
  vre demo OUTPUT.vre
  vre open SOURCE.json OUTPUT.vre
  vre reconstruct CAPTURE.json OUTPUT.vre
  vre import INPUT.glb OUTPUT.vre
  vre inspect PROJECT [QUERY] | vre history PROJECT [LIMIT]
  vre call PROJECT TOOL [ARGUMENTS [OUTPUT.png]] [--views WORKSPACE]
  vre views WORKSPACE TOOL [ARGUMENTS [OUTPUT.png]]
  vre source PROJECT OUTPUT.json
  vre preview PROJECT EDIT.json [OUTPUT.png]
  vre apply PROJECT EDIT.json
  vre set PROJECT KEY NUMBER
  vre undo PROJECT | vre redo PROJECT
  vre render PROJECT OUTPUT.png [CAMERA.json]
  vre pick PROJECT X Y [CAMERA.json]
  vre fit PROJECT GOAL.json
  vre checkpoint PROJECT REFERENCE.png REGISTRATION.json DECISION.json NEW_DIRECTORY
  vre restore DIRECTORY NEW.vre
  vre register PROJECT REFERENCE.png REGISTRATION.json [SHEET.png]
  vre compare PROJECT REFERENCE.png SETTINGS.json [SHEET.png]
  vre clearance PROJECT SETTINGS.json | vre assembly PROJECT [QUERY]
  vre settle PROJECT SETTINGS
  vre assess PROJECT ASSESSMENT.json
  vre review PROJECT REVIEW.json | vre reviews PROJECT [QUERY]
  vre repair PROJECT PASS.json | vre revert PROJECT
  vre inlay PROJECT SETTINGS.json
  vre stroke PROJECT X Y RADIUS_M DISPLACEMENT_M [CAMERA.json]
  vre critique PROJECT [QUERY] | vre explore PROJECT SEARCH.json
  vre editability PROJECT [QUERY]
  vre remember PROJECT LIBRARY.json CARD.json
  vre recall LIBRARY.json QUERY
  vre age PROJECT SETTINGS.json
  vre lod PROJECT OUTPUT.vre RATIO
  vre views PROJECT OUTPUT.png
  vre turntable PROJECT OUTPUT.png
  vre bake PROJECT OUTPUT.png SIZE DISTANCE_M
  vre delivery PROJECT [QUERY [PROOF.png]]
  vre export PROJECT OUTPUT.glb [atlas|indexed]
  vre schema
  vre mcp PROJECT [OUTPUT.glb] [--views WORKSPACE]
PROJECT accepts either a VCL source or a .vre project. Editing commands replace
the project at that path. Use open to work on a copy. QUERY and ARGUMENTS are
inline JSON or a JSON file path; `call` accepts the same tool names and
arguments as the MCP server. See docs/quickstart.md."#;

fn parse<T: std::str::FromStr>(input: &str) -> Result<T> {
    input
        .parse()
        .map_err(|_| Error::invalid(format!("invalid number: {input}")).with_target(input))
}
/// Journal attribution for edits made through the CLI: `VRE_ACTOR` or `cli`.
fn actor() -> String {
    std::env::var("VRE_ACTOR").unwrap_or_else(|_| "cli".into())
}
/// Create a project at a new path. Never replaces an existing file.
fn initial(project: Project, path: &str) -> Result<Value> {
    ProjectFile::create(Path::new(path), &project)?;
    Ok(summary(&project))
}
/// Apply one change under the project lock and return the new summary.
fn update(path: &Path, change: impl FnOnce(&mut Project) -> Result<()>) -> Result<Value> {
    ProjectFile::update(path, |project| {
        project.set_actor(&actor());
        change(project)?;
        Ok(summary(project))
    })
}
/// Inline JSON when the argument starts with `{`, otherwise a JSON file.
fn json_argument(text: &str) -> Result<Value> {
    if text.trim_start().starts_with('{') {
        serde_json::from_str(text)
            .map_err(|e| Error::invalid(format!("invalid JSON argument: {e}")))
    } else {
        read_json(Path::new(text))
    }
}

/// Run a shared tool on the project at `path`, as the MCP server would.
fn tool(path: &Path, name: &str, args: Value) -> Result<vre::tools::Output> {
    tool_with(path, name, args, None)
}

/// Run a shared tool with an optional reference workspace.
fn tool_with(
    path: &Path,
    name: &str,
    args: Value,
    views: Option<&Path>,
) -> Result<vre::tools::Output> {
    let actor = actor();
    let host = vre::tools::Host {
        project: path,
        export: None,
        actor: &actor,
        control: vre_core::Control::new(),
        tasks: None,
        views,
    };
    vre::tools::call(&host, name, args)
}
fn artifact(input: &Path, output: &str, bytes: Vec<u8>) -> Result<Value> {
    let out = Path::new(output);
    if out.exists() && std::fs::canonicalize(out).ok() == std::fs::canonicalize(input).ok() {
        return Err("output would overwrite project".into());
    }
    write_atomic(out, &bytes)?;
    Ok(json!({"path":output,"bytes":bytes.len()}))
}
fn camera(args: &[String]) -> Result<render::Camera> {
    match args {
        [] => Ok(render::Camera::default()),
        [path] => read_json(Path::new(path)),
        _ => Err("expected at most one camera JSON file".into()),
    }
}

fn reference_png(reference: &str) -> Result<Vec<u8>> {
    let mut png = Vec::new();
    std::fs::File::open(reference)
        .and_then(|f| {
            f.take(vre::reference::MAX_PNG_BYTES as u64 + 1)
                .read_to_end(&mut png)
        })
        .map_err(|e| format!("{reference}: {e}"))?;
    Ok(png)
}

fn run(args: &[String]) -> Result<Value> {
    // `--views FILE` gives `call` a reference workspace, as for `vre mcp`.
    let mut workspace = None;
    let mut kept = Vec::new();
    if args.first().is_some_and(|c| c == "call") {
        let mut items = args.iter();
        while let Some(arg) = items.next() {
            if arg == "--views" {
                workspace = Some(items.next().ok_or_else(usage)?.clone());
            } else {
                kept.push(arg.clone());
            }
        }
    }
    let args = if workspace.is_some() { &kept[..] } else { args };
    match args {
        [cmd] if cmd == "schema" => return Ok(vre::schemas()),
        [cmd, path, query] if cmd == "recall" => {
            return vre::library::recall(&read_json(Path::new(path))?, query);
        }
        [cmd, dir, out] if cmd == "restore" => {
            let (project, manifest) = vre::checkpoint::verify(Path::new(dir))?;
            return Ok(json!({"checkpoint":manifest, "restored":initial(project, out)?}));
        }
        [cmd, workspace, name, rest @ ..] if cmd == "views" && rest.len() <= 2 => {
            let args = rest.first().map_or(Ok(json!({})), |a| json_argument(a))?;
            let (mut data, images) =
                vre::views::call(Some(Path::new(workspace)), &actor(), name, args)?;
            if let (Some(out), Some(png)) = (rest.get(1), images.first()) {
                write_atomic(Path::new(out), png)?;
                data["image"] = json!(out);
            }
            return Ok(data);
        }
        [cmd, out, id, name] if cmd == "new" => {
            let document: Document = serde_json::from_value(
                json!({"version":1,"id":id,"name":name,"brief":"","parts":[]}),
            )
            .map_err(|e| e.to_string())?;
            return initial(Project::new(document)?, out);
        }
        [cmd, out] if cmd == "demo" => return initial(vre::relic()?, out),
        [cmd, input, out] if cmd == "open" => {
            return initial(Project::load(Path::new(input))?, out);
        }
        [cmd, input, out] if cmd == "reconstruct" => {
            let doc = reconstruction::reconstruct(&read_json(Path::new(input))?)?;
            return initial(Project::new(doc)?, out);
        }
        [cmd, input, out] if cmd == "import" => {
            let mut data = Vec::new();
            const MAX: u64 = 64 * 1024 * 1024;
            std::fs::File::open(input)
                .and_then(|f| f.take(MAX + 1).read_to_end(&mut data))
                .map_err(|e| e.to_string())?;
            if data.len() > MAX as usize {
                return Err(Error::limit("input exceeds 64 MiB"));
            }
            return initial(Project::new(delivery::import_glb(&data)?)?, out);
        }
        _ => {}
    }
    let [cmd, input, rest @ ..] = args else {
        return Err(usage());
    };
    let path = Path::new(input);
    match (cmd.as_str(), rest) {
        ("set", [key, value]) => {
            let value = parse(value)?;
            return update(path, |project| project.set(key, value));
        }
        ("undo", []) => return update(path, Project::undo),
        ("revert", []) => return update(path, |project| project.revert(project.revision())),
        ("review" | "repair", [args]) => return Ok(tool(path, cmd, json_argument(args)?)?.data),
        ("redo", []) => return update(path, Project::redo),
        ("apply", [edit]) => {
            let edit: vre::Edit = read_json(Path::new(edit))?;
            return update(path, |project| edit.commit(project));
        }
        ("inspect" | "critique" | "editability" | "reviews" | "assembly" | "settle", query)
            if query.len() <= 1 =>
        {
            let args = query.first().map_or(Ok(json!({})), |q| json_argument(q))?;
            return Ok(tool(path, cmd, args)?.data);
        }
        ("history", limit) if limit.len() <= 1 => {
            let args = match limit.first() {
                Some(n) => json!({"limit": parse::<usize>(n)?}),
                None => json!({}),
            };
            return Ok(tool(path, "history", args)?.data);
        }
        ("call", [name, args @ ..]) if args.len() <= 2 => {
            let image = args.get(1);
            let args = args.first().map_or(Ok(json!({})), |a| json_argument(a))?;
            let output = tool_with(path, name, args, workspace.as_deref().map(Path::new))?;
            let mut result = json!({"data": output.data});
            if let (Some(out), Some(png)) = (image, output.images.first()) {
                write_atomic(Path::new(out), png)?;
                result["image"] = json!(out);
            } else if !output.images.is_empty() {
                use base64::{Engine, engine::general_purpose::STANDARD};
                result["images_png_base64"] = json!(
                    output
                        .images
                        .iter()
                        .map(|png| STANDARD.encode(png))
                        .collect::<Vec<_>>()
                );
            }
            return Ok(result);
        }
        _ => {}
    }
    let project = Project::load(path)?;
    match (cmd.as_str(), rest) {
        ("assess", [settings]) => {
            vre::assessment::assess(&project, &read_json(Path::new(settings))?)
        }
        ("clearance", [settings]) => {
            vre::clearance::measure(&project.scene()?, &read_json(Path::new(settings))?)
        }
        ("checkpoint", [reference, settings, decision, dir]) => {
            let manifest = vre::checkpoint::save(
                &project,
                &reference_png(reference)?,
                &read_json(Path::new(settings))?,
                &read_json(Path::new(decision))?,
                Path::new(dir),
            )?;
            Ok(json!(manifest))
        }
        ("compare" | "register", [reference, settings, output @ ..]) if output.len() <= 1 => {
            let png = reference_png(reference)?;
            let settings_path = Path::new(settings);
            let want_sheet = !output.is_empty();
            let (mut report, sheet) = if cmd == "register" {
                let spec = read_json(settings_path)?;
                if want_sheet {
                    let result = vre::reference::diagnose(&project, &png, &spec)?;
                    (json!(result.alignment), Some(result.sheet))
                } else {
                    (
                        json!(vre::reference::register(&project, &png, &spec)?),
                        None,
                    )
                }
            } else {
                let result = vre::reference::compare(
                    &project,
                    &png,
                    &read_json(settings_path)?,
                    want_sheet,
                )?;
                (result.report, result.sheet_png)
            };
            if let (Some(out), Some(bytes)) = (output.first(), sheet) {
                let destination = Path::new(out);
                if destination.exists()
                    && [reference, settings].iter().any(|source| {
                        std::fs::canonicalize(source).ok()
                            == std::fs::canonicalize(destination).ok()
                    })
                {
                    return Err("comparison output would overwrite an input".into());
                }
                report["sheet"] = artifact(path, out, bytes)?;
            }
            Ok(report)
        }
        ("preview", [edit, output @ ..]) if output.len() <= 1 => {
            let edit: vre::Edit = read_json(Path::new(edit))?;
            let (mut result, preview) = edit.preview_diff(&project)?;
            if let Some(output) = output.first() {
                result["image"] = artifact(
                    path,
                    output,
                    render::render(&preview, &Default::default())?.png()?,
                )?;
            }
            Ok(result)
        }
        ("render", [out, settings @ ..]) => {
            let frame = render::render(&project.scene()?, &camera(settings)?)?;
            let mut result = artifact(path, out, frame.png()?)?;
            result["report"] = vre::tools::query::render(frame.report(), Default::default());
            Ok(result)
        }
        ("pick", [x, y, settings @ ..]) => {
            render::render(&project.scene()?, &camera(settings)?)?.inspect(parse(x)?, parse(y)?)
        }
        ("fit", [goal]) => vre::fit::solve(project.document(), &read_json(Path::new(goal))?),
        ("inlay", [settings]) => Ok(json!(vre::annotation::inlay(
            &project,
            &read_json(Path::new(settings))?
        )?)),
        ("stroke", [x, y, r, d, settings @ ..]) => {
            let change = vre::annotation::stroke(
                project.document(),
                &camera(settings)?,
                [parse(x)?, parse(y)?],
                parse(r)?,
                parse(d)?,
            )?;
            Ok(json!(vre::Edit {
                revision: project.revision(),
                label: "Projected stroke".into(),
                changes: vec![change]
            }))
        }
        ("explore", [search]) => {
            vre::review::explore(project.document(), &read_json(Path::new(search))?)
        }
        ("remember", [library, card]) => {
            let library_path = Path::new(library);
            // Appending is a read-modify-write: queue concurrent writers.
            let _lock = vre_core::lock(library_path)?;
            let mut store = if library_path.try_exists().map_err(|e| e.to_string())? {
                read_json(library_path)?
            } else {
                vre::library::Library::default()
            };
            vre::library::remember(project.document(), &mut store, read_json(Path::new(card))?)?;
            artifact(
                path,
                library,
                serde_json::to_vec_pretty(&store).map_err(|e| e.to_string())?,
            )
        }
        ("age", [settings]) => {
            let changes =
                vre::aging::propose(project.document(), &read_json(Path::new(settings))?)?;
            Ok(json!(vre::Edit {
                label: "Rain and high-water patina".into(),
                revision: project.revision(),
                changes
            }))
        }
        ("lod", [output, ratio]) => initial(
            Project::new(vre::lod::lod(project.document(), parse(ratio)?)?)?,
            output,
        ),
        ("views" | "turntable", [output]) => {
            let (png, cameras) = render::contact_sheet(&project.scene()?, cmd == "turntable")?;
            let mut result = artifact(path, output, png)?;
            result["cameras"] = json!(cameras);
            Ok(result)
        }
        ("bake", [out, size, distance]) => artifact(
            path,
            out,
            delivery::bake_ao(&project.scene()?, parse(size)?, parse(distance)?)?,
        ),
        ("delivery", args) if args.len() <= 2 => {
            let query = args.first().map_or(Ok(json!({})), |q| json_argument(q))?;
            let mut request: delivery::Request =
                serde_json::from_value(query).map_err(|e| Error::invalid(e.to_string()))?;
            if args.len() == 2 {
                request.proof_camera.get_or_insert_default();
            } else if request.proof_camera.is_some() {
                return Err(Error::invalid(
                    "supply a PNG destination for proof_camera or use vre call",
                ));
            }
            let mut package = delivery::prepare(&project, &request)?;
            if let (Some(out), Some(png)) = (args.get(1), package.proof) {
                if Path::new(out).exists()
                    && std::fs::canonicalize(out).ok() == std::fs::canonicalize(&args[0]).ok()
                {
                    return Err(Error::invalid("proof would overwrite its query"));
                }
                package.report["sheet"] = artifact(path, out, png)?;
            }
            Ok(package.report)
        }
        ("export", [out, profile @ ..]) if profile.len() <= 1 => {
            let profile = profile.first().map_or("atlas", String::as_str);
            let host = vre::tools::Host {
                project: path,
                export: Some(Path::new(out)),
                actor: "cli",
                control: vre_core::Control::new(),
                tasks: None,
                views: None,
            };
            Ok(vre::tools::call(
                &host,
                "export_glb",
                json!({"revision":project.revision(),"profile":profile}),
            )?
            .data)
        }
        ("source", [out]) => artifact(
            path,
            out,
            serde_json::to_vec_pretty(project.document()).map_err(|e| e.to_string())?,
        ),
        _ => Err(usage()),
    }
}

fn usage() -> Error {
    Error::invalid("unknown command or wrong number of arguments").with_hint(HELP)
}

/// Log to stderr when `VRE_LOG` names a level: error, warn, info, debug or trace.
/// Stdout stays reserved for results and MCP messages.
fn init_logging() {
    let Ok(level) = std::env::var("VRE_LOG") else {
        return;
    };
    let level = match level.to_ascii_lowercase().as_str() {
        "error" => tracing::Level::ERROR,
        "warn" => tracing::Level::WARN,
        "info" => tracing::Level::INFO,
        "debug" => tracing::Level::DEBUG,
        "trace" => tracing::Level::TRACE,
        _ => return,
    };
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .try_init();
}

fn execute() -> Result<()> {
    init_logging();
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "help" | "-h" | "--help") {
        println!("{HELP}");
        return Ok(());
    }
    if args[0] == "mcp" {
        // `--views FILE` may appear anywhere after the project.
        let mut positional = Vec::new();
        let mut views = None;
        let mut rest = args[1..].iter();
        while let Some(arg) = rest.next() {
            if arg == "--views" {
                views = Some(rest.next().ok_or_else(usage)?.as_str());
            } else {
                positional.push(arg.as_str());
            }
        }
        if !(1..=2).contains(&positional.len()) {
            return Err(usage());
        }
        return mcp::serve(Path::new(positional[0]), positional.get(1).copied(), views);
    }
    let mut result = run(&args)?;
    vre::tools::tidy(&mut result);
    match writeln!(std::io::stdout().lock(), "{result}") {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(Error::new(ErrorCode::Io, format!("stdout: {e}")))
        }
        _ => Ok(()),
    }
}
fn main() -> std::process::ExitCode {
    match execute() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            let mut report = json!({"error":error});
            vre::tools::tidy(&mut report);
            eprintln!("{report}");
            std::process::ExitCode::FAILURE
        }
    }
}
