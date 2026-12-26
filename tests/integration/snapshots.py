"""Cold restore, failed reproduction and real cross-peer state after relocation."""
from pathlib import Path
import json
import os
import shutil
import subprocess
import tempfile

root = Path(__file__).resolve().parents[2]
cli = Path(os.getenv("BERTH_BIN", root / "target/release/berth")).resolve()
fixture = root / "tests/contract"


def run(directory, *args, fail=False):
    result = subprocess.run([cli, *args, "--json"], cwd=directory, capture_output=True,
                            timeout=180, text=True)
    assert bool(result.returncode) == fail, (args, result.stdout, result.stderr)
    return json.loads(result.stdout) if result.stdout else None


def identity(base, i):
    return (base / f"node-{i}/data/secrets/transport_keypair").read_bytes()


def read_counter(lab, key):
    subprocess.run([cli, "exec", "--node", "node-3", "--", "fdev", "network", "execute",
                    "get", key, "-o", "result", "--timeout", "12"], cwd=lab,
                   timeout=25, check=True, capture_output=True)
    assert (lab / "result").read_bytes() == b"B"


with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    project = work / "original"
    project.mkdir()
    run(project, "init", "--name", "original", "--nodes", "3")
    wasm = project / "example.wasm"
    shutil.copyfile(fixture / "target/wasm32-unknown-unknown/release/berth_counter.wasm", wasm)
    plan = project / "case.toml"
    plan.write_text((fixture / "disappearance.toml").read_text().replace(
        "target/wasm32-unknown-unknown/release/berth_counter.wasm", wasm.name))
    bundle = work / "bundle"
    result = run(project, "test", plan, "--bundle", bundle)
    assert result["passed"]
    key = result["steps"][1]["detail"].split()[-1]
    wrong = work / "wrong"
    plan.write_text(plan.read_text().replace('expected_hex = "41"', 'expected_hex = "ff"', 1)
                    .replace("nodes = [1, 3]", "nodes = [2]", 1)
                    .replace("schema_version = 1", "schema_version = 1\ntimeout_seconds = 4"))
    failed = run(project, "test", plan, "--bundle", wrong, fail=True)
    assert "state mismatch" in failed["steps"][2]["detail"], failed
    shutil.rmtree(project)
    assert run(work, "verify", wrong)["scenario_passed"] is False
    assert json.loads((wrong / "report.json").read_text()) == failed
    repeated = run(work, "replay", wrong, fail=True)
    assert "state mismatch" in repeated["steps"][2]["detail"], repeated
    assert run(work, "replay", bundle)["passed"]
    print("original project removed, both outcomes reproduced", flush=True)

    lab, other = work / "lab", work / "other"
    cold = work / "cold"
    for path in [lab, other]:
        path.mkdir()
        run(path, "init", "--nodes", "3")
    try:
        run(lab, "restore", bundle)
        assert run(lab, "ps")["status"] == "stopped"
        assert run(lab, "up")["status"] == "running"
        read_counter(lab, key)
        run(lab, "snapshot", cold, fail=True)
        assert not cold.exists()
        run(lab, "stop")
        summary = run(lab, "snapshot", cold)
        run(lab, "snapshot", cold, fail=True)
        run(lab, "restore", cold, fail=True)
        assert summary == run(work, "verify", cold)
        assert not (cold / "nodes/node-1/config").exists()
        assert not (cold / "nodes/node-1/log").exists()
        run(lab, "down", "--volumes")
        moved = work / "moved"
        cold.rename(moved)
        run(other, "restore", moved)
        for i in [1, 2, 3]:
            assert identity(other / ".berth/nodes", i) == identity(bundle / "nodes", i)
        assert run(other, "up")["status"] == "running"
        read_counter(other, key)
        assert run(work, "verify", moved) == summary
        print("three identities, relocated snapshot and updated contract state verified", flush=True)
        (moved / "nodes/node-1/data/db/db").write_bytes(b"broken")
        run(lab, "restore", moved, fail=True)
        assert not (lab / ".berth/nodes").exists()
        assert run(other, "ps")["status"] == "running"
    finally:
        for path in (lab, other):
            run(path, "down", "--volumes")
