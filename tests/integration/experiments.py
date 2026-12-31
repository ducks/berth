"""Real fault evidence, cancellation, deadline and control generation checks."""
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import tempfile
import time

cli = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()
example = Path("examples/distributed").resolve()


def run(*args, fail=False, offline=False):
    p = sp.run([cli, *args, "--json"], cwd=root, text=True, capture_output=True,
               env=dict(env, PATH="/missing") if offline else env, timeout=400)
    assert p.returncode == int(fail), (args, p.stderr)
    return json.loads(p.stdout)


with tempfile.TemporaryDirectory(prefix="matrix-") as tmp:
    root = Path(tmp)
    scratch = root / "tmp"
    scratch.mkdir()
    env = dict(os.environ, TMPDIR=str(scratch))
    for f in ("berth.toml", "recovery.toml", "experiment.toml"):
        shutil.copyfile(example / f, root / f)
    spec = (root/"experiment.toml").read_text()
    plan = run("experiment", "plan", "experiment.toml", offline=True)
    assert len(plan["order"]) == 4 and not (root/".berth").exists()
    try:
        run("up", "--network-only")
        generation = run("top")["generation"]
        result = run("experiment", "run", "experiment.toml", "--output", "a",
                     "--expect-plan", plan["fingerprint"])
        assert result["passed"] and run("experiment", "report", "a", offline=True) == result
        assert run("experiment", "compare", "a", "a", offline=True)["passed"]
        cases = {c["id"]: c for c in plan["cases"]}
        for line in (root/"a/trials.jsonl").read_text().splitlines():
            row = json.loads(line)["data"]
            case = cases[row["id"].rsplit("-", 1)[0]]
            assert row["exposure_ms"] >= case["hold_ms"]
            assert all(row[k] for k in ("drops_observed", "healed", "rejoined", "cleanup"))
        print("Four independent trials verified", flush=True)
        (root/"long.toml").write_text(spec.replace('"500ms", "2s"', '"60s"'))
        with sp.Popen([cli, "experiment", "run", "long.toml", "--output", "partial", "--json"],
                      cwd=root, env=env, stdout=sp.PIPE, stderr=sp.PIPE) as proc:
            try:
                deadline = time.monotonic() + 110
                while time.monotonic() < deadline and proc.poll() is None:
                    controllers = list(scratch.glob("berth-experiment-*/berth-trial-*/.berth/control"))
                    if controllers:
                        status = sp.run([cli, "ps", "--json"], cwd=controllers[0].parents[1],
                                        env=env, timeout=15, capture_output=True)
                        if status.returncode == 0 and json.loads(status.stdout).get("fault"):
                            break
                    time.sleep(.1)
                else:
                    raise AssertionError("no active traffic fault")
                proc.terminate()
                out, err = proc.communicate(timeout=50)
                assert proc.returncode == 1 and json.loads(out) == run(
                    "experiment", "report", "partial", offline=True, fail=True), err
                partial, = json.loads(out)["cases"].values()
                assert partial["canceled"] == partial["unstarted"] == 1 and not partial["cleanup_failed"]
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    proc.wait(timeout=90)
        short = spec.replace('"500ms", "2s"', '"500ms"').replace("180", "1")
        (root/"deadline.toml").write_text(short.replace("30000", "1000").replace("repetitions = 2", "repetitions = 1"))
        timed = run("experiment", "run", "deadline.toml", "--output", "late", fail=True)
        assert timed["cases"]["n5-h500"]["timed_out"] == 1
        assert timed["cases"]["n5-h500"]["cleanup_failed"] == 0
        assert not list(scratch.glob("berth-experiment-*"))
        control = run("top")
        assert control["generation"] == generation and control["connected"] and not control["fault"]
        print("Interrupt during partition, deadline, scratch cleanup and unrelated live lab verified")
    finally:
        run("down", "--volumes")
