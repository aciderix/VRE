#!/usr/bin/env python3
"""Check preview/apply receipts from the agent-operation CI smoke test."""

from __future__ import annotations

import json
import sys
from pathlib import Path


def fail(message: str) -> int:
    print(f"Agent operation check failed: {message}", file=sys.stderr)
    return 1


def load_json(path: Path) -> dict:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise ValueError(f"cannot read {path}: {error}") from error


def main() -> int:
    if len(sys.argv) != 4:
        print("usage: check_agent_operation.py PLAN.json RECEIPT.json OUTPUT.vre")
        return 2

    try:
        plan = load_json(Path(sys.argv[1]))
        receipt = load_json(Path(sys.argv[2]))
        project = load_json(Path(sys.argv[3]))
    except ValueError as error:
        return fail(str(error))

    if plan.get("schema_version") != 1 or plan.get("operation") != "create_component":
        return fail("preview did not return a schema-v1 create_component plan")
    if plan.get("revision") != 0 or plan.get("parent_node_id") != 2:
        return fail("preview revision or parent target is incorrect")
    geometry = plan.get("geometry")
    if not isinstance(geometry, dict):
        return fail("preview omitted geometry measurements")
    if geometry.get("vertex_count") != 6 or geometry.get("triangle_count") != 8:
        return fail("preview geometry counts do not match the triangular extrusion")
    if not isinstance(geometry.get("world_bounds"), dict):
        return fail("preview omitted world-space bounds")

    if receipt.get("schema_version") != 1:
        return fail("apply receipt has an unsupported schema version")
    if receipt.get("revision_before") != 0 or receipt.get("revision_after") != 1:
        return fail("apply receipt has incorrect revision values")
    created_id = receipt.get("created_node_id")
    if not isinstance(created_id, int) or created_id <= 100:
        return fail("apply receipt has no project-unique created node ID")
    affected = receipt.get("affected_node_ids", [])
    if created_id not in affected or 2 not in affected:
        return fail("apply receipt omitted the created node or its parent")

    matching = [
        node
        for scene in project.get("scenes", [])
        for node in scene.get("nodes", [])
        if node.get("id") == created_id
    ]
    if len(matching) != 1 or matching[0].get("parent") != 2:
        return fail("saved project does not contain exactly one created child node")
    if matching[0].get("mesh") is None:
        return fail("created component has no saved mesh")

    print(
        f"Agent operation check passed: {geometry['vertex_count']} vertices, "
        f"{geometry['triangle_count']} triangles, created node {created_id}."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
