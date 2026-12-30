"""Real private peers. Use a clean, independent consumer with no lab state."""

import json
import os
import shutil
import signal
import subprocess as sp
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path

root = Path.cwd()
driver = root / "ci/run.py"
pin = root / "ci/baseline.json"
cli = root / "target/release/berth"
canary = "PRIVATE-CANARY-7241"


def ports():
    result = set()
    for name in ("tcp", "tcp6", "udp", "udp6"):
        for line in Path("/proc/net", name).read_text().splitlines()[1:]:
            fields = line.split()
            port = int(fields[1].split(":")[1], 16)
            if (
                name.startswith("tcp")
                and fields[3] == "0A"
                and 7501 <= port <= 7503
                or name.startswith("udp")
                and 31001 <= port <= 31003
            ):
                result.add((name, fields[1], fields[9]))
    return result


def start(label, scenario="disappearance.toml", timeout=90, missing=False, pipe=False, pair=None):
    command = [
        "python3",
        "-I",
        driver,
        "--scenario",
        scenario,
        "--runtime",
        pin,
        "--berth",
        cli,
        "--timeout",
        str(timeout),
        "--output",
        label,
    ]
    if pair:
        command += ["--runtime-bin", pair]
    env = dict(os.environ, PRIVATE_TOKEN=canary)
    if missing:
        env["PATH"] = str(project)
        command[0] = shutil.which("python3")
    if pipe:
        command = ["bash", "-o", "pipefail", "-c", '"$@" 2>&1 | cat', "test", *command]
    return sp.Popen(command, cwd=project, env=env, stdout=sp.PIPE, stderr=sp.STDOUT)


def finish(proc, label, expected=0):
    log = proc.communicate(timeout=150)[0]
    out = project / label
    assert proc.returncode == expected, (label, log)
    assert canary.encode() not in log + b"".join(f.read_bytes() for f in out.iterdir())
    report = json.loads((out / "report.json").read_text())
    suite = ET.parse(out / "junit.xml")
    assert bool(suite.findall(".//failure")) == bool(expected)
    assert report["cleanup"] and report["passed"] == (expected == 0)
    assert report["exit_code"] == expected
    assert ports() == before and not (project / ".berth").exists()
    print(label, report["duration_ms"], report["failure"], flush=True)
    return report


with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp)
    fixture = root / "tests/contract"
    wasm = Path("target/wasm32-unknown-unknown/release/berth_counter.wasm")
    (project / wasm).parent.mkdir(parents=True)
    for name in ["berth.toml", "disappearance.toml", wasm]:
        shutil.copy(fixture / name, project / name)
    before = ports()
    for label in ["first", "repeat"]:
        result = finish(start(label), label)
        assert [s["action"] for s in result["steps"]].count("converge") == 3
    wrong = (
        (project / "disappearance.toml")
        .read_text()
        .replace('expected_hex = "41"', 'expected_hex = "43"', 1)
    )
    (project / "wrong.toml").write_text(f"timeout_seconds=2\n# {canary}\n" + wrong)
    result = finish(start("broken", "wrong.toml", pipe=True), "broken", 1)
    assert result["failure"] == "step 3 converge" and result["steps"][-1]["status"] == "passed"
    assert finish(start("absent", missing=True), "absent", 1)["failure"] == "missing freenet"
    (project / "wait.toml").write_text(
        'schema_version=1\nname="pause"\nsteps=[{action="wait",ms=60000}]'
    )
    finish(start("deadline", "wait.toml", 2), "deadline", 124)
    proc = start("cancel", "wait.toml")
    for _ in range(300):
        children = Path(f"/proc/{proc.pid}/task/{proc.pid}/children").read_text().split()
        if any(Path(f"/proc/{pid}/cwd/.berth/control").exists() for pid in children):
            break
        time.sleep(0.05)
    else:
        proc.terminate()
        proc.wait(timeout=50)
        raise AssertionError("no live supervisor")
    lab = next(
        Path(f"/proc/{child}/cwd").resolve()
        for child in children
        if Path(f"/proc/{child}/cwd/.berth/control").exists()
    )
    proc.send_signal(signal.SIGTERM)
    finish(proc, "cancel", 143)
    assert not lab.exists() and not lab.parent.exists()
    shutil.copy(root / "examples/ci/yhteys.toml", project)
    shutil.copy(project / wasm, project / "counter.wasm")
    # Exercise explicit matrix selection with a second installation of the
    # reviewed pair. A separate candidate build is an opt-in provider input.
    pair = project / "candidate"
    pair.mkdir()
    for name in ("freenet", "fdev"):
        shutil.copy(shutil.which(name), pair / name)
    a, b = start("one"), start("two", "yhteys.toml", pair=pair)
    finish(a, "one")
    finish(b, "two")
