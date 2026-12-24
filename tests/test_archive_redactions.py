"""Verify the public copies without requiring access to a private user profile."""
import hashlib
import json
from pathlib import Path
import re
import unittest


ROOT = Path(__file__).resolve().parents[1]


class ArchiveRedactionsTests(unittest.TestCase):
    def test_public_reports_match_the_redaction_manifest(self):
        files = json.loads((ROOT / "docs/archive-redactions.json").read_bytes())["files"]
        self.assertEqual(len(files), 29)
        self.assertEqual(sum(r["command_count"] for r in files.values()), 59)
        for name, record in files.items():
            with self.subTest(report=name):
                report = (ROOT / name).resolve()
                self.assertTrue(report.is_relative_to(ROOT / "data/reports"))
                raw = report.read_bytes()
                self.assertEqual(len(raw), record["bytes"])
                self.assertEqual(hashlib.sha256(raw).hexdigest(), record["public_sha256"])
                canonical = json.dumps(
                    json.loads(raw), ensure_ascii=False, sort_keys=True, separators=(",", ":")
                ).encode()
                self.assertEqual(hashlib.sha256(canonical).hexdigest(), record["public_payload_sha256"])
                profiles = re.findall(rb'(?i)[a-z]:[\\/]+users[\\/]+([^\\/"]+)', raw)
                self.assertEqual(profiles, [b"REDACTED"] * record["command_count"])
