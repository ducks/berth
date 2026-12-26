"""Failure injection using real nodes and deliberately failing adapter programs."""

import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from real import CLI, Project, children, run, wait_for


def stub(directory, name, version, body):
    file = directory / name
    file.write_text(
        f'#!{shutil.which("sh")}\nif [ "$1" = --version ]; then echo "{version}"; exit; fi\n{body}\n'
    )
    file.chmod(0o700)


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    project = Project(root, 2)
    d = project.dir
    env = dict(os.environ, PATH=f"{root}:{os.environ['PATH']}")
    control = d / ".berth/control"
    try:
        stub(root, "freenet", "Freenet version: 1.0.0", "exit 42")
        project.cmd("up", "--timeout", "5s", success=False, env=env)
        assert not control.exists()
        # Emulate one bind failure, then delegate the retry to the real binary.
        stub(
            root,
            "freenet",
            "Freenet version: 1.0.0",
            f'if [ ! -f "{root}/seen" ]; then : >"{root}/seen"; echo "Address already in use" >&2; exit 1; fi\nexec "{shutil.which("freenet")}" "$@"',
        )
        project.cmd("up", "--timeout", "12s", env=env)
        assert (root / "seen").exists()
        project.cmd("down", "--volumes")
        (root / "freenet").unlink()
        stub(root, "fdev", "Freenet Development Tool 0.3.344", "exit 1")
        project.cmd("up", "--timeout", "1s", success=False, env=env)
        assert not control.exists()
        with subprocess.Popen(
            [CLI, "up"], cwd=d, env=env, stderr=subprocess.DEVNULL
        ) as p:
            wait_for(control.exists)
            project.cmd("up", success=False)
            p.terminate()
            p.wait(timeout=5)
        wait_for(lambda: not control.exists())
        (root / "fdev").unlink()
        project.healthy("up")
        # A supervisor crash destroys the PID namespace. Never signal a metadata PID.
        pid = project.pid
        nodes = children(pid)
        fd = os.pidfd_open(pid)
        try:
            import signal

            assert Path(f"/proc/{pid}/cwd").resolve() == d
            assert Path(f"/proc/{pid}/exe").resolve() == CLI.resolve()
            signal.pidfd_send_signal(fd, signal.SIGKILL)
        finally:
            os.close(fd)
        wait_for(lambda: all(not Path(f"/proc/{n}").exists() for n in nodes))
        assert project.status("ps")["status"] == "stopped"
        project.healthy("up")
        with subprocess.Popen([CLI, "stop"], cwd=d) as p:
            time.sleep(0.55)
            if p.poll() is None:
                p.terminate()
            p.wait(timeout=5)
        wait_for(lambda: not control.exists())
        project.cmd("stop")
        project.cmd("down", "--volumes")
        manifest = d / "berth.toml"
        manifest.write_text(
            manifest.read_text().replace("persistent = true", "persistent = false")
        )
        project.healthy("up")
        project.stop("down")
        assert not (d / ".berth/nodes").exists()
    finally:
        run(d, CLI, "down", "--volumes")
print(
    "failed spawn, deadline, interrupted startup/shutdown, crash recovery and ephemeral cleanup passed"
)
