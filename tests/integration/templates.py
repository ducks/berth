"""Drive the guided terminal and run each generated project on real peers."""
import json
import os
from pathlib import Path
import pty
import subprocess
import tempfile

cli = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()


def run(cwd, *args):
    result = subprocess.run([cli, *args, "--json"], cwd=cwd, env=env, text=True,
                            capture_output=True, timeout=360, stdin=subprocess.DEVNULL)
    assert result.returncode == 0, (args, result.stdout, result.stderr[-1500:])
    return json.loads(result.stdout)


def guided(work, confirmed):
    master, slave = pty.openpty()
    try:
        with subprocess.Popen([cli, "new"], cwd=work, env=env, stdin=slave, stderr=slave,
                              stdout=subprocess.PIPE, text=True) as proc:
            try:
                os.write(master, b"unknown\nnetwork\nLab One\n99\n3\n" + (b"yes\n" if confirmed else b"\n"))
                output, _ = proc.communicate(timeout=10)
                assert (proc.returncode == 0) == confirmed, output
            finally:
                if proc.poll() is None:
                    proc.kill()
        assert (work / "Lab One").exists() == confirmed
    finally:
        os.close(master)
        os.close(slave)


with tempfile.TemporaryDirectory(prefix="berth-templates-") as tmp:
    root = Path(tmp)
    env = dict(os.environ, XDG_STATE_HOME=str(root / "approvals"))
    guided(root, False)
    guided(root, True)
    for starter in ("network", "recovery", "counter", "guestbook"):
        project = root / ("Lab One" if starter == "network" else starter)
        if starter != "network":
            run(root, "new", project, "--template", starter)
        assert not (project / ".berth").exists()
        assert run(project, "doctor", "--template", starter)["ready"]
        try:
            if starter == "recovery":
                assert run(project, "test", "recovery.toml")["passed"]
                continue
            if starter == "network":
                assert run(project, "config")["network"]["nodes"] == 3
                assert run(project, "up")["status"] == "running"
                subprocess.run([cli, "exec", "--", "fdev", "query"], env=env, cwd=project,
                               timeout=20, check=True, capture_output=True)
                continue
            run(project, "trust")
            if starter == "counter":
                run(project, "build")
                assert run(project, "test", "disappearance.toml")["passed"]
            run(project, "up")
            app, = run(project, "apps")["applications"]
            assert app["independent_read"] and app["reader"] == "node-3"
            assert app["built"] == app["deployed"] and app["key"]
            if starter == "guestbook":
                subprocess.run([cli, "open", "--print-url"], env=env, cwd=project,
                               timeout=25, capture_output=True, check=True)
                assert run(project, "apps")["applications"][0]["listener"]
        finally:
            run(project, "down", "--volumes")
        print(starter, "published and independently checked", flush=True)
print("All four starters and terminal confirmation verified")
