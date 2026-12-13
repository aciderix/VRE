//! MCP over stdio: newline-delimited JSON-RPC 2.0. A thin transport over
//! `vre::tools`. The host chooses the project and the optional GLB
//! destination; callers never pass filesystem paths. Each request reads a
//! fresh snapshot of the project, and edits run under the project lock.
//!
//! One worker answers requests in the order they arrive, so an edit is
//! committed before a later call reads the project. The reader thread keeps
//! going meanwhile: `ping` is answered at once, a `notifications/cancelled`
//! stops a long tool call at its next step (or before it starts), and a
//! call that carries a progress token receives `notifications/progress`. A
//! cancelled call gets no response. At the end of input the worker drains
//! the queue. The `start`, `task` and `cancel` tools run read-only tools in
//! the background, side by side, for clients that need them.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use vre::tasks::Tasks;
use vre::tools::{self, Host, query};
use vre_core::{Control, Error, ErrorCode, Project, Result};

/// Requests waiting for the worker. Beyond it a tool call is refused as busy.
const QUEUE: usize = 64;

const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Guidance returned at initialization, so a client knows the intended loop.
const INSTRUCTIONS: &str = "VRE edits one 3D project chosen by the host. \
Start with summary, then read only what you need: inspect and critique return bounded summaries \
(ask detail \"parts\" with offset and limit for pages, \"full\" only when necessary); source returns \
selected VCL nodes. Plan an edit at the current revision, preview it, render it with the edit as \
preview, then apply. Parameters declare unit and range; out-of-range values fail. Every error has a \
code: re-read the summary after stale_revision, retry after busy or conflict. Undo reverses a commit; \
history shows who changed what. Long tools (compare with trials, explore, assembly, probed \
editability) report progress when the call carries a progress token and stop when the call is \
cancelled; start runs one in the background and task reads it. Grades in assess come from you; \
VRE measures but never judges art. \
To close the review loop: review stores your located critique (accept sets the baseline), repair \
runs one hypothesis with at most two changes and commits only if its checks pass, and revert \
restores the accepted state after a regression.";

fn text(value: &Value) -> Value {
    json!({"type":"text","text":value.to_string()})
}

fn failure(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One message per line. A closed stdout ends the session at the next
/// read, so a failed write has no one to report to.
fn send(output: &Mutex<std::io::Stdout>, message: &Value) {
    let mut output = lock(output);
    let _ = writeln!(output, "{message}").and_then(|_| output.flush());
}

struct Server<'a> {
    project: &'a Path,
    export: Option<&'a Path>,
    /// The reference workspace the host chose, if any.
    views: Option<&'a Path>,
    /// Journal attribution, `mcp:CLIENT` once the client has introduced itself.
    actor: Mutex<String>,
    output: Arc<Mutex<std::io::Stdout>>,
    /// Controls of the tool calls in flight, by JSON request ID.
    calls: Mutex<HashMap<String, Control>>,
    tasks: Tasks,
}

