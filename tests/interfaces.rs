use serde_json::{Value, json};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn temp(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("vre-{}-{}", label, std::process::id()));
    std::fs::create_dir(&path).unwrap();
    path
}

fn cli(args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_vre"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{args:?} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(if success {
        &output.stdout
    } else {
        &output.stderr
    })
    .unwrap()
}

#[test]
fn cli_preserves_artifacts_on_error_and_undo() {
    let dir = temp("cli");
    let file = dir.join("project.vre");
    let path = file.to_str().unwrap();
    let png = dir.join("preview.png");
    assert_eq!(cli(&["demo", path], true)["revision"], 0);
    let initial = std::fs::read(path).unwrap();
    cli(&["demo", path], false);
    let range = cli(&["set", path, "jewel", "-9"], false);
    assert_eq!(range["error"]["code"], "out_of_range");
    assert_eq!(range["error"]["details"]["max"], 0.024);
    cli(
        &[
            "preview",
            path,
            "examples/refine.json",
            png.to_str().unwrap(),
        ],
        true,
    );
    assert!(std::fs::read(png).unwrap().starts_with(b"\x89PNG"));
    cli(&["export", path, path], false);
    assert_eq!(initial, std::fs::read(path).unwrap());
    assert_eq!(
        cli(&["apply", path, "examples/refine.json"], true)["revision"],
        1
    );
    let stale = cli(&["apply", path, "examples/refine.json"], false);
    assert!(
        stale["error"]["message"]
            .as_str()
            .unwrap()
            .contains("stale")
    );
    assert_eq!(stale["error"]["code"], "stale_revision");
    assert_eq!(stale["error"]["details"]["current"], 1);
    assert_eq!(
        cli(&["demo", path], false)["error"]["code"],
        "already_exists"
    );
    assert_eq!(cli(&["bogus"], false)["error"]["code"], "invalid_input");
    assert_eq!(cli(&["undo", path], true)["can_redo"], true);
    assert_eq!(cli(&["redo", path], true)["revision"], 3);
    let result = cli(&["pick", path, "384", "344"], true);
    assert_eq!(result["part_id"], "star");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn concurrent_cli_edits_queue_instead_of_overwriting_each_other() {
    let dir = temp("race");
    let file = dir.join("project.vre");
    let path = file.to_str().unwrap();
    cli(&["demo", path], true);
    let writers: Vec<_> = (0..6)
        .map(|i| {
            Command::new(env!("CARGO_BIN_EXE_vre"))
                .args(["set", path, "jewel", &format!("0.0{}", 15 + i)])
                .env("VRE_ACTOR", format!("writer-{i}"))
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for writer in writers {
        let output = writer.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    // Every reported success is in the history: nothing was overwritten.
    let history = cli(&["history", path], true);
    assert_eq!(history["revision"], 6);
    assert_eq!(history["states"].as_array().unwrap().len(), 7);
    let actors: std::collections::BTreeSet<_> = history["journal"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["actor"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(actors.len(), 6, "{actors:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

fn call(id: u32, name: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}})
}

#[test]
fn mcp_agent_creates_previews_edits_and_delivers() {
    let dir = temp("mcp");
    let project = dir.join("project.vre");
    let glb = dir.join("test.glb");
    let mut child = Command::new(env!("CARGO_BIN_EXE_vre"))
        .arg("mcp")
        .arg(&project)
        .arg(&glb)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let edit = json!({"revision":0,"label":"Add stone","changes":[
        {"op":"put","part":{"id":"moon","name":"Moon","shape":{"kind":"gem","radius":0.04,"depth":0.05}}}
    ]});
    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-agent","version":"0.1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","method":"tools/list","id":2}),
        call(
            3,
            "create",
            json!({"version":1,"id":"night","name":"Night","brief":"Lunar study","parts":[]}),
        ),
        call(4, "preview", edit.clone()),
        call(
            5,
            "render",
            json!({"camera":{"width":64,"height":64},"preview":edit}),
        ),
        call(6, "summary", json!({})),
        call(7, "apply", edit.clone()),
        call(8, "apply", edit),
        call(9, "undo", json!({"revision":1})),
        call(10, "redo", json!({"revision":2})),
        call(11, "export_glb", json!({"revision":3})),
        json!({"jsonrpc":"2.0","method":"resources/read","id":12,"params":{"uri":"vre://source"}}),
        json!({"jsonrpc":"2.0","method":"unknown","id":13}),
        call(14, "undo", json!({"revision":0})),
        json!({"jsonrpc":"2.0","method":"resources/templates/list","id":15}),
        json!({"jsonrpc":"2.0","method":"resources/read","id":16,"params":{"uri":"vre://part/moon"}}),
        call(17, "history", json!({"limit":3})),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for message in messages {
        writeln!(stdin, "{message}").unwrap()
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies: Vec<Value> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 17);
    for (i, reply) in replies.iter().enumerate() {
        assert_eq!(reply["id"], i + 1);
        if matches!(i + 1, 3..=11 | 14) {
            assert_eq!(
                reply["result"]["isError"],
                matches!(i + 1, 8 | 14),
                "{reply}"
            );
        }
    }
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(
        replies[0]["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("preview")
    );
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    let hints =
        |name: &str| tools.iter().find(|t| t["name"] == name).unwrap()["annotations"].clone();
    assert_eq!(hints("summary")["readOnlyHint"], true);
    assert_eq!(hints("apply")["readOnlyHint"], false);
    assert_eq!(hints("apply")["destructiveHint"], true);
    assert_eq!(hints("export_glb")["idempotentHint"], true);
    // A failed tool returns the structured error as its text.
    let stale: Value =
        serde_json::from_str(replies[7]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(stale["error"]["code"], "stale_revision");
    let templates = &replies[14]["result"]["resourceTemplates"];
    assert!(
        templates
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["uriTemplate"] == "vre://part/{id}")
    );
    let moon: Value = serde_json::from_str(
        replies[15]["result"]["contents"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(moon["id"], "moon");
    let history: Value = serde_json::from_str(
        replies[16]["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let journal = history["journal"].as_array().unwrap();
    assert_eq!(journal.len(), 3);
    assert!(journal.iter().all(|e| e["actor"] == "mcp:test-agent/0.1"));
    assert!(
        replies[1]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["inputSchema"]["type"] == "object")
    );
    // MCP clients including the TypeScript SDK require object schemas even
    // when an individual property accepts arbitrary JSON.
    for tool in replies[1]["result"]["tools"].as_array().unwrap() {
        if let Some(fields) = tool["inputSchema"]["properties"].as_object() {
            assert!(fields.values().all(Value::is_object), "{}", tool["name"]);
        }
    }
    assert_eq!(replies[4]["result"]["content"][1]["mimeType"], "image/png");
    let summary: Value =
        serde_json::from_str(replies[5]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(summary["parts"], 0);
    assert_eq!(replies[12]["error"]["code"], -32601);
    let doc = vre::delivery::import_glb(&std::fs::read(glb).unwrap()).unwrap();
    assert_eq!(doc.parts[0].id, "moon");
    assert_eq!(vre_core::Project::load(&project).unwrap().revision(), 3);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_call_and_mcp_tools_call_return_the_same_data() {
    let dir = temp("parity");
    let file = dir.join("relic.vre");
    let path = file.to_str().unwrap();
    cli(&["demo", path], true);
    let requests = [
        ("summary", json!({})),
        ("inspect", json!({})),
        (
            "inspect",
            json!({"detail":"parts","parts":["star"],"limit":5}),
        ),
        ("source", json!({"parts":["star"],"limit":3})),
        ("history", json!({"limit":2})),
    ];
    let messages: Vec<Value> = requests
        .iter()
        .enumerate()
        .map(|(i, (name, args))| call(i as u32 + 1, name, args.clone()))
        .collect();
    let mut child = Command::new(env!("CARGO_BIN_EXE_vre"))
        .args(["mcp", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for message in &messages {
        writeln!(stdin, "{message}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let replies: Vec<Value> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for ((name, args), reply) in requests.iter().zip(&replies) {
        let via_mcp: Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        let via_cli = cli(&["call", path, name, &args.to_string()], true);
        assert_eq!(via_cli["data"], via_mcp, "{name} {args}");
    }
    // The relic keeps explicit triangles only inside nested motifs, and all
    // four of its controls drive at least one part.
    let budget = cli(&["editability", path], true);
    assert_eq!(budget["controls"]["count"], 4);
    assert!(budget["controls"]["unused"].as_array().unwrap().is_empty());
    assert!(budget["budget"]["raw_share"]["value"].as_f64().unwrap() < 0.05);
    assert_eq!(budget, cli(&["call", path, "editability"], true)["data"]);
    // The dedicated commands answer with the same bounded summaries.
    assert_eq!(
        cli(&["inspect", path], true),
        cli(&["call", path, "inspect"], true)["data"]
    );
    let unknown = cli(&["call", path, "teleport"], false);
    assert_eq!(unknown["error"]["code"], "not_found");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_inlay_adds_only_a_border_to_the_visible_gate_banner() {
    let dir = temp("inlay");
    let file = dir.join("gate.vre");
    let path = file.to_str().unwrap();
    cli(&["open", "examples/gate.json", path], true);
    let initial = std::fs::read(path).unwrap();
    let edit = cli(&["inlay", path, "examples/inlay.json"], true);
    assert_eq!(initial, std::fs::read(path).unwrap());
    assert_eq!(edit["changes"][0]["part"]["parent"], "west_sash");
    let edit_file = dir.join("border.json");
    std::fs::write(&edit_file, edit.to_string()).unwrap();
    let diff = cli(&["preview", path, edit_file.to_str().unwrap()], true);
    assert_eq!(diff["changed"], json!(["west_sash_piping"]));
    assert_eq!(diff["removed"], json!([]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn review_tools_do_not_overwrite_project_or_reference() {
    let dir = temp("review");
    let project = dir.join("work.json");
    std::fs::copy("examples/plume.json", &project).unwrap();
    let src = project.to_str().unwrap();
    let card = cli(&["assess", src, "examples/plume.assess.json"], true);
    assert_eq!(card["status"], "needs_work");
    assert_eq!(card["features"][0]["criteria"].as_array().unwrap().len(), 5);
    let gap = cli(&["clearance", src, "examples/plume.contact.json"], true);
    assert_eq!(gap["relation"], "near");
    let settings = dir.join("view.json");
    let reference = dir.join("target.png");
    let sheet = dir.join("sheet.png");
    let cam = json!({"width":64,"height":80,"transparent":true,"target":[0,-0.025,0],"span":0.2});
    std::fs::write(&settings, cam.to_string()).unwrap();
    let (png, json) = (reference.to_str().unwrap(), settings.to_str().unwrap());
    cli(&["render", src, png, json], true);
    let bytes = std::fs::read(&reference).unwrap();
    let config =
        json!({"reference_id":"plume","camera":cam,"mask":{"kind":"alpha","threshold":128}});
    std::fs::write(&settings, config.to_string()).unwrap();
    let report = cli(&["compare", src, png, json, sheet.to_str().unwrap()], true);
    assert_eq!(report["baseline"]["loss"], 0.);
    assert!(report["proposed_edit"].is_null());
    for destination in [src, png, json] {
        assert!(
            cli(&["compare", src, png, json, destination], false)["error"]["message"]
                .as_str()
                .unwrap()
                .contains("overwrite")
        );
    }
    assert_eq!(std::fs::read(reference).unwrap(), bytes);
    assert_eq!(
        std::fs::read_to_string(settings).unwrap(),
        config.to_string()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cli_registration_and_restore_preserve_existing_inputs() {
    let dir = temp("register");
    let file = dir.join("work.vre");
    let src = file.to_str().unwrap();
    cli(&["demo", src], true);
    let png = dir.join("relic.png");
    let config = dir.join("settings.json");
    let camera = dir.join("camera.json");
    std::fs::write(&camera, r#"{"width":128,"height":128,"mode":"clay"}"#).unwrap();
    cli(
        &[
            "render",
            src,
            png.to_str().unwrap(),
            camera.to_str().unwrap(),
        ],
        true,
    );
    let bytes = std::fs::read(&png).unwrap();
    let mut spec: Value =
        serde_json::from_slice(&std::fs::read("references/relic.json").unwrap()).unwrap();
    let mut settings = spec["review"].take();
    settings["camera"] = json!({"width":128,"height":128,"mode":"clay"});
    settings["regions"] = json!([]);
    settings.as_object_mut().unwrap().remove("sha256");
    std::fs::write(&config, settings.to_string()).unwrap();
    let (image, path) = (png.to_str().unwrap(), config.to_str().unwrap());
    settings["sha256"] = cli(&["compare", src, image, path], true)["sha256"].clone();
    spec["review"] = settings;
    for pt in spec["landmarks"].as_array_mut().unwrap() {
        for coord in pt["pixel"].as_array_mut().unwrap() {
            *coord = json!(coord.as_f64().unwrap() * 128. / 1254.);
        }
    }
    std::fs::write(&config, spec.to_string()).unwrap();
    let result = cli(&["register", src, image, path], true);
    assert_eq!(result["revision"], 0);
    for dest in [src, image, path] {
        assert!(
            cli(&["register", src, image, path, dest], false)["error"]["message"]
                .as_str()
                .unwrap()
                .contains("overwrite")
        );
    }
    let folder = dir.join("saved");
    let dest = folder.to_str().unwrap();
    let decision = dir.join("decision.json");
    std::fs::write(&decision,json!({"revision":0,"status":"baseline","note":"Compare again","secondary":{"width":128,"height":128,"yaw":70}}).to_string()).unwrap();
    let args = [
        "checkpoint",
        src,
        image,
        path,
        decision.to_str().unwrap(),
        dest,
    ];
    cli(&args, true);
    cli(&args, false);
    let backup = dir.join("restored.vre");
    let restored = backup.to_str().unwrap();
    let result = cli(&["restore", dest, restored], true);
    assert_eq!(result["restored"]["id"], "relic");
    cli(&["restore", dest, src], false);
    assert_eq!(std::fs::read(src).unwrap(), std::fs::read(&backup).unwrap());
    assert_eq!(std::fs::read(image).unwrap(), bytes);
    std::fs::remove_file(&backup).unwrap();
    std::fs::write(folder.join("reference.png"), b"corrupt").unwrap();
    assert!(
        cli(&["restore", dest, restored], false)["error"]["message"]
            .as_str()
            .unwrap()
            .contains("SHA-256")
    );
    assert!(!backup.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Send requests in order to one MCP session and return each tool result:
/// the parsed text content and whether it was an error.
fn mcp_session(path: &str, requests: &[(&str, Value)]) -> Vec<(Value, bool)> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vre"))
        .args(["mcp", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for (i, (name, args)) in requests.iter().enumerate() {
        writeln!(stdin, "{}", call(i as u32 + 1, name, args.clone())).unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let reply: Value = serde_json::from_str(line).unwrap();
            let result = &reply["result"];
            let text = result["content"][0]["text"].as_str().unwrap();
            (
                serde_json::from_str(text).unwrap(),
                result["isError"] == true,
            )
        })
        .collect()
}

/// Remove who and when, which differ between interfaces.
fn anonymous(mut value: Value) -> Value {
    match &mut value {
        Value::Object(map) => {
            map.remove("actor");
            map.remove("time");
            for v in map.values_mut() {
                *v = anonymous(v.take());
            }
        }
        Value::Array(items) => {
            for v in items.iter_mut() {
                *v = anonymous(v.take());
            }
        }
        _ => {}
    }
    value
}

#[test]
fn the_review_loop_behaves_the_same_through_cli_and_mcp() {
    let dir = temp("loop");
    let (a, b) = (dir.join("cli.vre"), dir.join("mcp.vre"));
    let (by_cli, by_mcp) = (a.to_str().unwrap(), b.to_str().unwrap());
    cli(&["open", "examples/portal.json", by_cli], true);
    cli(&["open", "examples/portal.json", by_mcp], true);
    let read = |name: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(name).unwrap()).unwrap()
    };
    let first = read("examples/portal.review.json");
    let repair = read("examples/portal.repair.json");
    let mut narrow = repair.clone();
    narrow["edit"]["label"] = json!("Narrow the opening");
    narrow["edit"]["changes"] = json!([{"op":"set","key":"opening","value":1.0}]);
    narrow["hypothesis"] = json!("A narrower passage gives the keystone more weight.");

    // Store the first review, then try two passes on its located critique.
    let call = |name: &str, args: &Value, success: bool| -> Value {
        let out = cli(&["call", by_cli, name, &args.to_string()], success);
        if success { out["data"].clone() } else { out }
    };
    let stored = call("review", &first, true);
    assert_eq!(stored["review"], 1);
    assert_eq!(stored["status"], "needs_work");
    assert_eq!(stored["accepted"], true);
    assert_eq!(stored["first_repair"]["feature"], "Keystone");
    assert_eq!(stored["first_repair"]["located"], true);
    assert_eq!(stored["first_repair"]["parts_in_region"][1][0], "keystone");
    let rejected = call("repair", &narrow, true);
    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["revision"], 0);
    assert_eq!(
        rejected["checks"][0]["changed_protected_parts"],
        json!(["east_pier", "west_pier"])
    );
    let applied = call("repair", &repair, true);
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["changed"], json!(["keystone", "lintel"]));
    assert_eq!(applied["revision"], 1);
    let targets = &applied["views"][0]["target_pixels"];
    assert!(targets[1].as_u64() > targets[0].as_u64(), "{targets}");

    // Later reviews reuse the fixed cameras of the first one.
    let cameras = call("reviews", &json!({"number":1}), true)["review"]["cameras"].clone();
    assert!(cameras[0]["span"].is_number() && cameras[1]["target"].is_array());
    let mut second = first.clone();
    second["assessment"]["revision"] = json!(1);
    second["assessment"]["cameras"] = cameras;
    second["assessment"]["features"][1]["ratings"]["identity"] =
        json!({"grade":2,"observation":"The keystone now reads as the lintel's central stone."});
    let improved = call("review", &second, true);
    assert_eq!(improved["comparison"]["verdict"], "improved");
    assert_eq!(improved["status"], "meets_rubric");
    let thin = json!({"revision":1,"label":"Thin the wall",
        "changes":[{"op":"set","key":"depth","value":0.3}]});
    call("apply", &thin, true);
    let mut third = second.clone();
    third["assessment"]["revision"] = json!(2);
    third["assessment"]["features"][0]["ratings"]["volume"] = json!({"grade":1,
        "observation":"The thinner wall reads as a screen in the three-quarter view.",
        "region":{"view":1,"bounds_px":[250,100,300,360]},
        "reference":"The brief describes a doorway through a stone wall.",
        "edit":"Restore the wall depth to 0.4 m."});
    let refused = call("review", &third, false);
    assert_eq!(refused["error"]["code"], "precondition");
    assert_eq!(
        refused["error"]["details"]["regressions"][0]["feature"],
        "Portal"
    );
    let mut noted = third.clone();
    noted["accept"] = json!(false);
    let regressed = call("review", &noted, true);
    assert_eq!(regressed["comparison"]["verdict"], "regressed");
    let reverted = call("revert", &json!({"revision":2}), true);
    assert_eq!(reverted["revision"], 3);
    assert_eq!(reverted["parameters"]["depth"]["value"], 0.4);
    assert_eq!(reverted["parameters"]["lintel"]["value"], 0.44);
    let listing = call("reviews", &json!({}), true);
    assert_eq!(
        listing["baseline"],
        json!({"review":2,"revision":1,"current":true})
    );
    assert_eq!(listing["passes"][0]["failed"], json!(["protected"]));
    for response in [&stored, &applied, &listing] {
        assert!(response.to_string().len() < 16 * 1024);
    }

    // The same requests through one MCP session give the same answers.
    let requests = [
        ("review", first),
        ("repair", narrow),
        ("repair", repair),
        ("review", second),
        ("apply", thin),
        ("review", third),
        ("review", noted),
        ("revert", json!({"revision":2})),
        ("reviews", json!({})),
    ];
    let replies = mcp_session(by_mcp, &requests);
    assert_eq!(replies.len(), requests.len());
    let expected = [
        (stored, false),
        (rejected, false),
        (applied, false),
        (improved, false),
        (json!(null), false),
        (refused, true),
        (regressed, false),
        (reverted, false),
        (listing, false),
    ];
    for ((name, _), ((reply, error), (want, failed))) in
        requests.iter().zip(replies.into_iter().zip(expected))
    {
        assert_eq!(error, failed, "{name}: {reply}");
        if !want.is_null() {
            assert_eq!(anonymous(reply), anonymous(want), "{name}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn delivery_previews_checks_and_guards_the_previous_export() {
    let dir = temp("delivery");
    let file = dir.join("garden.vre");
    let path = file.to_str().unwrap();
    let png = dir.join("proof.png");
    let glb = dir.join("garden.glb");
    let out = glb.to_str().unwrap();
    cli(&["open", "tests/fixtures/delivery-vcl4.json", path], true);
    let initial = std::fs::read(path).unwrap();
    let query = json!({"profile":"indexed","proof_camera":{"width":64,"height":64},
    "preview":{"revision":0,"label":"Require an atlas","changes":[{"op":"upgrade","version":5},
    {"op":"requirements","requirements":{"intent":"redesign","checks":{
        "uv":{"kind":"uv_atlas"},"joints":{"kind":"joints"},"budget":{"kind":"triangles","max":1},
        "height":{"kind":"extent","axis":"y","min_m":2.9,"max_m":3.1},
        "gap":{"kind":"gap","a":"west_base_0","b":"east_base_0","min_m":2.9},
        "floating":{"kind":"floating","max":0}
    }}}]}});
    let edit = dir.join("edit.json");
    std::fs::write(&edit, query["preview"].to_string()).unwrap();
    let edit = edit.to_str().unwrap();
    let diff = cli(&["preview", path, edit], true);
    assert_eq!(diff["requirements_changed"], true);
    assert_eq!(diff["version_changed"], true);
    assert_eq!(diff["changed"], json!([]));
    let args = ["delivery", path, &query.to_string(), png.to_str().unwrap()];
    let report = cli(&args, true);
    assert_eq!(report["preview"], true);
    assert_eq!(report["blocked"], json!(["budget", "uv"]), "{report}");
    assert_eq!(report["proof"]["changed_pixels"], 0);
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
    assert_eq!(std::fs::read(path).unwrap(), initial);
    cli(&["apply", path, edit], true);
    assert_eq!(cli(&args, false)["error"]["code"], "stale_revision");
    std::fs::write(out, b"last good export").unwrap();
    let err = cli(&["export", path, out, "indexed"], false);
    assert_eq!(err["error"]["code"], "precondition");
    assert_eq!(err["error"]["target"], "budget");
    assert_eq!(err["error"]["details"]["blocked"], report["blocked"]);
    assert_eq!(std::fs::read(out).unwrap(), b"last good export");
    cli(&["undo", path], true);
    let approved = cli(&["export", path, out, "indexed"], true);
    assert_eq!(approved["status"], "ready");
    assert_eq!(approved["sha256"], report["sha256"]);
    assert_eq!(approved["bytes"], std::fs::metadata(out).unwrap().len());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A long call reports progress and stops when the client cancels it. The
/// cancelled call gets no answer, the server stays responsive, the same call
/// then runs to completion, and the project is never written.
#[test]
fn mcp_progress_and_cancellation_leave_the_project_unchanged() {
    use std::io::{BufRead, BufReader};
    let dir = temp("mcp-cancel");
    let path = dir.join("gate.vre");
    let path = path.to_str().unwrap();
    cli(&["open", "examples/gate-v2.json", path], true);
    let before = std::fs::read(path).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_vre"))
        .args(["mcp", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let probe = json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{
        "name":"editability","arguments":{"probe":true},"_meta":{"progressToken":"probe"}}});
    writeln!(stdin, "{probe}").unwrap();
    let progress = loop {
        let message: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_ne!(
            message["id"], 7,
            "the call finished before it could be cancelled"
        );
        if message["method"] == "notifications/progress" {
            break message["params"].clone();
        }
    };
    assert_eq!(progress["progressToken"], "probe");
    let done = progress["progress"].as_u64().unwrap();
    assert!(done >= 1 && done < progress["total"].as_u64().unwrap());
    assert!(progress["message"].as_str().unwrap().starts_with("probe "));
    let cancel = json!({"jsonrpc":"2.0","method":"notifications/cancelled",
        "params":{"requestId":7,"reason":"test"}});
    writeln!(stdin, "{cancel}").unwrap();
    writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":8,"method":"ping"})).unwrap();
    writeln!(stdin, "{}", call(9, "editability", json!({"probe": true}))).unwrap();
    drop(stdin);
    let mut answered = Vec::new();
    let mut retry = Value::Null;
    for line in lines {
        let message: Value = serde_json::from_str(&line.unwrap()).unwrap();
        if let Some(id) = message["id"].as_u64() {
            answered.push(id);
            if id == 9 {
                retry = message;
            }
        }
    }
    assert!(child.wait().unwrap().success());
    assert_eq!(answered, [8, 9], "the cancelled call must not be answered");
    assert_eq!(retry["result"]["isError"], false);
    let text = retry["result"]["content"][0]["text"].as_str().unwrap();
    let report: Value = serde_json::from_str(text).unwrap();
    assert!(report["controls"]["count"].as_u64().unwrap() > 0);
    assert_eq!(std::fs::read(path).unwrap(), before);
}

/// Background tasks need a long-lived host: the one-shot CLI says so.
#[test]
fn cli_refuses_background_tasks() {
    let error = cli(
        &[
            "call",
            "examples/portal.json",
            "start",
            r#"{"tool":"summary"}"#,
        ],
        false,
    );
    assert_eq!(error["error"]["code"], "precondition");
    assert_eq!(error["error"]["target"], "start");
}

/// An export stopped by the operating system leaves no file behind, and
/// running it again delivers the GLB.
#[test]
fn an_interrupted_export_leaves_nothing_and_runs_again() {
    let dir = temp("interrupted");
    let out = dir.join("gate.glb");
    let out_str = out.to_str().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_vre"))
        .args(["export", "examples/gate-v2.json", out_str])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(150));
    if child.try_wait().unwrap().is_none() {
        child.kill().unwrap();
        child.wait().unwrap();
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
    } else {
        child.wait().unwrap();
    }
    cli(&["export", "examples/gate-v2.json", out_str], true);
    let glb = std::fs::read(&out).unwrap();
    assert_eq!(&glb[..4], b"glTF");
}

/// The CLI and an MCP host with `--views` share the workspace tools, and
/// hosts without a workspace say how to add one.
#[test]
fn views_tools_reach_the_cube_workspace_from_cli_and_mcp() {
    let listed = cli(&["views", "references/cube/views.json", "views"], true);
    assert_eq!(listed["views_total"], 9);
    assert_eq!(
        listed["roles"],
        json!({"fit": 6, "holdout": 2, "unused": 1})
    );
    assert!(
        listed["sources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["bytes"] == "verified")
    );
    let dir = temp("views-mcp");
    let path = dir.join("p.vre");
    let path = path.to_str().unwrap();
    cli(&["open", "examples/portal.json", path], true);
    let mut child = Command::new(env!("CARGO_BIN_EXE_vre"))
        .args(["mcp", path, "--views", "references/cube/views.json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})
    )
    .unwrap();
    writeln!(
        stdin,
        "{}",
        call(2, "view_image", json!({"view": "top", "max_px": 128}))
    )
    .unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let replies: Vec<Value> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let names: Vec<&str> = replies[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for tool in [
        "views",
        "detect_views",
        "view_image",
        "view_mask",
        "register_views",
        "blueprint",
        "fit_cameras",
        "views_edit",
    ] {
        assert!(names.contains(&tool), "{tool}");
    }
    let content = &replies[1]["result"]["content"];
    assert_eq!(content[1]["mimeType"], "image/png");
    let data: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        data["image_px"][0]
            .as_u64()
            .unwrap()
            .max(data["image_px"][1].as_u64().unwrap()),
        128
    );
    let refused = cli(&["call", path, "views"], false);
    assert_eq!(refused["error"]["code"], "precondition");
}
