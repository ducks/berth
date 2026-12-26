"""Real developer access and demonstration. Requires the pinned Linux runtime."""

import concurrent.futures
import http.client
import json
import os
import select
import signal
import socket
import subprocess
import sys
import tempfile
from pathlib import Path

from real import CLI, ROOT, Project, run, wait_for


def start(p, *args):
    proc = subprocess.Popen([CLI, *args], cwd=p.dir, stdout=subprocess.PIPE, text=True)
    processes.append(proc)
    assert select.select([proc.stdout], [], [], 10)[0], args
    line = proc.stdout.readline().strip()
    assert line, args
    return proc, line


def fetch(port):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=3)
    try:
        conn.request("GET", "/")
        return conn.getresponse().read()
    finally:
        conn.close()


def closed(port):
    with socket.socket() as sock:
        sock.settimeout(1)
        return sock.connect_ex(("127.0.0.1", port)) != 0


def execution(p):
    args = ["two words", "$(touch unsafe)", ";", "", "--json", "a'b", "*"]
    code = """import sys, json, os
print(json.dumps([sys.argv[1:], os.getcwd(), dict(os.environ)]))
print(input(), file=sys.stderr)
sys.exit(37)
"""
    sub = p.dir / "sub"
    sub.mkdir()
    result = subprocess.run(
        [CLI, "exec", "--node", "node-2", "--", sys.executable, "-c", code, *args],
        cwd=sub,
        check=False,
        env=dict(os.environ, FREENET_NODE_URL="invalid", PRIVATE_TOKEN="canary"),
        capture_output=True,
        input="stream",
        text=True,
        timeout=5,
    )
    assert result.returncode == 37 and result.stderr == "stream\n", result
    argv, cwd, env = json.loads(result.stdout)
    assert cwd == str(sub) and args == argv
    assert env["BERTH_NODE"] == "node-2" and env["WS_API_PORT"] == "7502"
    assert env["BERTH_PROJECT_ROOT"] == str(p.dir)
    assert "PRIVATE_TOKEN" not in env and "FREENET_NODE_URL" not in env
    p.cmd("exec", "--", "missing-berth-test-program", success=False)
    p.cmd("exec", "--node", "node-9", "--", "touch", "unsafe", success=False)
    control = p.dir / ".berth/control"
    moved = control.with_suffix(".saved")
    control.rename(moved)
    try:
        p.cmd("exec", "--", "touch", "unsafe", success=False)
    finally:
        moved.rename(control)
    lease = p.dir / ".berth/lease"
    lease.rename(lease.with_suffix(".saved"))
    control.rename(moved)
    try:
        p.cmd("down", "--volumes", success=False)
        p.cmd("exec", "--", "touch", "unsafe", success=False)
        assert lease.parent.joinpath("nodes").is_dir()
    finally:
        moved.rename(control)
        lease.with_suffix(".saved").replace(lease)
    assert not list(p.dir.rglob("unsafe"))
    child, _ = start(p, "exec", "--", "sh", "-c", "echo ok && exec sleep 20")
    child.send_signal(signal.SIGINT)
    assert child.wait(timeout=5) == 130
    # Orphan a short-lived grandchild. Namespace PID 1 must reap it.
    orphan = p.cmd(
        "exec", "--", "sh", "-c", "sleep 0.2 </dev/null >/dev/null 2>&1 & echo $!"
    ).strip()
    assert orphan.isdigit()
    wait_for(
        lambda: (
            p.cmd(
                "exec",
                "--",
                "sh",
                "-c",
                'if test ! -e "/proc/$1"; then echo gone; fi',
                "check",
                orphan,
            ).strip()
            == "gone"
        )
    )
    assert not p.cmd("exec", "--", "ip", "route").strip()
    assert p.cmd("exec", "--", "readlink", "/proc/self/ns/net").strip() == os.readlink(
        f"/proc/{p.pid}/ns/net"
    )
    assert p.cmd("exec", "--", "readlink", "/proc/self/ns/pid").strip() == os.readlink(
        f"/proc/{p.pid}/ns/pid"
    )


