"""Mandatory real Linux integration tests. No fallback or skipped dependencies."""

import concurrent.futures
import json
import os
import shutil
import signal
import socket
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CLI = Path(os.environ.get("BERTH_BIN", ROOT / "target/debug/berth")).resolve()
WASM = ROOT / "tests/contract/target/wasm32-unknown-unknown/release/berth_counter.wasm"


def run(cwd, *args, timeout=50, success=True, env=None):
    p = subprocess.run(
        args,
        check=False,
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=timeout,
        env=env,
    )
    assert (p.returncode == 0) == success, (args, p.returncode, p.stdout, p.stderr)
    return p.stdout


def wait_for(test, seconds=12):
    end = time.monotonic() + seconds
    while not test():
        if time.monotonic() > end:
            raise AssertionError("deadline waiting for " + str(test))
        time.sleep(0.15)


def children(pid):
    return Path(f"/proc/{pid}/task/{pid}/children").read_text().split()


class Project:
    def __init__(self, root, count):
        self.dir = root / str(count)
        self.dir.mkdir()
        self.count = count
        self.cmd("init", "--nodes", str(count), "--name", "identical")
        self.cmd("doctor")

    def cmd(self, *args, **options):
        return run(self.dir, CLI, *args, **options)

    def status(self, *args):
        return json.loads(self.cmd(*args, "--json"))

    def healthy(self, *args):
        start = time.monotonic()
        s = self.status(*args)
        assert s["status"] == "running" and len(s["nodes"]) == self.count, s
        assert all(n["peers"] for n in s["nodes"])
        self.pid = s["supervisor_pid"]
        assert len(children(self.pid)) == self.count
        print(
            self.count, args, round(time.monotonic() - start, 3), "seconds", flush=True
        )
        return s

    def inside(self, *args):
        return run(
            self.dir,
            "nsenter",
            "--preserve-credentials",
            "-t",
            str(self.pid),
            "-U",
            "-n",
            *args,
            env={"PATH": os.environ["PATH"], "HOME": str(self.dir)},
        )

    def execute(self, port, *args):
        return self.inside(
            "fdev", "-p", str(port), "network", "execute", *args, "--timeout", "12"
        )

    def contract(self):
        (self.dir / "initial").write_bytes(b"A")
        (self.dir / "next").write_bytes(b"B")
        result = self.inside(
            "fdev",
            "-p",
            "7502",
            "network",
            "execute",
            "put",
            "--code",
            WASM,
            "--timeout",
            "12",
            "contract",
            "--state",
            "initial",
        )
        key = next(
            s.split()[2]
            for s in result.splitlines()
            if s.startswith("Publishing contract ")
        )
        self.execute(7503, "get", key, "-o", "observed")
        assert (self.dir / "observed").read_bytes() == b"A"
        self.execute(7502, "update", key, "next", "--as-state")

        def updated():
            self.execute(7501, "get", key, "-o", "updated")
            return (self.dir / "updated").read_bytes() == b"B"

        wait_for(updated)
        print("cross-peer PUT, GET, UPDATE, GET verified", key, flush=True)
        return key

    def measure(self):
        procs = [Path("/proc") / p for p in children(self.pid)]

        def ticks():
            return sum(
                sum(map(int, (p / "stat").read_text().split()[13:15])) for p in procs
            )

        before = ticks()
        time.sleep(2)
        cpu = (ticks() - before) / os.sysconf("SC_CLK_TCK") / 2 * 100
        rss = sum(
            int((p / "statm").read_text().split()[1]) for p in procs
        ) * os.sysconf("SC_PAGE_SIZE")
        size = sum(
            p.stat().st_blocks * 512
            for p in (self.dir / ".berth").rglob("*")
            if p.is_file()
        )
        print(
            self.count,
            "RSS bytes",
            rss,
            "CPU % of one core",
            cpu,
            "allocated bytes",
            size,
            flush=True,
        )

    def stop(self, *args):
        pids = [self.pid, *children(self.pid)]
        start = time.monotonic()
        self.cmd(*args)
        wait_for(lambda: all(not Path(f"/proc/{p}").exists() for p in pids))
        print(
            self.count, args, round(time.monotonic() - start, 3), "seconds", flush=True
        )


