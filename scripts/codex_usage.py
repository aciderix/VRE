"""Codex hook. Warn once per low quota window in the current session."""
import hashlib
import json
import math
from pathlib import Path
import sys
import time

TAIL = 2 * 1024 * 1024
CACHE = Path(__file__).resolve().parents[1] / "out" / "codex-usage"


def snapshot(path):
    # Read only the active rollout. Never scan other conversations.
    with path.open("rb") as stream:
        stream.seek(max(0, stream.seek(0, 2) - TAIL))
        for line in reversed(stream.read(TAIL).splitlines()):
            if b'"rate_limits"' not in line:
                continue
            try:
                event = json.loads(line)
            except (ValueError, UnicodeError, RecursionError):
                continue
            if not isinstance(event, dict) or event.get("type") != "event_msg":
                continue
            payload = event.get("payload")
            if not isinstance(payload, dict) or payload.get("type") != "token_count":
                continue
            limits = payload.get("rate_limits")
            if isinstance(limits, dict) and limits.get("limit_id") in (None, "codex"):
                return limits
    return {}


def windows(limits, now):
    for name in ("primary", "secondary"):
        window = limits.get(name)
        if not isinstance(window, dict):
            continue
        used = window.get("used_percent")
        reset = window.get("resets_at")
        if type(used) not in (int, float) or not 0 <= used <= 100:
            continue
        if type(reset) is not int or reset <= now:
            continue
        yield name, 100 - used, reset


def notify(event, cache=CACHE):
    kind = event.get("hook_event_name")
    path = event.get("transcript_path")
    if kind not in ("UserPromptSubmit", "PostToolUse") or not isinstance(path, str):
        return
    limits = snapshot(Path(path))
    alerts = []
    for name, remaining, reset in windows(limits, time.time()):
        if remaining > 10:
            continue
        key = hashlib.sha256(f"{path}:{name}:{reset}".encode()).hexdigest()
        try:
            cache.mkdir(parents=True, exist_ok=True)
            (cache / key).touch(exist_ok=False)
        except FileExistsError:
            continue
        except OSError:
            pass  # A read-only checkout may repeat the warning.
        alerts.append(f"{name} {math.floor(remaining)} %")
    if alerts:
        message = "Quota Codex restant (" + ", ".join(alerts) + ")."
        return {
            "systemMessage": message,
            "hookSpecificOutput": {
                "hookEventName": kind,
                "additionalContext": message + " Save progress and update HANDOFF.md before continuing.",
            },
        }


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--check":
        try:
            values = list(windows(snapshot(Path(sys.argv[2])), time.time()))
        except (OSError, ValueError):
            values = []
        if not values:
            print("Quota Codex indisponible.")
            return 1
        for name, remaining, reset in values:
            print(f"{name} {remaining:g} % restant" + (" (alerte)" if remaining <= 10 else ""))
        return 0
    try:
        event = json.load(sys.stdin)
        if isinstance(event, dict):
            result = notify(event)
            if result:
                print(json.dumps(result, ensure_ascii=False))
    except (OSError, ValueError, RecursionError):
        pass  # Telemetry must never block work.
    return 0


if __name__ == "__main__":
    sys.exit(main())
