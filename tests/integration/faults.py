"""Run against real peers, with a simultaneous unaffected control lab."""
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile
import time

cli = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()


def run(lab, *args, fail=False):
    result = sp.run([cli, *args, "--json"], cwd=lab, text=True, capture_output=True, timeout=90)
    assert bool(result.returncode) == fail, (args, result.stderr)
    if not fail:
        return json.loads(result.stdout)


def observe(lab, counter):
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        snapshot = run(lab, "top")
        assert all(n["responsive"] for n in snapshot["nodes"])
        stats = snapshot["fault"]["counters"]
        if stats[counter]:
            print(snapshot["fault"], flush=True)
            return
        time.sleep(.25)
    raise AssertionError(f"no {counter} observed in the real traffic queue")


with tempfile.TemporaryDirectory(prefix="faults-") as work:
    a, b = (Path(work) / s for s in ("a", "b"))
    try:
        for lab in (a, b):
            lab.mkdir()
            run(lab, "init", "--name", "same", "--nodes", "3")
            run(lab, "up")
        control = run(b, "top")["generation"]
        run(a, "fault", "partition", "--group", "node-1,node-1", fail=True)
        assert "fault" not in run(a, "ps")
        for args, counter in [
            (["partition", "--group", "node-1,node-3"], "drops"),
            (["delay", "--node", "node-1", "--ms", "150"], "packets"),
            (["loss", "--node", "node-2", "--percent", "100"], "drops"),
        ]:
            run(a, "fault", *args)
            run(a, "fault", *args, fail=True)
            observe(a, counter)
            other = run(b, "top")
            assert other["fault"] is None and other["connected"] and other["generation"] == control
            assert "fault" not in run(a, "heal")
            run(a, "heal")
        crashed = run(a, "fault", "crash", "--node", "node-2")
        assert crashed["nodes"][1]["namespace_pid"] is None
        assert crashed["status"] == "degraded"
        run(a, "fault", "crash", "--node", "node-2", fail=True)
        assert run(a, "restart", "--node", "node-2")["status"] == "running"
        run(a, "fault", "partition", "--group", "node-1")
        run(a, "stop")
        assert "fault" not in run(a, "start")
        assert run(b, "top")["generation"] == control
    finally:
        for lab in (a, b):
            if (lab / "berth.toml").exists():
                run(lab, "down", "--volumes")
