"""Real labs only. Linux PTY, cancellation, project selection and optional sampling."""
import contextlib
import json
import os
from pathlib import Path
import pty
import select
import signal
import socket
import statistics
import subprocess as sp
import sys
import tempfile
import termios
import time

cli = Path(os.environ.get("BERTH_BIN", "target/release/berth")).resolve()
now = time.monotonic


def run(root, *args):
    return sp.check_output([cli, *args], cwd=root, text=True, timeout=80)


@contextlib.contextmanager
def lab(base, name):
    root = base / name
    root.mkdir()
    run(root, "init", "--nodes", "3", "--name", "harbor")
    try:
        run(root, "up")
        yield root
    finally:
        run(root, "down", "--volumes")
        assert not (root / ".berth/control").exists()


class Viewer:
    def __init__(self, root):
        self.fd, self.slave = pty.openpty()
        termios.tcsetwinsize(self.slave, (36, 120))
        self.original = termios.tcgetattr(self.slave)
        self.start = now()
        self.child = sp.Popen([cli, "top", "--ascii"], cwd=root, stdin=self.slave,
                              stdout=self.slave, stderr=self.slave, start_new_session=True)

    def read(self, needle, seconds=8):
        data = b""
        end = now() + seconds
        while needle not in data:
            assert now() < end, needle
            if select.select([self.fd], [], [], .05)[0]:
                data += os.read(self.fd, 65536)
        return (now() - self.start) * 1000

    def finish(self, key):
        if isinstance(key, bytes):
            os.write(self.fd, key)
        else:
            self.child.send_signal(key)
        assert self.child.wait(4) == 0
        assert self.original == termios.tcgetattr(self.slave)
        self.read(b"\x1b[?1049l")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.child.poll() is None:
            self.child.terminate()
            self.child.wait(5)
        os.close(self.fd)
        os.close(self.slave)


def measure(root, view=None):
    owner = json.loads(run(root, "ps", "--json"))["supervisor_pid"]
    children = Path(f"/proc/{owner}/task/{owner}/children")
    fixed = [owner, *map(int, children.read_text().split())]
    assert len(fixed) == 4
    if view:
        fixed.append(view.child.pid)

    def ticks():
        # Include reaped diagnostics via cutime and cstime.
        return sum(sum(map(int, Path(f"/proc/{p}/stat").read_text().split()[13:17])) for p in fixed)

    start = now()
    before = ticks()
    memory, counts, viewer = [], [], []
    while now() - start < 60:
        if view:
            while select.select([view.fd], [], [], 0)[0]:
                os.read(view.fd, 65536)
        counts.append(len(children.read_text().split()) + 1 + bool(view))
        rss = [int(Path(f"/proc/{p}/statm").read_text().split()[1]) * os.sysconf("SC_PAGE_SIZE") / 2**20 for p in fixed]
        memory.append(sum(rss))
        if view:
            viewer.append(rss[-1])
        time.sleep(.1)
    cpu = (ticks() - before) * 100 / os.sysconf("SC_CLK_TCK") / (now() - start)
    print("viewer", bool(view), "CPU % one core", round(cpu, 2), flush=True)
    for label, values in [("RSS MiB", memory), ("processes", counts), ("viewer MiB", viewer)]:
        if values:
            print(label, min(values), statistics.median(values), max(values), flush=True)


def sample(root):
    snap = json.loads(run(root, "top", "--json"))
    assert snap["state"] == "running" and snap["connected"]
    assert len(snap["nodes"]) == 3 and all(n["responsive"] for n in snap["nodes"])
    return snap


def exercise(root, base):
    samples = [sample(root) for _ in range(7)]
    print("sample ms", [s["duration_ms"] for s in samples], flush=True)
    first = samples[0]
    if "--measure" in sys.argv:
        measure(root)
    with Viewer(root) as view:
        print("first frame ms", view.read(b"Sampling"), flush=True)
        print("complete ms", view.read(b"node-3"), flush=True)
        if "--measure" in sys.argv:
            measure(root, view)
        run(root, "stop")
        view.read(b"stopped")
        assert json.loads(run(root, "top", "--json"))["state"] == "stopped"
        run(root, "start")
        view.read(b"running")
        view.finish(b"q")
    assert sample(root)["generation"] != first["generation"]
    for key in (b"\x03", signal.SIGTERM):
        with Viewer(root) as view:
            view.read(b"node-3")
            termios.tcsetwinsize(view.slave, (10, 40))
            view.child.send_signal(signal.SIGWINCH)
            view.read(b"Resize")
            view.finish(key)
        sample(root)

    with lab(base, "second") as other:
        second = sample(other)
        # Insert a distinctive, structured local event only in the other lab.
        builds = other / ".berth/builds"
        builds.mkdir(exist_ok=True)
        (builds / "activity-v1").write_text('{"dropped":7823,"attempts":[]}')
        assert sample(other)["dropped_events"] == 7823
        raw = run(other, "--file", root / "berth.toml", "top", "--json")
        selected = json.loads(raw)
        assert selected["project_id"] == first["project_id"] and not selected["dropped_events"]
        assert second["generation"] not in raw and second["project_id"] not in raw
        assert all(n["peer_id"] not in raw for n in second["nodes"])
    sample(root)
    # Exercise the tail limit with a separate, synthetic rotated log. The
    # network and IPC are real. None of the node's own log files are edited.
    burst = root / ".berth/nodes/node-1/log/freenet.2999-observer-test"
    with burst.open("xb") as stream:
        stream.write(b"X" * (8 * 1024 * 1024))
        stream.write(b"\n2026-12-26T11:01:04Z WARN \x1b]52;c;CANARY\x07\xff\n")
    try:
        snap = sample(root)
        assert snap["skipped_bytes"] > 8_000_000
        assert "CANARY" not in json.dumps(snap)
        assert "CANARY" not in run(root, "top", "--once")
        print("8 MiB log sample ms", snap["duration_ms"], flush=True)
    finally:
        burst.unlink()

    # Hold a connection open before a request, forcing the supervisor to wait.
    with socket.socket(socket.AF_UNIX) as stall:
        stall.connect(str(root / ".berth/control"))
        with Viewer(root) as view:
            view.read(b"Sampling")
            time.sleep(.2)
            start = now()
            os.write(view.fd, b"?")
            view.read(b"keys")
            print("stalled help ms", (now()-start)*1000, flush=True)
            view.finish(b"q")
    sample(root)
    print("PTY restored, lab recovered, independent projects verified")


def interrupt(*_):
    raise KeyboardInterrupt


signal.signal(signal.SIGTERM, interrupt)
with tempfile.TemporaryDirectory(prefix="top-") as directory:
    base = Path(directory)
    with lab(base, "first") as root:
        exercise(root, base)
