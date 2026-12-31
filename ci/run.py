"""Run one trusted downstream scenario. Keep all raw child output private."""

import argparse
import ctypes
import hashlib
import json
import os
import re
import secrets
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

TOOLS = ("freenet", "fdev")
ACTIONS = {
    "startup",
    "shutdown",
    "partition",
    "delay",
    "loss",
    "traffic",
    "heal",
    "crash",
    "restart",
    "connected",
    "wait",
    "put",
    "update",
    "converge",
}
PR_SET_CHILD_SUBREAPER = 36
cancelled = 0


def cancel(sig, _frame):
    global cancelled
    cancelled = sig


class Failure(Exception):
    def __init__(self, reason, code=1):
        self.reason, self.code = reason, code


def require(condition, reason):
    if not condition:
        raise Failure(reason)


def invoke(command, work, env, deadline):
    with tempfile.TemporaryFile(dir=work) as output:
        if cancelled or time.monotonic() >= deadline:
            raise Failure(
                "cancelled" if cancelled else "timeout", 128 + cancelled if cancelled else 124
            )
        with subprocess.Popen(
            command,
            cwd=work,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=output,
            stderr=subprocess.DEVNULL,
        ) as child:
            while child.poll() is None:
                if cancelled or time.monotonic() >= deadline:
                    child.terminate()
                    try:
                        child.wait(25)
                    except subprocess.TimeoutExpired:
                        child.kill()
                    break
                try:
                    child.wait(0.1)
                except subprocess.TimeoutExpired:
                    pass
        output.seek(0)
        return child.returncode, output.read(4 << 20)


def select_runtime(pin, work, path):
    require(pin.is_file() and pin.stat().st_size <= 4096, "invalid runtime pin")
    expected = json.loads(pin.read_text())
    require(isinstance(expected, dict) and set(expected) == set(TOOLS), "invalid runtime pin")
    for name in TOOLS:
        source = shutil.which(name, path=path)
        require(source, f"missing {name}")
        target = work / name
        shutil.copyfile(source, target)
        with target.open("rb") as file:
            require(
                hashlib.file_digest(file, "sha256").hexdigest() == expected[name],
                f"{name} digest mismatch",
            )
        target.chmod(0o500)
    return expected


def sanitize(raw):
    report = json.loads(raw)
    require(
        report["schema_version"] == 1 and re.fullmatch(r"[a-zA-Z0-9_-]{1,64}", report["scenario"]),
        "invalid report",
    )
    steps = []
    for index, step in enumerate(report["steps"], 1):
        require(
            step["action"] in ACTIONS
            and step["status"] in ("passed", "failed", "skipped")
            and type(step["duration_ms"]) is int
            and step["duration_ms"] >= 0,
            "invalid step",
        )
        steps.append(
            {
                "index": index,
                "action": step["action"],
                "status": step["status"],
                "duration_ms": step["duration_ms"],
            }
        )
    require(
        len(steps) >= 3 and steps[0]["action"] == "startup" and steps[-1]["action"] == "shutdown",
        "incomplete report",
    )
    return report["scenario"], steps, report["passed"] is True


def run(args, job, work, deadline):
    path = os.pathsep.join(p for p in os.get_exec_path() if os.path.isabs(p))
    cli = shutil.which(args.berth, path=path)
    require(cli, "missing berth")
    cli = Path(cli).resolve()
    # The Nix package wrapper prepends its own runtime to PATH.
    with cli.open("rb") as file:
        require(file.read(4) == b"\x7fELF", "use an unwrapped berth binary")
    source = str(args.runtime_bin.resolve(strict=True)) if args.runtime_bin else path
    tools = work / "bin"
    tools.mkdir()
    job["runtime"] = select_runtime(args.runtime, tools, source)
    env = {"HOME": str(work), "TMPDIR": str(work), "PATH": f"{tools}:{path}"}
    scenario = args.scenario.resolve(strict=True)
    require(scenario.is_file(), "missing scenario")
    command = [cli, "--file", scenario.with_name("berth.toml"), "test", scenario]
    job["phase"] = "scenario validation"
    code, _ = invoke(command + ["--check"], work, env, deadline)
    require(code == 0, "invalid scenario or manifest")
    with scenario.open("rb") as file:
        name = tomllib.loads(file.read(1 << 20).decode())["name"]
    require(re.fullmatch(r"[a-z0-9_-]{1,63}", name), "invalid scenario name")
    job["scenario"] = name
    job["phase"] = "doctor"
    code, raw = invoke([cli, "doctor", "--json"], work, env, deadline)
    doctor = json.loads(raw)
    for check in doctor["checks"]:
        name = check["name"]
        if name in (*TOOLS, "linux", "filesystem", "project"):
            require(check["ok"], f"doctor failed {name}")
            if name in TOOLS:
                version = check["detail"].split()[1]
                require(re.fullmatch(r"\d+\.\d+\.\d+", version), "invalid version")
                job["versions"][name] = version
    require(code == 0 and doctor["ready"] and len(job["versions"]) == 2, "doctor failed")
    job["phase"] = "scenario"
    code, raw = invoke(command + ["--json"], work, env, deadline)
    scenario_name, job["steps"], passed = sanitize(raw)
    require(scenario_name == job["scenario"], "scenario changed")
    for step in job["steps"]:
        if step["status"] == "failed":
            raise Failure(f"step {step['index']} {step['action']}", code if code > 0 else 1)
    require(
        code == 0 and passed and all(s["status"] == "passed" for s in job["steps"]),
        "inconsistent scenario result",
    )


