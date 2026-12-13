import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import codex_usage as usage


class QuotaHook(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.log = self.root / "session.jsonl"
        self.event = {"transcript_path": str(self.log), "hook_event_name": "PostToolUse"}

    def sample(self, used, name="primary", reset=4102444800, limit="codex"):
        limits = {"limit_id": limit, name: {"used_percent": used, "resets_at": reset}}
        with self.log.open("a") as stream:
            print(json.dumps({"type": "event_msg", "payload": {
                "type": "token_count", "rate_limits": limits}}), file=stream)

    def test_threshold_deduplication_and_reset(self):
        self.sample(89.9)
        self.assertIsNone(usage.notify(self.event, self.root))
        self.sample(90)
        result = usage.notify(self.event, self.root)
        self.assertIn("10 %", result["systemMessage"])
        self.assertIn("HANDOFF.md", result["hookSpecificOutput"]["additionalContext"])
        self.event["hook_event_name"] = "UserPromptSubmit"
        self.sample(99)
        self.assertIsNone(usage.notify(self.event, self.root))
        self.sample(100, reset=4102444900)
        self.assertIn("0 %", usage.notify(self.event, self.root)["systemMessage"])

    def test_independent_secondary_window_and_partial_tail(self):
        self.sample(97, "secondary")
        self.sample(100, limit="unrelated")
        with self.log.open("a") as stream:
            stream.write('{"rate_limits":')
        result = usage.notify(self.event, self.root)
        self.assertIn("secondary 3 %", result["systemMessage"])

    def test_ignore_unavailable_expired_invalid_and_context_usage(self):
        self.assertIsNone(usage.notify({"hook_event_name": "PostToolUse"}, self.root))
        self.log.write_text('{"type":"event_msg","payload":{"type":"token_count","info":{"total_tokens":999999}}}\n')
        self.assertIsNone(usage.notify(self.event, self.root))
        for used, reset in [(100, 1), (101, 4102444800), ("90", 4102444800), (95, None)]:
            self.sample(used, reset=reset)
            self.assertIsNone(usage.notify(self.event, self.root))
