use std::env;
use std::fs;
use std::path::Path;

use serde_json::json;
use vre_agent::{AgentOperationDocument, AgentSession, inspect_project, render_diagnostic_views};
use vre_cli::{build_demo_project, build_demo_scene, export_obj, scene_summary};
use vre_io::export_glb;
use vre_project::ProjectStore;
use vre_viewport::{MAX_VIEWPORT_DIMENSION, MAX_VIEWPORT_PIXELS};

fn print_usage() {
    println!(
        r#"VRE — AI-native 3D authoring and reconstruction environment

Usage:
  vre demo [--output <file.obj>]
  vre create-demo <project.vre>
  vre inspect <project.vre>
  vre inspect-agent <project.vre> [--output <report.json>] [--render-dir <directory>] [--size <width>x<height>]
  vre preview-op <project.vre> <operation.json>
  vre apply-op <project.vre> <operation.json> <output.vre>
  vre validate-project <project.vre>
  vre export-obj <project.vre> <output.obj>
  vre export-glb <project.vre> <output.glb>
  vre validate-demo
  vre --version
"#
    );
}

fn required_path(args: &mut impl Iterator<Item = String>, name: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{name} requires a file path"))
}

fn parse_viewport_size(value: &str) -> Result<(usize, usize), String> {
    let (width, height) = value
        .split_once('x')
        .ok_or_else(|| "viewport size must use WIDTHxHEIGHT, for example 512x512".to_owned())?;
    if height.contains('x') {
        return Err("viewport size must contain exactly one x separator".into());
    }
    let width = width
        .parse::<usize>()
        .map_err(|_| "viewport width must be a positive integer".to_owned())?;
    let height = height
        .parse::<usize>()
        .map_err(|_| "viewport height must be a positive integer".to_owned())?;
    let pixels = width
        .checked_mul(height)
        .ok_or_else(|| "viewport pixel count overflows this platform".to_owned())?;
    if width == 0
        || height == 0
        || width > MAX_VIEWPORT_DIMENSION
        || height > MAX_VIEWPORT_DIMENSION
        || pixels > MAX_VIEWPORT_PIXELS
    {
        return Err(format!(
            "viewport size exceeds supported limits (max dimension {MAX_VIEWPORT_DIMENSION}, max pixels {MAX_VIEWPORT_PIXELS})"
        ));
    }
    Ok((width, height))
}

fn run_agent_inspection(args: &mut impl Iterator<Item = String>) -> Result<(), String> {
    let project_path = required_path(args, "inspect-agent")?;
    let mut output_path = None;
    let mut render_dir = None;
    let mut size = (512_usize, 512_usize);

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--output" => output_path = Some(required_path(args, "--output")?),
            "--render-dir" => render_dir = Some(required_path(args, "--render-dir")?),
            "--size" => {
                let value = required_path(args, "--size")?;
                size = parse_viewport_size(&value)?;
            }
            other => return Err(format!("unknown inspect-agent argument: {other}")),
        }
    }

    let project = ProjectStore::load(&project_path).map_err(|error| error.to_string())?;
    let inspection = inspect_project(&project).map_err(|error| error.to_string())?;
    let mut visual_diagnostics = Vec::new();

    if let Some(directory) = render_dir {
        fs::create_dir_all(&directory).map_err(|error| {
            format!("cannot create diagnostic render directory {directory}: {error}")
        })?;
        for scene in project.scenes() {
            let views = render_diagnostic_views(scene, size.0, size.1)
                .map_err(|error| error.to_string())?;
            for view in views {
                let filename = format!("scene-{}-{}.png", scene.id(), view.name);
                let target = Path::new(&directory).join(filename);
                image::save_buffer(
                    &target,
                    &view.frame.rgba,
                    view.frame.width as u32,
                    view.frame.height as u32,
                    image::ColorType::Rgba8,
                )
                .map_err(|error| {
                    format!(
                        "cannot write diagnostic image {}: {error}",
                        target.display()
                    )
                })?;

                visual_diagnostics.push(json!({
                    "scene_id": scene.id().get(),
                    "view": view.name,
                    "path": target.display().to_string(),
                    "width": view.frame.width,
                    "height": view.frame.height,
                    "camera": view.camera,
                    "stats": view.stats,
                }));
            }
        }
    }

    let document = json!({
        "format": "vre.agent_inspection",
        "schema_version": 1,
        "inspection": inspection,
        "visual_diagnostics": visual_diagnostics,
    });
    let serialized = serde_json::to_string_pretty(&document).map_err(|error| error.to_string())?;

    if let Some(path) = output_path {
        let target = Path::new(&path);
        if let Some(parent) = target
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(target, &serialized).map_err(|error| {
            format!(
                "cannot write inspection report {}: {error}",
                target.display()
            )
        })?;
    }

    println!("{serialized}");
    Ok(())
}

fn load_operation_document(path: &str) -> Result<AgentOperationDocument, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("cannot read operation request {path}: {error}"))?;
    let document: AgentOperationDocument = serde_json::from_str(&source)
        .map_err(|error| format!("invalid operation request {path}: {error}"))?;
    document
        .validate_schema()
        .map_err(|error| error.to_string())?;
    Ok(document)
}

