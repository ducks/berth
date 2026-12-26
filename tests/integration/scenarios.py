"""Real trial isolation, convergence, assertion failures and abrupt client loss."""
import json
import os
from pathlib import Path
import signal
import subprocess as sp
import tempfile
import time
import xml.etree.ElementTree as ET

cli = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()
fixture = Path("tests/contract").resolve()
recovery = Path("examples/distributed/recovery.toml").resolve()


def invoke(cwd, *args, fail=False):
    result = sp.run([cli, *args], cwd=cwd, capture_output=True, text=True, timeout=180)
    assert (result.returncode != 0) == fail, (args, result.stdout, result.stderr)
    return result.stdout


def eventually(condition, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return
        time.sleep(.2)
    raise AssertionError("trial did not reach expected state")


def interrupt(project, sig):
    with tempfile.TemporaryDirectory() as tmp:
        plan = project / "wait.toml"
        plan.write_text("schema_version=1\nname='interrupt'\nsteps=[{action='wait',ms=60000}]")
        proc = sp.Popen([cli, "test", plan, "--json"], cwd=project,
                        env=dict(os.environ, TMPDIR=tmp), stdout=sp.PIPE, text=True)
        try:
            def ready():
                for lab in Path(tmp).glob("berth-trial-*"):
                    if (lab / ".berth/control").exists():
                        status = sp.run([cli, "ps", "--json"], cwd=lab, capture_output=True, timeout=10)
                        return status.returncode == 0 and json.loads(status.stdout)["status"] == "running"
                return False

            eventually(ready, 105)
            lab, = Path(tmp).glob("berth-trial-*")
            proc.send_signal(sig)
            out, _ = proc.communicate(timeout=30)
            assert proc.returncode != 0
            if sig == signal.SIGINT:
                assert not lab.exists() and not json.loads(out)["passed"]
            else:
                eventually(lambda: not (lab / ".berth/control").exists(), 20)
                assert json.loads(invoke(lab, "ps", "--json"))["status"] == "stopped"
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()


with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp)
    invoke(project, "init", "--name", "same", "--nodes", "5")
    try:
        invoke(project, "up")
        generation = json.loads(invoke(project, "top", "--json"))["generation"]
        for root, case in [(project, recovery), (fixture, "disappearance.toml")]:
            result = json.loads(invoke(root, "test", case, "--json"))
            assert result["passed"] and all(s["status"] == "passed" for s in result["steps"])
            print(result["scenario"], result["duration_ms"], "ms", flush=True)
        wrong = project / "wrong.toml"
        wrong.write_text((fixture / "disappearance.toml").read_text().replace(
            'expected_hex = "41"', 'expected_hex = "43"', 1).replace(
            "schema_version = 1", "schema_version = 1\ntimeout_seconds = 3"))
        suite = ET.fromstring(invoke(fixture, "test", wrong, "--junit", fail=True))
        assert "state mismatch" in suite.findtext(".//failure", ""), ET.tostring(suite)
        assert suite.find(".//skipped") is not None and suite[-1].get("name").endswith("shutdown")
        interrupt(project, signal.SIGINT)
        interrupt(project, signal.SIGKILL)
        control = json.loads(invoke(project, "top", "--json"))
        assert control["generation"] == generation and control["connected"] and not control["fault"]
    finally:
        invoke(project, "down", "--volumes")
print("real scenarios, failing JUnit, interrupts and control lab verified")
