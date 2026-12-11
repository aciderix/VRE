use std::env;
use std::fs;
use std::path::Path;

use vre_cli::{build_demo_project, build_demo_scene, export_obj, scene_summary};
use vre_io::export_glb;
use vre_project::ProjectStore;

fn print_usage() {
    println!(
        "VRE — AI-native 3D authoring and reconstruction environment\n\n\
         Usage:\n\
           vre demo [--output <file.obj>]\n\
           vre create-demo <project.vre>\n\
           vre inspect <project.vre>\n\
           vre validate-project <project.vre>\n\
           vre export-obj <project.vre> <output.obj>\\n\\
           vre export-glb <project.vre> <output.glb>\n\
           vre validate-demo\n\
           vre --version\n"
    );
}

fn required_path(args: &mut impl Iterator<Item = String>, name: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{name} requires a file path"))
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
