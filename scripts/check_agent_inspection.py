#!/usr/bin/env python3
"""Validate the stable agent inspection JSON and optional PNG artifacts."""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
EXPECTED_VIEWS = {"front", "right", "top", "three-quarter"}


def fail(message: str) -> int:
    print(f"Agent inspection check failed: {message}", file=sys.stderr)
    return 1


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: check_agent_inspection.py REPORT.json RENDER_DIRECTORY")
        return 2

    report_path = Path(sys.argv[1])
    try:
        document = json.loads(report_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return fail(f"cannot read report: {error}")

    if document.get("format") != "vre.agent_inspection":
        return fail("unexpected format identifier")
    if document.get("schema_version") != 1:
        return fail("unsupported top-level schema version")

    inspection = document.get("inspection", {})
    if inspection.get("schema_version") != 1:
        return fail("unsupported project inspection schema version")
    if inspection.get("coordinate_system") != {
        "linear_unit": "meter",
        "up_axis": "Z",
    }:
        return fail("coordinate-system metadata is missing or incorrect")

    scenes = inspection.get("scenes", [])
    diagnostics = document.get("visual_diagnostics", [])
    expected_count = len(scenes) * len(EXPECTED_VIEWS)
    if len(diagnostics) != expected_count:
        return fail(f"expected {expected_count} diagnostic views, found {len(diagnostics)}")

    seen: set[tuple[int, str]] = set()
    for scene in scenes:
        nodes = scene.get("nodes", [])
        if scene.get("node_count") != len(nodes):
            return fail(f"scene {scene.get('id')} node count does not match node list")
        if scene.get("mesh_count") != sum(node.get("mesh") is not None for node in nodes):
            return fail(f"scene {scene.get('id')} mesh count does not match node details")
        for node in nodes:
            matrix = node.get("world_transform_row_major", [])
            if len(matrix) != 4 or any(len(row) != 4 for row in matrix):
                return fail(f"node {node.get('id')} has no 4x4 world transform")
            mesh = node.get("mesh")
            if mesh is not None:
                if mesh.get("vertex_count", 0) < 0 or mesh.get("triangle_count", 0) < 0:
                    return fail(f"node {node.get('id')} has invalid geometry counts")
                if mesh.get("world_bounds") is None:
                    return fail(f"mesh node {node.get('id')} has no world bounds")

    for item in diagnostics:
        key = (item.get("scene_id"), item.get("view"))
        if key in seen:
            return fail(f"duplicate diagnostic view {key}")
        seen.add(key)
        if item.get("view") not in EXPECTED_VIEWS:
            return fail(f"unknown diagnostic view {item.get('view')}")
        image_path = Path(item.get("path", ""))
        if not image_path.is_file():
            return fail(f"missing diagnostic PNG: {image_path}")
        data = image_path.read_bytes()
        if len(data) < 33 or data[:8] != PNG_SIGNATURE:
            return fail(f"invalid PNG header: {image_path}")
        width, height = struct.unpack(">II", data[16:24])
        if (width, height) != (item.get("width"), item.get("height")):
            return fail(f"PNG dimensions disagree with report: {image_path}")
        if width == 0 or height == 0:
            return fail(f"zero-sized PNG: {image_path}")
        camera = item.get("camera", {})
        required_camera = (
            "target", "yaw_radians", "pitch_radians",
            "distance_meters", "vertical_fov_radians",
        )
        if not all(name in camera for name in required_camera):
            return fail(f"camera metadata is incomplete for {key}")
        ratio = item.get("stats", {}).get("coverage_ratio")
        if not isinstance(ratio, (int, float)) or not 0.0 <= ratio <= 1.0:
            return fail(f"invalid coverage ratio for {key}")
        mesh_count = item.get("stats", {}).get("mesh_count", 0)
        covered_pixels = item.get("stats", {}).get("covered_pixels", 0)
        if mesh_count > 0 and covered_pixels == 0:
            return fail(f"mesh-bearing diagnostic view is empty for {key}")

    print(
        f"Agent inspection check passed: {len(scenes)} scene(s), "
        f"{sum(len(scene.get('nodes', [])) for scene in scenes)} node(s), "
        f"{len(diagnostics)} diagnostic PNG(s)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
