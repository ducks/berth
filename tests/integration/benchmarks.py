"""Real budget gates, baseline comparisons, matrix isolation and failure reporting."""
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time

cli = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()
fixture = Path("tests/contract").resolve()


def run(*args, fail=False):
    result = subprocess.run([cli, *args, "--json"], cwd=lab, text=True, capture_output=True,
                            timeout=300, env=dict(os.environ, TMPDIR=str(scratch)))
    assert bool(result.returncode) == fail, (result.stdout, result.stderr)
    assert not list(scratch.glob("berth-bench-*")), list(scratch.iterdir())
    return json.loads(result.stdout)


def interrupt(*args):
    with subprocess.Popen([cli, *args, "--json"], cwd=lab, text=True, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, env=dict(os.environ, TMPDIR=str(scratch))) as proc:
        try:
            deadline = time.monotonic() + 100
            while not any(scratch.glob("berth-bench-*/.berth/control")):
                assert proc.poll() is None and time.monotonic() < deadline, args
                time.sleep(.05)
            # Signal only the CLI, leaving any nested benchmark to its owner.
            proc.terminate()
            out, err = proc.communicate(timeout=120)
            assert proc.returncode == 1, (out, err)
            report = json.loads(out)
            assert not report["passed"] and not list(scratch.iterdir()), report
            return report
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=120)


with tempfile.TemporaryDirectory(prefix="measure-") as tmp:
    lab = Path(tmp)
    scratch = lab / "scratch"
    scratch.mkdir()
    run("init", "--nodes", "3")
    try:
        run("up")
        control = run("top")["generation"]
        first = run("bench", "--warmup", "1", "--runs", "2")
        assert first["passed"] and [s["warmup"] for s in first["samples"]] == [True, False, False]
        for metric in ["total_ms", "child_cpu_ms", "ready_rss_bytes", "storage_bytes", "step_2_restart_ms"]:
            data = [s["values"][metric] for s in first["samples"][1:]]
            summary = first["metrics"][metric]
            assert summary["samples"] == 2 and min(data) > 0
            assert summary["median"] == statistics.median(data) and summary["max"] == max(data)
        (lab / "base.json").write_text(json.dumps(first))
        for field, message in [("workload", "identical staged inputs"),
                               ("metrics", "metrics do not match samples")]:
            invalid = json.loads(json.dumps(first))
            if field == "metrics":
                invalid[field]["total_ms"]["max"] += 1
            else:
                invalid[field] = "different"
            (lab / "invalid.json").write_text(json.dumps(invalid))
            rejected = subprocess.run([cli, "bench", "--baseline", "invalid.json", "--json"],
                                      cwd=lab, text=True, capture_output=True, timeout=30)
            assert rejected.returncode == 1 and not rejected.stdout and message in rejected.stderr
        (lab / "budget.toml").write_text("schema_version=1\n[max]\ntotal_ms=0\n")
        regression = run("bench", "--baseline", "base.json", "--budget", "budget.toml",
                         "--runs", "1", fail=True)
        assert not regression["passed"] and "exceeds" in regression["errors"][0]
        assert regression["median_delta"]["total_ms"] == (regression["metrics"]["total_ms"]["median"]
                                                            - first["metrics"]["total_ms"]["median"])
        assert run("top")["generation"] == control
        print("warmup exclusion, summaries, budget failure and live control verified", flush=True)
    finally:
        run("down", "--volumes")

    contract = run("--file", fixture / "berth.toml", "bench", fixture / "disappearance.toml",
                   "--runs", "1")
    assert contract["passed"] and contract["workload"] != first["workload"]
    assert contract["metrics"]["step_6_converge_ms"]["samples"] == 1
    pair = lab / "trusted"
    pair.mkdir()
    for name in ["freenet", "fdev"]:
        (pair / name).symlink_to(shutil.which(name))
    mixed = run("compat", "--runtime-bin", "missing", "--runtime-bin", pair, "--nodes", "3", fail=True)
    assert [cell["passed"] for cell in mixed["cells"]] == [False, True], mixed
    assert mixed["cells"][1]["versions"] == contract["versions"]
    print("contract propagation and mixed runtime matrix verified")


    interrupted = interrupt("bench", "--runs", "2")
    assert len(interrupted["samples"]) == 1 and "interrupted" in interrupted["errors"][0]
    matrix = interrupt("compat", "--nodes", "3,5")
    cell, = matrix["cells"]
    assert not cell["passed"] and "interrupted" in cell["error"] and cell["duration_ms"] is not None
    print("parent-only termination, partial reports and trial cleanup verified")
