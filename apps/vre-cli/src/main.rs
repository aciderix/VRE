use std::env;
use std::fs;
use std::path::Path;

use vre_cli::{build_demo_scene, export_obj, scene_summary};

fn print_usage() {
    println!(
        "VRE — AI-native 3D authoring and reconstruction environment\n\n         Usage:\n  vre demo [--output <file.obj>]\n  vre validate-demo\n  vre --version\n"
    );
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
                        output_path = Some(args.next().ok_or("--output requires a file path")?);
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
