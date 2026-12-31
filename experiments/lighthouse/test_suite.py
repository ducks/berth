"""Portable invariants. Revalidate recorded data without running any product."""

import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from chat import delivery  # noqa: E402
from evidence import validate  # noqa: E402
from suite import CLI, Trial, sha  # noqa: E402

SAMPLE = HERE.parents[1] / "docs/research/lighthouse-suite/guests"


def sample():
    return [json.loads((SAMPLE / (name + ".json")).read_bytes()) for name in ("manifest", "events")]


class Receipts(unittest.TestCase):
    def test_cross_product_correlation(self):
        m, events = sample()
        result = validate(m, events)
        self.assertTrue(result["suite"])
        self.assertFalse(result["physical"] or result["retention"])
        # Removing any one stage must invalidate the claim even after renumbering.
        for i in range(len(events)):
            edited = copy.deepcopy(events)
            del edited[i]
            for j, e in enumerate(edited, 1):
                e["seq"] = j
            with self.assertRaises((ValueError, KeyError)):
                validate(m, edited)
        for stage, field, value in [
            ("cold", "article", "0" * 64),
            ("cold", "sequence", 2),
            ("cold", "run", "a" * 24),
            ("cold", "inventory", "a" * 64),
            ("discover", "pin", "wrong"),
            ("connect", "received", "other"),
            ("chat", "received", "other"),
            ("chat", "evidence", "simulated"),
            ("ready", "connected", False),
            ("pins", "debug", "CANARY_private_key"),
            ("cleanup", "clean", False),
            ("survivor", "duration_ms", -1),
            ("warm", "verified", False),
            ("cold", "detour", False),
            ("replay", "retained", 1),
        ]:
            edited = copy.deepcopy(events)
            next(e for e in edited if e["stage"] == stage)[field] = value
            with self.assertRaises(ValueError, msg=field):
                validate(m, edited)
        events[4], events[5] = events[5], events[4]
        with self.assertRaises(ValueError):
            validate(m, events)

    def test_dual_loss(self):
        for case in ("dual-a", "dual-b"):
            folder = HERE.parents[1] / "docs/research/lighthouse-dual" / (case + "-1")
            m, events = [
                json.loads((folder / (name + ".json")).read_bytes())
                for name in ("manifest", "events")
            ]
            result = validate(m, events)
            self.assertEqual(result["failures"], [])
            self.assertTrue(result["clean"])
            self.assertFalse(result["suite"] or result["core"])
            for stage, key, value in [
                ("standby", "joined", False),
                ("outage", "refused", [7502]),
                ("outage", "bootstrap", 31001),
                ("still_offline", "reachable", [7501, 7503, 7504]),
            ]:
                edited = copy.deepcopy(events)
                next(e for e in edited if e["stage"] == stage)[key] = value
                with self.assertRaises(ValueError):
                    validate(m, edited)
            missing = [e for e in events if e["stage"] != "stop_warm"]
            for i, event in enumerate(missing, 1):
                event["seq"] = i
            with self.assertRaises(ValueError):
                validate(m, missing)

    def test_wrong_mode(self):
        m, events = sample()
        m["mode"] = "local"
        with self.assertRaises(ValueError):
            validate(m, events)

    def test_transport_is_exact(self):
        original = "é/東京/?q=%2F&x=🔑"
        payload = "2 | " + original
        rows = [{"content": payload, "author_verifying_key": "alice", "message_id": "synthetic"}]
        got = delivery(json.loads(json.dumps(rows)), "private", "alice", "2 | ", payload)
        self.assertEqual(original, got["received"])
        for alt in [payload.replace("%2F", "/"), payload.replace("/?", "?"), payload + " "]:
            with self.assertRaises(ValueError):
                delivery(rows, "private", "alice", "2 | ", alt)
        with self.assertRaises(ValueError):
            delivery(rows, "private", "wrong", "2 | ", payload)

    def test_failure_redaction(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            t = Trial(out, "loss")
            for error in (
                subprocess.TimeoutExpired("CANARY", 1),
                FileNotFoundError("CANARY"),
                ValueError("CANARY"),
            ):

                def fail():
                    raise error

                with self.assertRaises(type(error)):
                    t.record("ready", fail)
            raw = (out / "events.json").read_text()
            self.assertNotIn("CANARY", raw)
            self.assertEqual(json.loads(raw)[0]["reason"], "timeout")
            with patch.object(t, "berth", return_value=b"broken"):
                with self.assertRaises(ValueError):
                    t.inside("negative")
            with patch.dict(CLI, berth=out / "not-installed"):
                t.lab.mkdir()
                with self.assertRaises(FileNotFoundError):
                    t.berth("up")

    def test_wrong_owner(self):
        with tempfile.TemporaryDirectory() as tmp:
            t = Trial(Path(tmp), "loss")
            t.lab.mkdir()
            (t.lab / "owner").write_text("unrelated")
            with patch.object(t, "berth") as call:
                with self.assertRaises(ValueError):
                    t.down()
                call.assert_not_called()

    def test_fixture(self):
        for row in json.loads((HERE / "fixture/comparison.json").read_bytes()):
            body = (HERE / "fixture" / (row["revision"].lower() + ".html")).read_bytes()
            self.assertEqual(sha(body), row["yhteys"]["sha256"])
            self.assertNotEqual(sha(body), row["majakka"]["sha256"])
            self.assertEqual(row["majakka"]["sha256"], row["tributary"]["sha256"])


if __name__ == "__main__":
    unittest.main()