def cleanup(work, token):
    # As a Linux child subreaper we also own any orphaned trial supervisors.
    end = time.monotonic() + 20
    while True:
        try:
            if not os.waitpid(-1, os.WNOHANG)[0]:
                if time.monotonic() >= end:
                    return False
                time.sleep(0.1)
        except ChildProcessError:
            break
    if (work / ".owner").read_text() != token:
        return False
    shutil.rmtree(work)
    return True


def publish(args, job):
    out = args.output
    (out / "report.json").write_text(json.dumps(job, indent=2) + "\n")
    suite = ET.Element("testsuite", name=job["scenario"], time=str(job["duration_ms"] / 1000))
    for step in job["steps"]:
        case = ET.SubElement(
            suite,
            "testcase",
            name=f"{step['index']} {step['action']}",
            time=str(step["duration_ms"] / 1000),
        )
        if step["status"] == "failed":
            ET.SubElement(case, "failure", message=step["action"])
        elif step["status"] == "skipped":
            ET.SubElement(case, "skipped")
    if not job["passed"] and (suite.find(".//failure") is None or not job["cleanup"]):
        case = ET.SubElement(suite, "testcase", name="job")
        ET.SubElement(case, "failure", message=job["failure"])
    suite.set("tests", str(len(suite)))
    suite.set("failures", str(len(suite.findall(".//failure"))))
    suite.set("skipped", str(len(suite.findall(".//skipped"))))
    ET.ElementTree(suite).write(out / "junit.xml", encoding="utf-8")
    versions = ", ".join(f"{k} {v}" for k, v in job["versions"].items()) or "unverified runtime"
    selection = ' --runtime-bin "$PAIR"' if args.runtime_bin else ""
    summary = (
        f"## {job['scenario']} · {job['failure'] or 'passed'}\n\n"
        f"{versions} · {job['duration_ms']} ms · cleanup {job['cleanup']}\n\n"
        f'    python3 -I ci/run.py --scenario "$SCENARIO" --runtime "$PIN"'
        f'{selection} --berth "$BERTH" --timeout {args.timeout} --output "$NEW_OUTPUT"\n'
    )
    (out / "summary.md").write_text(summary)
    print(summary, file=sys.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", required=True, type=Path)
    parser.add_argument("--runtime", required=True, type=Path)
    parser.add_argument(
        "--runtime-bin", type=Path, help="Select both tools exclusively from this directory"
    )
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--berth", default="berth")
    parser.add_argument("--timeout", type=int, default=120)
    args = parser.parse_args()
    if not 1 <= args.timeout <= 3600:
        parser.error("timeout must be 1–3600 seconds")
    os.umask(0o077)
    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, cancel)
    try:
        args.output.mkdir(parents=True, exist_ok=False)
    except OSError:
        parser.error("output must be a fresh writable directory")
    start = time.monotonic()
    token = secrets.token_hex(16)
    work = Path("/tmp") / f"berth-ci-{token}"
    job = {
        "schema_version": 1,
        "scenario": "preflight",
        "versions": {},
        "steps": [],
        "phase": "runtime",
        "passed": False,
        "cleanup": False,
        "failure": None,
    }
    code = 0
    try:
        require(
            sys.platform == "linux"
            and ctypes.CDLL(None).prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) == 0,
            "Linux child subreaper required",
        )
        work.mkdir()
        (work / ".owner").write_text(token)
        run(args, job, work, start + args.timeout)
    except Failure as error:
        job["failure"], code = error.reason, error.code
    except (OSError, ValueError, KeyError, TypeError, IndexError):
        job["failure"], code = f"invalid or unavailable input during {job['phase']}", 1
    if cancelled:
        job["failure"], code = "cancelled", 128 + cancelled
    elif time.monotonic() >= start + args.timeout:
        job["failure"], code = "timeout", 124
    try:
        job["cleanup"] = cleanup(work, token)
    except OSError:
        pass
    if cancelled and not code:
        job["failure"], code = "cancelled", 128 + cancelled
    if not job["cleanup"]:
        print(f"Check private workspace {work} before recovery", file=sys.stderr)
        job["failure"], code = job["failure"] or "cleanup failed", code or 1
    job.update(duration_ms=int(1000 * (time.monotonic() - start)), passed=code == 0, exit_code=code)
    publish(args, job)
    return code


if __name__ == "__main__":
    sys.exit(main())
