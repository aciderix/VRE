"""Exercise VRE through the optional Python MCP client on disposable paths."""

import asyncio
import base64
import hashlib
import json
from pathlib import Path
import struct
import tempfile

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
from mcp.types import ImageContent, TextContent
from pydantic import AnyUrl

ROOT = Path(__file__).resolve().parents[1]


def check(condition, message):
    if not condition:
        raise AssertionError(message)


async def exercise(session, export):
    handshake = await session.initialize()
    check(handshake.serverInfo.name == "vre", "unexpected server")
    check("preview" in (handshake.instructions or ""), "missing workflow instructions")
    listed = (await session.list_tools()).tools
    tools = {t.name for t in listed}
    hints = {t.name: t.annotations for t in listed}
    check(hints["summary"].readOnlyHint and not hints["apply"].readOnlyHint, "wrong tool hints")
    check(hints["apply"].destructiveHint, "apply must be marked destructive")
    required = {"assembly", "settle", "create", "inspect", "summary", "preview", "render", "pick",
                "apply", "undo", "redo", "delivery", "export_glb", "inlay", "register", "compare", "clearance", "assess",
                "review", "reviews", "repair", "revert"}
    check(required <= tools, f"missing tools: {required - tools}")
    check(hints["reviews"].readOnlyHint and not hints["review"].readOnlyHint, "wrong review hints")
    check(not hints["review"].destructiveHint, "recording a review destroys nothing")
    check(hints["repair"].destructiveHint and hints["revert"].destructiveHint,
          "repair and revert replace the document")
    resources = {str(r.uri) for r in (await session.list_resources()).resources}
    check({"vre://schema", "vre://source", "vre://history"} <= resources, "missing resources")
    templates = {t.uriTemplate for t in (await session.list_resource_templates()).resourceTemplates}
    check({"vre://part/{id}", "vre://schema/{name}"} <= templates, "missing resource templates")

    async def read(uri):
        result = await session.read_resource(AnyUrl(uri))
        return json.loads(result.contents[0].text)

    async def call(name, args=None, *, expect_error=None):
        result = await session.call_tool(name, args or {})
        block = result.content[0]
        check(isinstance(block, TextContent), f"{name}: expected text")
        if expect_error:
            check(result.isError and expect_error in block.text, f"{name}: {block.text}")
            return
        check(not result.isError, f"{name}: {block.text}")
        if name in {"render", "view_features", "compare_views", "evaluate_views", "compare_depth", "compare_face", "inspect_details", "measure_face", "check_face"} or (name == "delivery" and "proof_camera" in args):
            image = result.content[1]
            check(isinstance(image, ImageContent) and image.mimeType == "image/png", "missing PNG")
            data = base64.b64decode(image.data, validate=True)
            check(data.startswith(b"\x89PNG\r\n\x1a\n"), "invalid PNG signature")
        return json.loads(block.text)

    schemas = await read("vre://schema")
    check({"requirements", "delivery", "relation", "assembly", "vcl", "shape", "edit", "inlay", "comparison", "clearance", "assessment"} <= schemas.keys(), "missing VCL schemas")
    check("visual_hull" in schemas and hints["visual_hull"].readOnlyHint, "missing hull contract")
    check("view_features" in schemas and hints["view_features"].readOnlyHint, "missing feature contract")
    front = await call("view_features", {"view": "front"})
    check(front["role"] == "fit" and front["source"] == "sheet", "missing feature source")
    check(any(abs(f["center_px"][0] - 192.313) < 2 and abs(f["center_px"][1] - 311.094) < 2
              for f in front["features"] if "center_px" in f), "missing front hub")
    for view in ("rear", "side_a", "side_b"):
        face = await call("view_features", {"view": view})
        check(any(19 < f["pitch_px"] < 23 and len(f["members"]) >= 5
                  for f in face["features"] if f["kind"] == "parallel_run"), f"missing grille in {view}")
    check("refine_camera" in schemas and hints["refine_camera"].readOnlyHint, "missing refinement contract")
    pose = json.loads((ROOT / "examples/cube/rear.pose.json").read_text(encoding="utf-8"))
    fit = await call("refine_camera", pose)
    best = fit["trials"][fit["selected"]]
    check(best["fit_rms_px"] < fit["seed"]["fit_rms_px"], "rear panel pose did not improve")
    check(best["check_rms_px"] > fit["seed"]["check_rms_px"] and
          any("check error" in w for w in fit["warnings"]), "check regression must be visible")
    check(fit["seed_camera"]["yaw"] == 180 and fit["frame"] == "model_m", "missing fallback framing")
    await call("refine_camera", {**pose, "view": "front_oblique"}, expect_error="precondition")
    hull = await call("visual_hull", {"resolution": 48})
    check(hull["view_count"] == 6 and hull["occupied"] == 84299, "unexpected cube envelope")
    check("changes" not in hull and hull["spanning"], "unexpected hull summary")
    await call("visual_hull", {"views": ["front", "front_oblique"]}, expect_error="precondition")
    source = json.loads((ROOT / "examples/relic.json").read_text(encoding="utf-8"))
    created = await call("create", source)
    await call("create", source, expect_error="already exists")
    baseline = await read("vre://source")
    stats = await call("inspect")
    check(stats["valid"] and stats["triangles"] > 0, "missing geometry")
    check(baseline["id"] == stats["id"] == source["id"], "asset identity changed")
    page = await call("inspect", {"detail": "parts", "parts": ["star"], "limit": 2})
    check(page["parts"]["items"][0]["id"] == "star", "part page missed the selection")
    star = await read("vre://part/star")
    check(star["id"] == "star", "part resource missed")

    check("fit_views" in schemas and hints["fit_views"].readOnlyHint, "missing fit_views contract")
    spans = [{"id": name, "part": "star", "span_px": [18, None],
              "camera": {"width": 200, "height": 200, "span": 0.4,
                         "target": [0, 0, 0], "pitch": pitch}}
             for name, pitch in [("front", 0), ("tilted", 18)]]
    proposal = await call("fit_views", {"key": "jewel", "bounds": [0.01, 0.024],
                                        "observations": spans})
    check(proposal["rms_after_px"] < proposal["rms_before_px"], "expected a closer fit")
    check((await call("preview", proposal["edit"]))["changed"] == ["star"], "unexpected fit targets")
    check(await call("summary") == created, "fit_views changed the project")

    check("compare_views" in schemas and hints["compare_views"].readOnlyHint, "missing likeness contract")
    likeness = await call("compare_views", {"detail": "parts", "views": ["front", "rear", "top"]})
    check(not likeness["preview"] and len(likeness["views"]) == 3 and
          0 <= likeness["score"]["iou"] <= 1, "unexpected likeness summary")
    check(await call("summary") == created, "compare_views changed the project")
    await call("compare_views", {"views": ["front", "front_oblique"]}, expect_error="precondition")

    check("fit_ovals" in schemas and hints["fit_ovals"].readOnlyHint, "missing measured fit contract")
    measured = json.loads((ROOT / "examples/cube/ovals.json").read_text(encoding="utf-8"))
    await call("fit_ovals", {**measured, "workspace_sha256": "0"*64}, expect_error="integrity")
    check("compare_depth" in schemas and hints["compare_depth"].readOnlyHint, "missing depth contract")
    sheet = json.loads((ROOT / "references/cube/views.json").read_text(encoding="utf-8"))
    camera = next(row["render_camera"] for row in likeness["views"] if row["id"] == "front")
    for name in ("measure_face", "compare_face", "inspect_details", "check_face"):
        check(name in schemas and hints[name].readOnlyHint, f"missing {name} contract")
    check_args = {"measurement": {"view":"front_oblique","seed_px":[192,311]},
                  "tolerances":[14,16,18],
                  "features":[{"id":"hub","kind":"ring","centre":0,"band_r0":[0.2,0.3]}]}
    await call("check_face", check_args, expect_error="precondition")
    scan = await call("inspect_details", {"view": "front", "camera": camera, "limit": 1})
    check(scan["summary"]["shared_px"] and len(scan["rows"]) == 1, "missing detail measurements")
    ramp = bytes(y * 255 // camera["height"] for y in range(camera["height"]) for _ in range(camera["width"]))
    result = await call("compare_depth", {
        "view": "front", "window_px": next(v["window_px"] for v in sheet["views"] if v["id"] == "front"),
        "source_sha256": sheet["sources"][0]["sha256"], "workspace_sha256": likeness["workspace_sha256"],
        "estimator": "synthetic ramp", "weights_sha256": "0"*64, "camera": camera,
        "near_white_u8": base64.b64encode(ramp).decode(),
    })
    check(result["map_sha256"] == hashlib.sha256(ramp).hexdigest(), "wrong depth payload")
    check(await call("summary") == created, "compare_depth changed the project")
    measured["workspace_sha256"] = likeness["workspace_sha256"]
    measured["targets"][1]["view"] = "rear_oblique"
    await call("fit_ovals", measured, expect_error="precondition")

    check("evaluate_views" in schemas and hints["evaluate_views"].readOnlyHint, "missing evaluation contract")
    evaluation = {k: likeness[k] for k in ("document_sha256", "workspace_sha256")}
    evaluation["views"] = {"front": {"yaw_deg": 0, "pitch_deg": 0, "origin_px": [189, 314], "px_per_m": 200}}
    await call("evaluate_views", evaluation, expect_error="precondition")

    floating_star = {**star, "relations": [{"kind": "free"}]}
    probe = {"revision": created["revision"], "label": "Check a hypothetical free star",
             "changes": [{"op": "upgrade", "version": 4}, {"op": "put", "part": floating_star}]}
    joints = await call("assembly", {"preview": probe})
    check(joints["preview"] and joints["relations"]["failed"] == 1, "missing joint diagnostic")
    check(await call("summary") == created, "assembly preview changed the project")

    record = json.loads((ROOT / "references/relic.json").read_text(encoding="utf-8"))
    data = (ROOT / "references/relic.png").read_bytes()
    registration = {"settings": record, "png_base64": base64.b64encode(data).decode()}
    aligned = await call("register", registration)
    check(aligned["comparison"]["sha256"] == hashlib.sha256(data).hexdigest(),
          "registered a different source")
    check(aligned["fit_rms_px"] < aligned["seed_rms_px"], "camera fit failed")
    record["lens_trials_deg"] = [20, 36]
    record["spans"] = [["star", "cap_gem"]]
    lenses = await call("register", registration)
    check(len(lenses["lens_trials"]) == 3 and lenses["spans"][0]["check_only"],
          "missing lens or held-out proportion measurements")
    check(lenses["check_delta_vs_orthographic_px"] > 0, "missing lens regression")
    record["review"]["sha256"] = "0" * 64
    await call("register", registration, expect_error="SHA-256")
    check(await call("summary") == created, "registration changed the project")

    edit = {
        "revision": created["revision"],
        "label": "Expose the bezel",
        "changes": [{"op": "set", "key": "jewel", "value": 0.0195}],
    }
    preview = await call("preview", edit)
    check(preview["changed"] == ["star"], "unexpected preview targets")
    camera = {"width": 128, "height": 128, "fov_y_deg": 35}
    frame = await call("render", {"camera": camera, "preview": edit})
    check(frame["covered_pixels"] > 0 and frame["projection"] == "perspective", "empty or misprojected preview")
    check((await call("pick", {"camera": camera, "pixel": [64, 64]}))["hit"], "pick missed")
    check(await read("vre://source") == baseline, "preview modified the source")

    trim = await call("inlay", {
        "camera": {"width": 768, "height": 768}, "target": "star",
        "pixels": [[377, 344], [384, 340], [391, 344]],
        "id": "test_inlay", "name": "Trial gold chevron", "material": "gold",
        "radius_m": 0.0004, "max_depth_step_m": 0.001,
    })
    check((await call("preview", trim))["changed"] == ["test_inlay"], "unexpected inlay targets")
    check(await read("vre://source") == baseline, "inlay modified the source")

    cutout = {"width": 128, "height": 128, "transparent": True, "span": 0.34,
              "target": [0, 0, 0]}
    image = await session.call_tool("render", {"camera": cutout, "preview": edit})
    proof = await session.call_tool("compare", {
        "settings": {"reference_id": "trial-preview", "camera": cutout,
                     "mask": {"kind": "alpha", "threshold": 128}, "preview": edit},
        "png_base64": image.content[1].data, "include_sheet": True,
    })
    check(not proof.isError, proof.content[0].text)
    check(isinstance(proof.content[1], ImageContent), "missing reference sheet")
    comparison = json.loads(proof.content[0].text)
    check(comparison["selected_trial"] == 0 and comparison["selected_loss"] == 0,
          "reference trial did not reproduce the target")
    gap = await call("clearance", {"a": "star", "b": "bezel", "tolerance_m": 0.001})
    check(gap["distance_m"] >= 0 and gap["a"]["part_id"] == "star", "invalid witness")
    rubric = await call("assess", {"reference_id": "trial-preview", "standard": "benchmark",
        "revision": created["revision"], "cameras": [cutout, {**cutout, "yaw": 40}],
        "features": [{"name": "Pendant", "parts": []}], "preview": edit})
    check(rubric["status"] == "incomplete" and rubric["unreviewed"] == 5,
          "unscored art passed review")
    check(await read("vre://source") == baseline, "review modified the document")

    saved = await call("apply", edit)
    await call("apply", edit, expect_error="stale_revision")
    await call("apply", {**edit, "revision": saved["revision"],
                         "changes": [{"op": "set", "key": "jewel", "value": 0.5}]},
               expect_error="out_of_range")
    changed = await read("vre://source")
    check(changed != baseline, "edit had no effect")
    check(await call("summary") == saved, "stale edit changed the revision")
    restored = await call("undo", {"revision": saved["revision"]})
    check(await read("vre://source") == baseline, "undo failed")
    final = await call("redo", {"revision": restored["revision"]})
    check(await read("vre://source") == changed, "redo failed")

    journal = (await call("history", {"limit": 3}))["journal"]
    check(all(e["actor"].startswith("mcp:") for e in journal), "edits were not attributed")
    artifact = await call("export_glb", {"revision": final["revision"]})
    data = export.read_bytes()
    check(struct.unpack_from("<4sII", data) == (b"glTF", 2, len(data)), "invalid GLB header")
    check(artifact["bytes"] == len(data), "wrong export length")
    check(hints["delivery"].readOnlyHint, "delivery should be read-only")
    preview = await call("delivery", {"profile": "indexed", "proof_camera": {"width": 64, "height": 64}})
    check(preview["status"] == "ready" and export.read_bytes() == data, "delivery wrote to disk")
    compact = await call("export_glb", {"revision": final["revision"], "profile": "indexed"})
    check(compact["sha256"] == preview["sha256"] == hashlib.sha256(export.read_bytes()).hexdigest(),
          "export differed from the inspected package")
    check(compact["bytes"] < len(data), "expected a smaller indexed relic")
    # Long work: progress through the SDK, then the same work as a background task.
    check({"start", "task", "cancel"} <= tools, "missing task tools")
    check(hints["task"].readOnlyHint and not hints["start"].readOnlyHint, "wrong task hints")
    steps = []

    async def progressed(progress, total, message):
        steps.append((progress, total, message))

    probed = await session.call_tool("editability", {"probe": True}, progress_callback=progressed)
    check(not probed.isError, "probed editability failed")
    check(steps and all(a[0] < b[0] for a, b in zip(steps, steps[1:])), f"progress must rise: {steps}")
    check(steps[-1][1] and steps[-1][2].startswith("probe "), f"progress lacks total or stage: {steps}")
    started = await call("start", {"tool": "editability", "arguments": {"probe": True}})
    finished = await call("task", {"task_id": started["task_id"], "wait_ms": 30000})
    check(finished["status"] == "completed" and finished["stale"] is False, f"task: {finished}")
    check(finished["result"]["controls"]["count"] > 0, "task result lacks the report")
    await call("task", {"task_id": "t0-0"}, expect_error="unknown task")
    print(f"MCP {handshake.protocolVersion}: {len(tools)} tools, "
          f"{stats['triangles']} triangles, {len(data)} GLB bytes")


async def main():
    with tempfile.TemporaryDirectory(prefix="vre-mcp-") as work:
        project = Path(work) / "smoke.vre"
        export = Path(work) / "smoke.glb"
        server = StdioServerParameters(
            command=str(ROOT / "target/debug/vre"),
            args=["mcp", str(project), str(export), "--views", str(ROOT / "references/cube/views.json")],
        )
        async with stdio_client(server) as streams:
            async with ClientSession(*streams) as session:
                await exercise(session, export)


if __name__ == "__main__":
    asyncio.run(asyncio.wait_for(main(), timeout=60))
