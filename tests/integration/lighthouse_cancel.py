"""Run in the east guest. Interrupt only the controller we spawned."""

import json
import subprocess
import time
from pathlib import Path

with subprocess.Popen(
    ["berth", "lighthouse", "run", "cut.toml", "--wasm", "/tmp/app.wasm", "--output", "cancelled"],
    stdout=subprocess.DEVNULL,
) as child:
    try:
        for _ in range(120):
            if list(Path(".berth-lighthouse").glob("*/.berth/nodes/*/startup.log")):
                break
            time.sleep(0.2)
        else:
            raise AssertionError("expected a live worker")
        state = json.loads(
            subprocess.check_output(["berth", "lighthouse", "status", "cancelled/receipt.json"])
        )
        assert state == {"east": "active", "west": "active"}, state
        for host in ("east", "west"):
            listeners = subprocess.check_output(
                ["ssh", "-oStrictHostKeyChecking=yes", "-oBatchMode=yes", host, "ss -H -lntu"],
                text=True,
            )
            for line in listeners.splitlines():
                port = int(line.split()[4].rsplit(":", 1)[-1])
                assert not (7501 <= port <= 7504 or 31001 <= port <= 31004), port

    finally:
        if child.poll() is None:
            child.terminate()
    assert child.wait(65) != 0
result = json.loads(Path("cancelled/reports/report.json").read_text())
assert result["failure"] == "cancelled" and set(result["cleanup"].values()) == {"absent"}, result
