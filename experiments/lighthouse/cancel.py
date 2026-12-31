"""Opt-in concurrent cancellation check. Only signal the direct controller child."""

import json
import os
import subprocess
import sys
import time
from pathlib import Path

script = Path(__file__).resolve().with_name("suite.py")
root = Path(os.environ["RUN_DIR"]).absolute()
root.mkdir(parents=True, mode=0o700)
env = dict(
    PATH=os.environ["PATH"],
    HOME=str(root),
    **{k: v for k, v in os.environ.items() if k.endswith(("_ROOT", "_BIN"))},
)


def invoke(folder, *args, **kwargs):
    return subprocess.Popen(
        [sys.executable, "-I", script, *args], env=dict(env, RUN_DIR=str(folder)), **kwargs
    )


def receipts(folder):
    path = folder / "events.json"
    return json.loads(path.read_bytes()) if path.exists() else []


a, b = root / "1", root / "2"
with invoke(a, "local", stderr=subprocess.DEVNULL) as doomed, invoke(b, "local") as control:
    end = time.monotonic() + 110
    while not (receipts(a) and receipts(b)):
        if time.monotonic() > end or doomed.poll() is not None or control.poll() is not None:
            raise RuntimeError("concurrent launch failed")
        time.sleep(0.1)
    if receipts(a)[0]["lab"] == receipts(b)[0]["lab"]:
        raise RuntimeError("shared generation")
    with invoke(a, "down", stderr=subprocess.DEVNULL) as busy:
        if not busy.wait(timeout=10):
            raise RuntimeError("active run removed")
    doomed.terminate()
    if not doomed.wait(timeout=50) or control.wait(timeout=600):
        raise RuntimeError("cancellation")
    if not receipts(a)[-1].get("clean") or not receipts(b)[-1].get("clean"):
        raise RuntimeError("cleanup")
for folder in (a, b, a, b):
    with invoke(folder, "down") as repeat:
        if repeat.wait(timeout=20):
            raise RuntimeError("repeated teardown")
print("Independent control survived cancellation. Both clean.")
