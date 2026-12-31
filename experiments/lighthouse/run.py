"""Portable reporting and explicit opt-in launch modes."""

import argparse
import fcntl
import json
import os
import re
import secrets
import shutil
import signal
import subprocess as sp
import sys
from pathlib import Path

from evidence import CASES, report
from suite import CLI, REPO, SOURCE, Trial, need, sha, tools


def preflight(case, guests=False, listing=False):
    checks = {}
    for n in ("berth", "majakka", "yhteys", "tributary"):
        checks[n] = (
            CLI[n].is_file() and os.access(CLI[n], os.X_OK) and (SOURCE[n] / ".git").exists()
        )
    checks["everyware"] = (SOURCE["everyware"] / "scripts/everyware").is_file()
    checks["kvm"] = os.access("/dev/kvm", os.R_OK | os.W_OK) and bool(shutil.which("nix"))
    checks["memory"] = (
        int(re.search(r"MemAvailable:\s*(\d+)", Path("/proc/meminfo").read_text())[1])
        > (6 if guests else 2) * 1024**2
    )
    checks["disk"] = shutil.disk_usage(REPO).free > (5 if guests else 1) * 1024**3
    checks["feed"] = all(
        (SOURCE["yhteys"] / "examples/feed/placeville" / r / "news/flood.html").is_file()
        for r in "ab"
    )
    checks["terminal"] = all(
        (SOURCE["tributary"] / "target/py" / pkg).is_dir() for pkg in ("pyte", "wcwidth")
    )
    checks["river"] = (
        (listing or guests or case == "chat")
        and bool(shutil.which("riverctl"))
        and sp.check_output(
            ["riverctl", "-V"],
            env={
                "PATH": os.environ["PATH"],
                "RIVERCTL_NO_VERSION_CHECK": "1",
                "HOME": "/nonexistent",
            },
            timeout=5,
        ).strip()
        == b"river 0.2.38"
    )
    checks["sandbox"] = (
        all(shutil.which(n) for n in ("bwrap", "unshare", "ip", "setsid", "tc"))
        and sp.run(["unshare", "-Urn", "true"], capture_output=True, timeout=5).returncode == 0
    )
    checks["crypto"] = (
        sp.run(
            [
                "python3",
                "-I",
                "-c",
                "from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey as K; K.generate().public_key().public_bytes_raw()",
            ],
            capture_output=True,
            timeout=5,
        ).returncode
        == 0
    )
    for name, digest in json.loads((REPO / "ci/baseline.json").read_bytes()).items():
        path = shutil.which(name)
        checks[name] = bool(path) and sha(Path(path).read_bytes()) == digest
    required = {"berth", "majakka", "yhteys", "memory", "disk", "feed"}
    if guests:
        required.update(["kvm", "everyware"])
    else:
        required.update(["sandbox", "crypto", "fdev", "freenet"])
    if guests or case == "chat":
        required.update(["tributary", "river", "terminal"])
    if listing:
        print(
            json.dumps(dict(checks=checks, versions=tools(), required=sorted(required)), indent=2)
        )
        print(
            "Local TCP 7501–7506 and UDP 31001–31006 are private per new namespace. Guest-only SSH pins console host keys. Loopback binds east 7509 and west 8511 fail on collision. Physical suite unavailable."
        )
        print("See docs/lighthouse-suite.md for the pinned shell and *_ROOT / *_BIN overrides.")
    missing = sorted(k for k in required if not checks[k])
    if missing:
        print("Blocked by missing prerequisites", *missing, file=sys.stderr)
    return not missing


def down(out):
    if not (out / "manifest.json").is_file():
        children = sorted(p for p in out.iterdir() if p.is_dir() and p.name.isdecimal())
        need(bool(children), "no receipts")
        for child in children:
            need(not child.is_symlink(), "symlink")
            down(child)
        return
    data = json.loads((out / "manifest.json").read_bytes())
    need(data["schema"] == 1 and re.fullmatch("[0-9a-f]{24}", data["run"]), "bad receipt")
    if not (out / "private").exists():
        return
    need(data["mode"] == "local" and not (out / ".lease").is_symlink(), "not local")
    with (out / ".lease").open() as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        trial = Trial(out, data["case"])
        trial.run = data["run"]
        if (out / "events.json").exists():
            trial.events = json.loads((out / "events.json").read_bytes())
        trial.down()


def interrupt(*_):
    raise KeyboardInterrupt


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "mode", choices=["preflight", "local", "guests", "physical", "report", "down"]
    )
    parser.add_argument("--case", choices=CASES, default=os.getenv("CASE") or "loss")
    parser.add_argument("--trials", type=int, default=os.getenv("TRIALS") or "1")
    args = parser.parse_args()
    mode = args.mode
    if mode == "physical":
        print("Blocked. No approved website worker for physical inventory. No SSH attempted.")
        return 2
    if mode == "guests":
        args.case = "chat"
    need(args.case in CASES and 1 <= args.trials <= 20, "unsupported request")
    given = os.getenv("RUN_DIR")
    if mode in ("down", "report") and not given:
        parser.error("set RUN_DIR")
    out = (
        Path(given).absolute()
        if given
        else REPO / "target" / ("lighthouse-" + secrets.token_hex(8))
    )
    need(not out.is_symlink(), "unsafe path")
    if mode == "report":
        return report(out)
    if mode == "down":
        down(out)
        print("No suite scratch remains")
        return 0
    if not preflight(args.case, mode == "guests", mode == "preflight"):
        return 2
    if mode == "preflight":
        return 0
    need(not out.exists(), "use a new run directory")
    print("RUN_DIR", out, flush=True)
    if mode == "guests":
        need(args.trials == 1, "one guest pair per invocation")
        env = dict(os.environ, SUITE_OUTPUT=str(out))
        sp.run(
            [
                sys.executable,
                "-I",
                REPO / "tests/integration/lighthouse_driver.py",
                os.environ["SUITE_DRIVER"],
                CLI["berth"],
            ],
            env=env,
            check=True,
        )
        return report(out)
    if args.case in ("untouched", "probed"):
        need(args.trials == 1 and 1 <= int(os.environ.get("HOURS") or 0) <= 24, "set HOURS 1..24")
    signal.signal(signal.SIGTERM, interrupt)
    if args.trials > 1:
        out.mkdir(parents=True)
    for i in range(1, args.trials + 1):
        folder = out if args.trials == 1 else out / str(i)
        trial = Trial(folder, args.case, i)
        try:
            trial.execute()
        except (OSError, ValueError, KeyError, RuntimeError, sp.SubprocessError):
            print("Trial failed", i, file=sys.stderr)
            if trial.lab.exists():
                print(
                    "Cleanup incomplete. Retry make lighthouse-suite-down with the printed RUN_DIR.",
                    file=sys.stderr,
                )
                return 1
    return report(out)


if __name__ == "__main__":
    sys.exit(main())