fn run_preview_operation(project_path: &str, request_path: &str) -> Result<(), String> {
    let project = ProjectStore::load(project_path).map_err(|error| error.to_string())?;
    let document = load_operation_document(request_path)?;
    let session = AgentSession::new(project).map_err(|error| error.to_string())?;
    let plan = session
        .preview(&document.request)
        .map_err(|error| error.to_string())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&plan).map_err(|error| error.to_string())?
    );
    Ok(())
}

fn run_apply_operation(
    project_path: &str,
    request_path: &str,
    output_path: &str,
) -> Result<(), String> {
    let project = ProjectStore::load(project_path).map_err(|error| error.to_string())?;
    let document = load_operation_document(request_path)?;
    let mut session = AgentSession::new(project).map_err(|error| error.to_string())?;
    let receipt = session
        .apply(document.request)
        .map_err(|error| error.to_string())?;
    ProjectStore::save(output_path, session.project()).map_err(|error| error.to_string())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&receipt).map_err(|error| error.to_string())?
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let Some(command) = args.next() else {
        print_usage();
        return Ok(());
    };

    match command.as_str() {
        "--version" | "-V" => println!("vre {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "help" => print_usage(),
        "demo" => {
            let mut output_path = None;
            while let Some(argument) = args.next() {
                match argument.as_str() {
                    "--output" | "-o" => {
                        output_path = Some(required_path(&mut args, "--output")?);
                    }
                    other => return Err(format!("unknown demo argument: {other}")),
                }
            }

            let scene = build_demo_scene()?;
            print!("{}", scene_summary(&scene));
            if let Some(path) = output_path {
                let obj = export_obj(&scene)?;
                let target = Path::new(&path);
                if let Some(parent) = target
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                {
                    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                }
                fs::write(target, obj).map_err(|error| error.to_string())?;
                println!("Wrote OBJ export to {}", target.display());
            }
        }
        "create-demo" => {
            let path = required_path(&mut args, "create-demo")?;
            if args.next().is_some() {
                return Err("create-demo accepts exactly one project path".into());
            }
            let project = build_demo_project()?;
            ProjectStore::save(&path, &project).map_err(|error| error.to_string())?;
            println!("Created {}", project.summary());
            println!("Saved native project to {path}");
        }
        "inspect" => {
            let path = required_path(&mut args, "inspect")?;
            if args.next().is_some() {
                return Err("inspect accepts exactly one project path".into());
            }
            let project = ProjectStore::load(&path).map_err(|error| error.to_string())?;
            println!("{}", project.summary());
            for scene in project.scenes() {
                println!("{}", scene_summary(scene));
            }
        }
        "inspect-agent" => run_agent_inspection(&mut args)?,
        "preview-op" => {
            let project_path = required_path(&mut args, "preview-op")?;
            let request_path = required_path(&mut args, "preview-op")?;
            if args.next().is_some() {
                return Err(
                    "preview-op accepts a project path and an operation request path".into(),
                );
            }
            run_preview_operation(&project_path, &request_path)?;
        }
        "apply-op" => {
            let project_path = required_path(&mut args, "apply-op")?;
            let request_path = required_path(&mut args, "apply-op")?;
            let output_path = required_path(&mut args, "apply-op")?;
            if args.next().is_some() {
                return Err(
                    "apply-op accepts input project, operation request, and output project paths"
                        .into(),
                );
            }
            run_apply_operation(&project_path, &request_path, &output_path)?;
        }
        "validate-project" => {
            let path = required_path(&mut args, "validate-project")?;
            if args.next().is_some() {
                return Err("validate-project accepts exactly one project path".into());
            }
            let project = ProjectStore::load(&path).map_err(|error| error.to_string())?;
            project.validate().map_err(|error| error.to_string())?;
            println!("PASS: {}", project.summary());
        }
        "export-glb" => {
            let project_path = required_path(&mut args, "export-glb")?;
            let output_path = required_path(&mut args, "export-glb")?;
            if args.next().is_some() {
                return Err("export-glb accepts a project path and an output path".into());
            }
            let project = ProjectStore::load(&project_path).map_err(|error| error.to_string())?;
            let scene = project
                .scenes()
                .first()
                .ok_or("project contains no scenes to export")?;
            let bytes = export_glb(scene).map_err(|error| error.to_string())?;
            let target = Path::new(&output_path);
            if let Some(parent) = target
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(target, bytes).map_err(|error| error.to_string())?;
            println!("Exported scene {} to {}", scene.id(), target.display());
        }
        "export-obj" => {
            let project_path = required_path(&mut args, "export-obj")?;
            let output_path = required_path(&mut args, "export-obj")?;
            if args.next().is_some() {
                return Err("export-obj accepts a project path and an output path".into());
            }
            let project = ProjectStore::load(&project_path).map_err(|error| error.to_string())?;
            let scene = project
                .scenes()
                .first()
                .ok_or("project contains no scenes to export")?;
            let obj = export_obj(scene)?;
            let target = Path::new(&output_path);
            if let Some(parent) = target
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(target, obj).map_err(|error| error.to_string())?;
            println!("Exported scene {} to {}", scene.id(), target.display());
        }
        "validate-demo" => {
            let scene = build_demo_scene()?;
            scene.validate().map_err(|error| error.to_string())?;
            println!(
                "PASS: {} nodes, {} components, all attached meshes valid",
                scene.node_count(),
                scene.component_count()
            );
        }
        other => {
            print_usage();
            return Err(format!("unknown command: {other}"));
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(2);
    }
}