impl Server<'_> {
    fn send(&self, message: &Value) {
        send(&self.output, message);
    }

    fn tools_list(&self) -> Value {
        let features = tools::Features {
            export: self.export.is_some(),
            tasks: true,
            views: self.views.is_some(),
        };
        let tools: Vec<_> = tools::catalog_for(features)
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

    fn call(&self, name: &str, args: Value, control: Control) -> Result<Value> {
        let actor = lock(&self.actor).clone();
        let host = Host {
            project: self.project,
            export: self.export,
            actor: &actor,
            control,
            tasks: Some(&self.tasks),
            views: self.views,
        };
        let output = tools::call(&host, name, args)?;
        let mut content = vec![text(&output.data)];
        content.extend(
            output.images.iter().map(
                |png| json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(png)}),
            ),
        );
        Ok(json!({"content": content, "isError": false}))
    }

    fn tool_error(error: Error) -> Value {
        let mut report = json!({"error": error});
        tools::tidy(&mut report);
        json!({"content": [text(&report)], "isError": true})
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

    /// Every method but `tools/call`, answered at once.
    fn request(&self, method: &str, params: &Value) -> Result<Value, (i32, String)> {
        match method {
            "initialize" => {
                if let Some(client) = params["clientInfo"]["name"].as_str() {
                    *lock(&self.actor) = match params["clientInfo"]["version"].as_str() {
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

    /// A control for one call. With a progress token, each step that moves
    /// forward becomes a `notifications/progress`.
    fn control(&self, token: Option<Value>) -> Control {
        let Some(token) = token else {
            return Control::new();
        };
        let last = AtomicU64::new(0);
        let output = Arc::clone(&self.output);
        Control::with_progress(move |progress| {
            // Progress must increase with each notification.
            if progress.done == 0
                || last.fetch_max(progress.done, Ordering::SeqCst) >= progress.done
            {
                return;
            }
            let mut params = json!({"progressToken": token, "progress": progress.done, "message": progress.stage});
            if let Some(total) = progress.total {
                params["total"] = json!(total);
            }
            send(
                &output,
                &json!({"jsonrpc":"2.0","method":"notifications/progress","params":params}),
            );
        })
    }
}

/// One request for the worker.
struct Job {
    id: Value,
    method: String,
    params: Value,
    /// Set for `tools/call`, and registered under the request ID.
    control: Option<Control>,
}

/// What the reader does with one line.
enum Action {
    Reply(Value),
    Queue(Job),
    Nothing,
}

fn classify(server: &Server, line: &[u8]) -> Action {
    let request: Value = match serde_json::from_slice(line) {
        Ok(v) => v,
        Err(_) => return Action::Reply(failure(Value::Null, -32700, "parse error")),
    };
    let id = request["id"].clone();
    if request["jsonrpc"] != "2.0"
        || !request["method"].is_string()
        || !(id.is_null() || id.is_string() || id.is_number())
    {
        return Action::Reply(failure(id, -32600, "invalid request"));
    }
    let method = request["method"].as_str().unwrap_or_default().to_owned();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    if request.get("id").is_none() {
        // Never run an edit in response to a notification. A cancellation
        // stops the named call at its next step, or before it starts.
        if method == "notifications/cancelled"
            && let Some(control) = lock(&server.calls).get(&params["requestId"].to_string())
        {
            control.cancel();
        }
        return Action::Nothing;
    }
    if !params.is_object() {
        return Action::Reply(failure(id, -32602, "expected object parameters"));
    }
    if method == "ping" {
        return Action::Reply(json!({"jsonrpc":"2.0","id":id,"result":{}}));
    }
    let control = (method == "tools/call").then(|| {
        let token = params["_meta"]
            .get("progressToken")
            .filter(|t| t.is_string() || t.is_number())
            .cloned();
        server.control(token)
    });
    Action::Queue(Job {
        id,
        method,
        params,
        control,
    })
}

impl Server<'_> {
    /// Answer one queued request, unless it was a cancelled tool call.
    fn run(&self, job: Job) {
        let Job {
            id,
            method,
            mut params,
            control,
        } = job;
        let reply = match control {
            None => match self.request(&method, &params) {
                Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
                Err((code, message)) => failure(id, code, &message),
            },
            Some(control) => {
                let key = id.to_string();
                let result = if control.is_cancelled() {
                    Err(Error::cancelled())
                } else {
                    match params["name"].as_str().map(str::to_owned) {
                        None => {
                            lock(&self.calls).remove(&key);
                            self.send(&failure(id, -32602, "missing tool name"));
                            return;
                        }
                        Some(name) => {
                            let args = params
                                .get_mut("arguments")
                                .map(Value::take)
                                .unwrap_or_else(|| json!({}));
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                self.call(&name, args, control.clone())
                            }))
                            .unwrap_or_else(|_| Err(Error::internal("the tool panicked")))
                        }
                    }
                };
                lock(&self.calls).remove(&key);
                match result {
                    // The client cancelled this call: it expects no answer.
                    Err(error) if error.code == ErrorCode::Cancelled && control.is_cancelled() => {
                        return;
                    }
                    Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
                    Err(error) => {
                        json!({"jsonrpc":"2.0","id":id,"result":Server::tool_error(error)})
                    }
                }
            }
        };
        self.send(&reply);
    }
}

pub fn serve(project: &Path, export: Option<&str>, views: Option<&str>) -> Result<()> {
    let server = Server {
        project,
        export: export.map(Path::new),
        views: views.map(Path::new),
        actor: Mutex::new("mcp".into()),
        output: Arc::new(Mutex::new(std::io::stdout())),
        calls: Mutex::new(HashMap::new()),
        tasks: Tasks::new(),
    };
    let server = &server;
    let mut input = std::io::stdin().lock();
    let mut line = Vec::new();
    const LIMIT: u64 = 8 * 1024 * 1024;
    let (jobs, queue) = std::sync::mpsc::sync_channel::<Job>(QUEUE);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            for job in queue {
                server.run(job);
            }
        });
        let result = loop {
            line.clear();
            let n = match input.by_ref().take(LIMIT + 1).read_until(b'\n', &mut line) {
                Ok(n) => n,
                Err(e) => break Err(Error::io(Path::new("<stdin>"), &e)),
            };
            if n == 0 {
                break Ok(());
            }
            if n as u64 > LIMIT {
                break Err(Error::limit("MCP request exceeds 8 MiB"));
            }
            match classify(server, &line) {
                Action::Nothing => {}
                Action::Reply(message) => server.send(&message),
                Action::Queue(job) => {
                    let key = job.id.to_string();
                    if let Some(control) = &job.control {
                        lock(&server.calls).insert(key.clone(), control.clone());
                    }
                    if let Err(refused) = jobs.try_send(job) {
                        let job = match refused {
                            std::sync::mpsc::TrySendError::Full(job)
                            | std::sync::mpsc::TrySendError::Disconnected(job) => job,
                        };
                        lock(&server.calls).remove(&key);
                        let busy = Error::new(
                            ErrorCode::Busy,
                            format!("{QUEUE} requests are already waiting"),
                        )
                        .with_hint("wait for answers before sending more");
                        server.send(&if job.control.is_some() {
                            json!({"jsonrpc":"2.0","id":job.id,"result":Server::tool_error(busy)})
                        } else {
                            failure(job.id, -32000, &busy.message)
                        });
                    }
                }
            }
        };
        // End of input: the worker answers what is queued, then stops.
        drop(jobs);
        result
    })
}
