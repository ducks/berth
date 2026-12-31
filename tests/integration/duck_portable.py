"""Synthetic controls only. No River, PTY dependencies or namespace required."""
from pathlib import Path
import json
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2]/"examples/lost-duck"))
import client
import run


class Controls(unittest.TestCase):
    def test_approved_helper_changes(self):
        with tempfile.TemporaryDirectory() as d:
            helper = Path(d)/"riverctl"
            helper.write_bytes(b"reviewed")
            approved = run.approval({"helper": run.digest(helper)})
            helper.write_bytes(b"changed")
            self.assertNotEqual(approved, run.approval({"helper": run.digest(helper)}))
            with self.assertRaisesRegex(client.Failure, "changed_runtime"):
                client.preflight(helper, approved)
            with self.assertRaisesRegex(client.Failure, "missing_runtime"):
                client.preflight(Path(d)/"missing", approved)

    def test_launcher_refuses_changed_binary_before_invocation(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            helper = root/"riverctl"
            helper.write_bytes(b"approved")
            candidate = root/"candidate"
            candidate.write_bytes(b"fixture")
            args = [sys.executable, "-B", run.__file__, candidate, "--riverctl", helper]
            token = json.loads(subprocess.check_output(args))["approval"]
            helper.write_bytes(b"#!/bin/sh\necho PRIVATE_CANARY\n")
            helper.chmod(0o700)
            output = root/"evidence"
            result = subprocess.run([*args, "--approve", token, "--output", output],
                                    capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 2)
            self.assertIn(b"review changed inputs", result.stderr)
            self.assertFalse(output.exists())
            self.assertNotIn(b"CANARY", result.stderr + result.stdout)

    def test_hostile_helper(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            for code, exc in [("raise SystemExit(47)", client.Failure),
                              ("import signal; signal.raise_signal(signal.SIGTERM)", client.Failure),
                              ("import time; time.sleep(30)", subprocess.TimeoutExpired)]:
                helper = root/"helper.py"
                helper.write_text('print("PRIVATE_CANARY", flush=True)\n'+code)
                with self.assertRaises(exc) as caught:
                    client.call(root, [sys.executable, helper], "probe", timeout=.3)
                self.assertNotIn("CANARY", str(caught.exception))
                self.assertEqual(list(root.iterdir()), [helper])


if __name__ == "__main__":
    unittest.main()
