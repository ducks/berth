"""Offline boundary checks for the downstream runner."""

import hashlib
import json
import runpy
import tempfile
import unittest
from pathlib import Path

ci = runpy.run_path("ci/run.py")
Failure = ci["Failure"]


class Consumer(unittest.TestCase):
    def test_no_free_text(self):
        secret = "SENSITIVE"
        steps = [
            {"action": a, "duration_ms": 1, "detail": secret, "status": "passed"}
            for a in ("startup", "connected", "shutdown")
        ]
        raw = {
            "schema_version": 1,
            "scenario": "fixture",
            "project": secret,
            "versions": [secret],
            "steps": steps,
            "passed": True,
        }
        self.assertNotIn(secret, str(ci["sanitize"](json.dumps(raw))))
        steps[1]["action"] = secret
        with self.assertRaises(Failure):
            ci["sanitize"](json.dumps(raw))

    def test_ownership(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            (work / ".owner").write_text("other")
            self.assertFalse(ci["cleanup"](work, "mine"))
            self.assertTrue(work.exists())

    def test_tamper(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            pin = path / "pin.json"
            pin.write_text(
                json.dumps(dict.fromkeys(ci["TOOLS"], hashlib.sha256(b"old").hexdigest()))
            )
            binary = path / "freenet"
            binary.write_text("changed")
            binary.chmod(0o700)
            work = path / "work"
            work.mkdir()
            with self.assertRaisesRegex(Failure, "digest mismatch"):
                ci["select_runtime"](pin, work, tmp)


if __name__ == "__main__":
    unittest.main()