def suite(root):
    home = root / "unrelated"
    config = home / ".config/freenet"
    config.mkdir(parents=True)
    fixture = (ROOT / "tests/fixtures/gateways.toml").read_bytes()
    (config / "gateways.toml").write_bytes(fixture)
    key_file = config / "gateway.pub"
    key_file.write_bytes((ROOT / "tests/fixtures/gateway.pub").read_bytes())
    fixture = fixture.replace(b"gateway.pub", bytes(key_file))
    settings = 'mode = "network"\nws-api-port = 32345\n'
    (config / "config.toml").write_text(settings)
    os.environ.update(
        HOME=str(home),
        XDG_CONFIG_HOME=str(home / ".config"),
        CONFIG_DIR=str(config),
        WS_API_PORT="32345",
        FREENET_CONFIG_DIR=str(config),
    )
    a, b = Project(root, 3), Project(root, 5)
    # A host loopback service must see no packets from either project.
    sentinel = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sentinel.bind(("127.0.0.1", 0))
    sentinel.settimeout(0.2)
    fixture = fixture.replace(b"32345", str(sentinel.getsockname()[1]).encode())
    (config / "gateways.toml").write_bytes(fixture)
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        first, second = list(pool.map(lambda p: p.healthy("up"), (a, b)))
    assert a.healthy("up")["supervisor_pid"] == first["supervisor_pid"]
    assert b.healthy("ps")["supervisor_pid"] == second["supervisor_pid"]
    assert len({os.readlink(f"/proc/{p}/ns/net") for p in [a.pid, b.pid, "self"]}) == 3
    for project in [a, b]:
        assert [
            i["ifname"] for i in json.loads(project.inside("ip", "-j", "link"))
        ] == ["lo"]
        assert not project.inside("ip", "route").strip()
        for pid in children(project.pid):
            variables = Path(f"/proc/{pid}/environ").read_bytes()
            assert bytes(home) not in variables and bytes(project.dir) in variables
        project.measure()
    assert (
        f"127.0.0.1:{sentinel.getsockname()[1]}".encode()
        not in (a.dir / ".berth/nodes/node-1/config/config.toml").read_bytes()
    )
    try:
        sentinel.recv(1)
        raise AssertionError("unexpected host UDP traffic")
    except TimeoutError:
        pass
    finally:
        sentinel.close()
    assert (config / "gateways.toml").read_bytes() == fixture
    assert (config / "config.toml").read_text() == settings
    assert key_file.read_bytes() == (ROOT / "tests/fixtures/gateway.pub").read_bytes()
    assert not list(home.rglob("transport_keypair"))
    assert "node-2 |" in b.cmd("logs", "--tail", "2", "--node", "node-2")
    key = a.contract()
    identity = a.dir / ".berth/nodes/node-1/data/secrets/transport_keypair"
    before = identity.read_bytes()
    a.stop("stop")
    assert a.status("ps")["status"] == "stopped"
    a.healthy("start")
    assert before == identity.read_bytes()
    a.execute(7502, "get", key, "-o", "restored")
    assert (a.dir / "restored").read_bytes() == b"B"
    a.stop("down")
    a.cmd("down")
    assert identity.exists()
    a.cmd("down", "--volumes")
    assert not identity.exists()
    b.healthy("ps")
    b.healthy("restart")
    # Pin a live test child by pidfd, then verify parent and cwd before signalling.
    victim = next(
        p for p in children(b.pid) if Path(f"/proc/{p}/cwd").resolve().name == "node-2"
    )
    fd = os.pidfd_open(int(victim))
    try:
        assert victim in children(b.pid)
        assert Path(f"/proc/{victim}/cwd").resolve() == b.dir / ".berth/nodes/node-2"
        signal.pidfd_send_signal(fd, signal.SIGKILL)
    finally:
        os.close(fd)
    assert b.status("ps")["status"] == "degraded"
    b.healthy("restart", "--node", "node-2")
    b.stop("down", "--volumes")
    b.cmd("down", "--volumes")
    assert not (b.dir / ".berth/nodes").exists()


if __name__ == "__main__":
    for program in ["freenet", "fdev", "setsid", "unshare", "nsenter", "ip"]:
        if not shutil.which(program):
            raise SystemExit(f"missing {program}, use nix develop")
    assert WASM.is_file()
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        try:
            suite(root)
        finally:
            for path in root.glob("*/berth.toml"):
                run(path.parent, CLI, "down", "--volumes")
    print("real Freenet scenarios A-H passed")
