use std::{env, path::PathBuf, process};

use rmcp::{ServiceExt, transport::stdio};
use vre_mcp::VreMcpServer;

fn print_usage() {
    println!(
        "VRE MCP server\n\n\
         Usage:\n  vre-mcp <project.vre>\n\n\
         Starts an MCP server over stdio for one validated native VRE project.\n\
         Use --version or --help for this message."
    );
}

async fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let Some(first) = args.next() else {
        return Err("missing project path; run vre-mcp --help".to_owned());
    };

    let first_text = first.to_string_lossy();
    if first_text == "--help" || first_text == "-h" {
        print_usage();
        return Ok(());
    }
    if first_text == "--version" || first_text == "-V" {
        println!("vre-mcp {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.next().is_some() {
        return Err("vre-mcp accepts exactly one project path".to_owned());
    }

    let project_path = PathBuf::from(first);
    let server = VreMcpServer::open(&project_path)?;
    let running = server
        .serve(stdio())
        .await
        .map_err(|error| format!("cannot start MCP stdio transport: {error}"))?;
    running
        .waiting()
        .await
        .map_err(|error| format!("MCP server stopped with an error: {error}"))?;
    Ok(())
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("vre-mcp: {error}");
        process::exit(2);
    }
}
