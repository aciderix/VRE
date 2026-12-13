//! MCP over stdio: newline-delimited JSON-RPC 2.0. A thin transport over
//! `vre::tools`. The host chooses the project and the optional GLB
//! destination; callers never pass filesystem paths. Each request reads a
//! fresh snapshot of the project, and edits run under the project lock.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::path::Path;
use vre::tools::{self, Host, query};
use vre_core::{Error, Project, Result};

const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Guidance returned at initialization, so a client knows the intended loop.
const INSTRUCTIONS: &str = "VRE edits one 3D project chosen by the host. \
Start with summary, then read only what you need: inspect and critique return bounded summaries \
(ask detail \"parts\" with offset and limit for pages, \"full\" only when necessary); source returns \
selected VCL nodes. Plan an edit at the current revision, preview it, render it with the edit as \
preview, then apply. Parameters declare unit and range; out-of-range values fail. Every error has a \
code: re-read the summary after stale_revision, retry after busy or conflict. Undo reverses a commit; \
history shows who changed what. Grades in assess come from you; VRE measures but never judges art. \
To close the review loop: review stores your located critique (accept sets the baseline), repair \
runs one hypothesis with at most two changes and commits only if its checks pass, and revert \
restores the accepted state after a regression.";

fn text(value: &Value) -> Value {
    json!({"type":"text","text":value.to_string()})
}

struct Server<'a> {
    project: &'a Path,
    export: Option<&'a Path>,
    /// Journal attribution, `mcp:CLIENT` once the client has introduced itself.
    actor: String,
}

impl Server<'_> {
    fn tools_list(&self) -> Value {
        let tools: Vec<_> = tools::catalog(self.export.is_some())
            .into_iter()
            .map(|t| {
                json!({
                    "name": t.name, "description": t.description, "inputSchema": t.schema,
                    "annotations": {
                        "readOnlyHint": t.hints.read_only,
                        "destructiveHint": t.hints.destructive,
                        "idempotentHint": t.hints.idempotent,
                        "openWorldHint": false
                    }
                })
            })
            .collect();
        json!({"tools": tools})
    }

    fn call(&self, name: &str, args: Value) -> Value {
        let host = Host {
            project: self.project,
            export: self.export,
            actor: &self.actor,
        };
        match tools::call(&host, name, args) {
            Ok(output) => {
                let mut content = vec![text(&output.data)];
                content.extend(output.images.iter().map(|png| {
                    json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(png)})
                }));
                json!({"content": content, "isError": false})
            }
            Err(error) => {
                let mut report = json!({"error": error});
                tools::tidy(&mut report);
                json!({"content": [text(&report)], "isError": true})
            }
        }
    }

    fn resource(&self, uri: &str) -> Result<Value> {
        let schemas = vre::schemas();
        Ok(match uri {
            "vre://schema" => schemas,
            "vre://source" => json!(Project::load(self.project)?.document()),
            "vre://history" => query::history(&Project::load(self.project)?, &Default::default())?,
            _ => {
                if let Some(name) = uri.strip_prefix("vre://schema/") {
                    schemas
                        .get(name)
                        .cloned()
                        .ok_or_else(|| Error::not_found("schema", name))?
                } else if let Some(id) = uri.strip_prefix("vre://part/") {
                    let project = Project::load(self.project)?;
                    let node = project.document().parts.iter().find(|n| n.id == id);
                    json!(node.ok_or_else(|| Error::not_found("part", id))?)
                } else {
                    return Err(Error::not_found("resource", uri));
                }
            }
        })
    }

    fn request(&mut self, method: &str, mut params: Value) -> Result<Value, (i32, String)> {
        match method {
            "initialize" => {
                if let Some(client) = params["clientInfo"]["name"].as_str() {
                    self.actor = match params["clientInfo"]["version"].as_str() {
                        Some(version) if !version.is_empty() => format!("mcp:{client}/{version}"),
                        _ => format!("mcp:{client}"),
                    };
                }
                let version = params["protocolVersion"]
                    .as_str()
                    .filter(|v| PROTOCOLS.contains(v))
                    .unwrap_or(PROTOCOLS[0]);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}, "resources": {}},
                    "serverInfo": {"name": "vre", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.tools_list()),
            "tools/call" => {
                let args = params
                    .get_mut("arguments")
                    .map(Value::take)
                    .unwrap_or_else(|| json!({}));
                let name = params["name"]
                    .as_str()
                    .ok_or((-32602, "missing tool name".into()))?;
                Ok(self.call(name, args))
            }
            "resources/list" => Ok(json!({"resources":[
                {"uri":"vre://schema","name":"All VCL and operation schemas","mimeType":"application/json"},
                {"uri":"vre://source","name":"Active VCL document, complete and possibly large","mimeType":"application/json"},
                {"uri":"vre://history","name":"Undo states and recent journal entries","mimeType":"application/json"}
            ]})),
            "resources/templates/list" => Ok(json!({"resourceTemplates":[
                {"uriTemplate":"vre://schema/{name}","name":"One schema: vcl, shape, edit, camera, error, ...","mimeType":"application/json"},
                {"uriTemplate":"vre://part/{id}","name":"VCL declaration of one part","mimeType":"application/json"}
            ]})),
            "resources/read" => {
                let uri = params["uri"]
                    .as_str()
                    .ok_or((-32602, "expected uri".into()))?;
                let data = self.resource(uri).map_err(|e| (-32002, e.message))?;
                Ok(
                    json!({"contents":[{"uri":uri,"mimeType":"application/json","text":data.to_string()}]}),
                )
            }
            _ => Err((-32601, "method not found".into())),
        }
    }

    fn respond(&mut self, line: &[u8]) -> Option<Value> {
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
    let mut server = Server {
        project,
        export: export.map(Path::new),
        actor: "mcp".into(),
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
            .map_err(|e| Error::io(Path::new("<stdin>"), &e))?;
        if n == 0 {
            break;
        }
        if n as u64 > LIMIT {
            return Err(Error::limit("MCP request exceeds 8 MiB"));
        }
        if let Some(response) = server.respond(&line) {
            writeln!(output, "{response}")
                .and_then(|_| output.flush())
                .map_err(|e| Error::io(Path::new("<stdout>"), &e))?;
        }
    }
    Ok(())
}
