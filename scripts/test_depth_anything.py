"""Adapter boundary checks without inference dependencies or network access."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from depth_anything import checked, select, MODELS

ROOT = Path(__file__).resolve().parents[1]


class LocalDepth(unittest.TestCase):
    def setUp(self):
        self.root = ROOT / "references/cube"
        self.ws = json.loads((self.root / "oriented.json").read_bytes())

    def test_select_fit_and_verify_source(self):
        rows = select(self.ws, ["top", "front"])
        self.assertEqual([v["id"] for v, _ in rows], ["top", "front"])
        src = rows[0][1]
        raw, digest = checked(self.root / src["file"], 16*1024**2, [src["sha256"]])
        self.assertEqual(hashlib.sha256(raw).hexdigest(), digest)

    def test_exclude_non_construction_and_duplicate_views(self):
        for names in ([], ["front_oblique"], ["hero"], ["front", "front"], ["../front"]):
            with self.subTest(names=names), self.assertRaises(ValueError):
                select(self.ws, names)

    def test_crop_and_filename_must_be_local(self):
        view, src = select(self.ws, ["front"])[0]
        view["window_px"][0] = -1
        with self.assertRaises(ValueError):
            select(self.ws, ["front"])
        view["window_px"][0] = 9
        src["file"] = "../sheet.png"
        with self.assertRaises(ValueError):
            select(self.ws, ["front"])

    def test_unknown_weights_and_size_limit(self):
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / "local.onnx"
            file.write_bytes(b"unexpected")
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                checked(file, 100_000_000, MODELS)
            with self.assertRaisesRegex(ValueError, "bounded"):
                checked(file, 4, MODELS)