def forwarding(p, other):
    # Do not connect to any existing host service. Choose an unused app port.
    for candidate in range(8080, 8900):
        with socket.socket() as check:
            try:
                check.bind(("127.0.0.1", candidate))
            except OSError:
                continue
            app_port = str(candidate)
            break
    else:
        raise AssertionError("no available development port")
    for port in ["7501", app_port]:
        p.cmd("forward", "--port", port, success=False)

    def service(project, label):
        return start(
            project,
            "exec",
            "--",
            sys.executable,
            Path(__file__).with_name("http_fixture.py").resolve(),
            label,
            app_port,
        )[0]

    with socket.socket() as reserved:
        reserved.bind(("127.0.0.1", 0))
        num = reserved.getsockname()[1]
        web = service(p, "one")
        if other:
            service(other, "two")
        assert closed(int(app_port))
        p.cmd("forward", "--port", app_port, "--local-port", str(num), success=False)
    assert closed(num)

    def relay(*args):
        proc, line = start(
            p, "forward", "--node", "node-2", "--port", app_port, "--json", *args
        )
        return proc, json.loads(line)["local_port"]

    proc, port = relay("--local-port", str(num))
    assert port == num
    assert any(
        row.split()[1] == f"0100007F:{port:04X}" and row.split()[3] == "0A"
        for row in Path("/proc/net/tcp").read_text().splitlines()[1:]
    )
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        assert list(pool.map(fetch, [port] * 4)) == [b"one"] * 4
    with socket.create_connection(("127.0.0.1", port), timeout=3) as ws:
        ws.sendall(
            b"GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        )
        data = ws.makefile("rb").read()
        assert b"101 Switching" in data and data.endswith(b"\x81\x02OK")
    proc2, port2 = relay()
    assert len(p.status("forward", "--list")) == 2
    assert len(p.status("inspect")["runtime"]["forwards"]) == 2
    assert not p.cmd("exec", "--", "ip", "route").strip()
    if other:
        assert not other.status("forward", "--list")
        other.cmd("forward", "--stop", str(port), success=False)
    proc.send_signal(signal.SIGINT)
    proc.wait(timeout=5)
    assert closed(port)
    p.cmd("forward", "--stop", str(port2))
    assert proc2.wait(timeout=5) == 0 and closed(port2)
    last, final_port = relay()
    assert fetch(final_port) == b"one"
    print("Loopback HTTP, WebSocket upgrade/frame and forwarding lifecycle verified")
    p.stop("down", "--volumes")
    assert last.wait(timeout=5) == 0 and closed(final_port)
    assert web.wait(timeout=5) != 0


def workflow(root, demo):
    p = Project(root, 5)
    (p.dir / "berth.toml").write_bytes(
        (ROOT / "examples/developer-workflow/berth.toml").read_bytes()
    )
    p.cmd("validate")
    assert p.status("doctor")["ready"]
    p.healthy("up")
    for cmd in [
        ("ps",),
        ("inspect",),
        ("peers",),
        ("topology", "--format", "mermaid"),
        ("exec", "--", "fdev", "query"),
    ]:
        print("berth", *cmd)
        print(p.cmd(*cmd))
    assert p.status("topology")["network"]["connected"]
    assert "graph berth" in p.cmd("topology", "--format", "dot")
    assert len(p.status("inspect", "--node", "node-2")["nodes"]) == 1
    assert "127.0.0.1:31003" in p.cmd(
        "exec", "--node", "node-3", "--", "fdev", "network", "diagnostics"
    )
    other = None
    if not demo:
        other = Project(root, 3)
        other.healthy("up")
        execution(p)
    p.contract()
    p.healthy("restart", "--node", "node-2")
    forwarding(p, other)
    p.cmd("exec", "--", "touch", "unsafe", success=False)
    assert not (p.dir / "unsafe").exists()
    if other:
        other.healthy("ps")
        other.stop("down", "--volumes")


processes = []
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    try:
        workflow(root, "--demo" in sys.argv)
    finally:
        for proc in processes:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=3)
        for manifest in root.glob("*/berth.toml"):
            run(manifest.parent, CLI, "down", "--volumes")
print("Real developer workflow passed and temporary networks removed")
