#!/usr/bin/env python3
"""Check preview/apply receipts from the agent-operation CI smoke test."""

from __future__ import annotations

import argparse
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
    parser = argparse.ArgumentParser(description="Validate preview/apply output from an agent operation.")
    parser.add_argument("plan", type=Path)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("project", type=Path)
    parser.add_argument("--expected-vertices", type=int, default=6)
    parser.add_argument("--expected-triangles", type=int, default=8)
    parser.add_argument("--expected-parent", type=int, default=2)
    args = parser.parse_args()

    try:
        plan = load_json(args.plan)
        receipt = load_json(args.receipt)
        project = load_json(args.project)
    except ValueError as error:
        return fail(str(error))

    if plan.get("schema_version") != 1 or plan.get("operation") != "create_component":
        return fail("preview did not return a schema-v1 create_component plan")
    if plan.get("revision") != 0 or plan.get("parent_node_id") != args.expected_parent:
        return fail("preview revision or parent target is incorrect")
    geometry = plan.get("geometry")
    if not isinstance(geometry, dict):
        return fail("preview omitted geometry measurements")
    if (
        geometry.get("vertex_count") != args.expected_vertices
        or geometry.get("triangle_count") != args.expected_triangles
    ):
        return fail("preview geometry counts do not match the expected recipe")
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
