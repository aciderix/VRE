#!/usr/bin/env python3
"""Check that documentation links used in README.md resolve inside the repository."""

from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
README = ROOT / "README.md"
LINK_PATTERN = re.compile(r"\[[^\]]+\]\(([^)]+)\)")
REQUIRED_FILES = (
    "README.md",
    "AGENTS.md",
    "docs/vision.md",
    "docs/architecture.md",
    "docs/agent-interface.md",
    "docs/reconstruction.md",
    "docs/artistic-pipeline.md",
    "docs/roadmap.md",
    "docs/quality-and-evaluation.md",
    "docs/viewport.md",
    "docs/decisions/0005-agent-inspection-contract.md",
    "docs/decisions/0006-agent-operation-session.md",
    "crates/vre-agent/src/lib.rs",
    "scripts/check_agent_inspection.py",
    "schemas/agent-inspection-v1.schema.json",
)


def main() -> int:
    missing = [path for path in REQUIRED_FILES if not (ROOT / path).is_file()]
    if missing:
        print("Missing required documentation files:")
        for path in missing:
            print(f"  - {path}")
        return 1

    source = README.read_text(encoding="utf-8")
    broken: list[str] = []
    for raw_target in LINK_PATTERN.findall(source):
        target = raw_target.strip()
        if not target or target.startswith("#"):
            continue
        parsed = urlsplit(target)
        if parsed.scheme or parsed.netloc:
            continue
        relative_path = unquote(parsed.path)
        if not relative_path:
            continue
        candidate = (ROOT / relative_path).resolve()
        if ROOT not in candidate.parents and candidate != ROOT:
            broken.append(target)
        elif not candidate.exists():
            broken.append(target)

    if broken:
        print("Broken or unsafe README links:")
        for target in broken:
            print(f"  - {target}")
        return 1

    print(f"Documentation check passed ({len(REQUIRED_FILES)} required files).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
