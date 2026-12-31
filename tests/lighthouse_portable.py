"""Offline inventory, relay identity and Placeville checks. No SSH."""

import copy
import fcntl
import json
import os
import runpy
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

lh = runpy.run_path("src/runtime/lighthouse.py")
fixture = Path("examples/lighthouse")
base = tomllib.loads((fixture / "inventory.toml").read_text())


class Lighthouse(unittest.TestCase):
    def test_plan(self):
        self.assertEqual(lh["inventory"](base), {1: "east", 2: "east", 3: "west", 4: "east"})
        for change in (
            {"max_nodes": 1},
            {"nodes": [1, 2, 3]},
            {"alias": "west"},
            {"alias": "-F"},
            {"alias": "east;true"},
            {"scratch_mib": 12},
            {"nodes": [True, 2, 4]},
            {"nodes": [1, 2, 2]},
            {"extra": True},
        ):
            spec = copy.deepcopy(base)
            spec["hosts"][0].update(change)
            with self.subTest(change=change), self.assertRaises(lh["Failure"]):
                lh["inventory"](spec)
        for change in (
            {"schema_version": 2},
            {"timeout_seconds": 0},
            {"delay_ms": True},
            {"shell": ""},
        ):
            with self.assertRaises(lh["Failure"]):
                lh["inventory"](base | change)

    def test_diagnostics(self):
        nodes = [
            {"id": "a", "port": 31001, "peers": {"31003": "b"}},
            {"id": "b", "port": 31003, "peers": {"31001": "a"}},
        ]
        self.assertEqual(lh["topology"](nodes, [1, 3]), [[1, 3]])
        for peers in ({}, {"31001": "wrong"}, {"31002": "a"}):
            nodes[1]["peers"] = peers
            self.assertIsNone(lh["topology"](nodes, [1, 3]))

    def test_lease_and_cleanup(self):
        token = "a" * 48
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / ".berth-lighthouse"
            root.mkdir(mode=0o700)
            sibling = root / ("b" * 48)
            sibling.mkdir(mode=0o700)
            job = root / token
            job.mkdir(mode=0o700)
            marker = job / "owner"
            marker.write_text("wrong")

            def call(op):
                result = subprocess.run(
                    [
                        sys.executable,
                        "-I",
                        "-c",
                        Path("src/runtime/lighthouse.py").read_text(),
                        "unused",
                        "test",
                        "{}",
                        "{}",
                        "worker",
                    ],
                    env={"HOME": temp},
                    capture_output=True,
                    check=False,
                    input=lh["encode"](
                        {"protocol": 1, "op": op, "version": "test", "token": token}
                    ),
                    timeout=4,
                )
                return json.loads(result.stdout)

            self.assertEqual(call("down"), {"error": "ownership mismatch"})
            marker.write_text(token)
            fd = os.open(job, os.O_DIRECTORY)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX)
                self.assertEqual(call("down"), {"reply": "active"})
                self.assertTrue((job / "stop").is_file())
            finally:
                os.close(fd)
            self.assertEqual(call("status"), {"reply": "stopped"})
            for _ in range(2):
                self.assertEqual(call("down"), {"reply": "absent"})
            self.assertFalse(job.exists())
            self.assertTrue(sibling.exists())

    def test_handoff(self):
        data = lh["states"](json.loads((fixture / "bulletin.json").read_text()))
        for revision in data:
            self.assertEqual(
                data[revision],
                subprocess.check_output([sys.executable, "-I", fixture / "fixture.py", revision]),
            )
        a, b = [json.loads(data[k])[0] for k in ("A", "B")]
        self.assertEqual(a["id"], b["id"])
        self.assertLess(a["message"], b["message"])
        self.assertIn("placeville/flood-1 B Bridge reopened", b["message"])


if __name__ == "__main__":
    unittest.main()
