"""Controller and single-use SSH entry point for the Placeville exercise."""

import argparse
import asyncio as aio
import fcntl
import hashlib
import json
import os
import re
import secrets
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

PROTOCOL = 1
ALIAS = r"[a-z][a-z0-9-]{0,47}"
SSH = [
    "ssh",
    "-T",
    "-oBatchMode=yes",
    "-oStrictHostKeyChecking=yes",
    "-oUpdateHostKeys=no",
    "-oClearAllForwardings=yes",
    "-oForwardAgent=no",
    "-oForwardX11=no",
    "-oControlMaster=no",
    "-oControlPath=none",
    "-oConnectTimeout=6",
    "-oServerAliveInterval=3",
    "-oServerAliveCountMax=2",
]


class Failure(Exception):
    pass


def check(condition, reason):
    if not condition:
        raise Failure(reason)


def number(x, low, high):
    return type(x) is int and low <= x <= high


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(data):
    return json.dumps(data, separators=(",", ":")).encode() + b"\n"


def inventory(data):
    check(
        set(data) == {"schema_version", "hosts", "timeout_seconds", "delay_ms", "partition_ms"}
        and number(data["schema_version"], 1, 1)
        and number(data["timeout_seconds"], 30, 600)
        and number(data["delay_ms"], 0, 250)
        and number(data["partition_ms"], 0, 10000)
        and isinstance(data["hosts"], list)
        and len(data["hosts"]) == 2,
        "invalid inventory",
    )
    placement = {}
    aliases = set()
    for host in data["hosts"]:
        check(
            set(host) == {"alias", "nodes", "max_nodes", "scratch_mib"}
            and re.fullmatch(ALIAS, host["alias"])
            and host["alias"] not in aliases,
            "invalid SSH alias",
        )
        aliases.add(host["alias"])
        nodes = host["nodes"]
        check(
            isinstance(nodes, list)
            and number(host["max_nodes"], 1, 3)
            and 1 <= len(nodes) <= host["max_nodes"]
            and number(host["scratch_mib"], 128 * len(nodes), 65536),
            "invalid host budget",
        )
        for n in nodes:
            check(number(n, 1, 4) and n not in placement, "duplicate or invalid peer")
            placement[n] = host["alias"]
    check(
        set(placement) == {1, 2, 3, 4}
        and placement[2] != placement[3]
        and placement[4] != placement[3],
        "need gateway 1, publisher 2, remote replica 3 and fresh reader 4 opposite replica",
    )
    return placement


def states(bulletin):
    logical = bulletin["id"]
    return {
        r: encode(
            [
                {
                    "id": digest(logical.encode())[:32],
                    "name": "Placeville",
                    "message": f"{logical} {r} {bulletin[r]}",
                }
            ]
        ).rstrip(b"\n")
        for r in ("A", "B")
    }


def topology(observations, expected, retired=None):
    by_port = {o["port"]: o for o in observations}
    if set(by_port) != {31000 + i for i in expected} or any(not o["id"] for o in observations):
        return None
    if len({o["id"] for o in observations}) != len(expected):
        return None
    edges = []
    seen = {31001}
    for port, o in sorted(by_port.items()):
        for peer, identity in o["peers"].items():
            q = int(peer)
            if q == 31002 and retired and identity == retired:
                continue
            if q not in by_port or port == q or by_port[q]["id"] != identity:
                return None
            if port < q and by_port[q]["peers"].get(str(port)) == o["id"]:
                edges.append([port - 31000, q - 31000])
    for _ in expected:
        for a, b in edges:
            if 31000 + a in seen or 31000 + b in seen:
                seen.update((31000 + a, 31000 + b))
    return edges if seen == set(by_port) else None


def private(path):
    st = path.lstat()
    check(
        not path.is_symlink()
        and path.is_dir()
        and st.st_uid == os.getuid()
        and not st.st_mode & 0o077,
        "unsafe ownership",
    )


def verify_tools():
    for name, pin in PINS.items():
        binary = shutil.which(name)
        check(binary, "missing runtime")
        with open(binary, "rb") as f:
            check(hashlib.file_digest(f, "sha256").hexdigest() == pin, "runtime mismatch")
    with tempfile.TemporaryDirectory() as tmp:
        result = subprocess.run(
            [CLI, "doctor", "--json"],
            cwd=tmp,
            env={"HOME": tmp, "PATH": os.environ["PATH"]},
            capture_output=True,
            check=False,
            timeout=18,
        )
        check(
            result.returncode == 0 and json.loads(result.stdout)["ready"], "isolation unavailable"
        )


def worker():
    # One fixed SSH command. All variables arrive on stdin.
    req = json.loads(sys.stdin.buffer.readline(16384))
    check(req["protocol"] == PROTOCOL and req["version"] == VERSION, "worker mismatch")
    token = req["token"]
    check(re.fullmatch("[0-9a-f]{48}", token), "bad token")
    root = Path.home() / ".berth-lighthouse"
    directory = root / token
    op = req["op"]
    if op in ("probe", "open"):
        placement = inventory(req["inventory"])
        nodes = [n for n, a in placement.items() if a == req["alias"]]
        check(nodes, "missing placement")
        host = next(h for h in req["inventory"]["hosts"] if h["alias"] == req["alias"])
        verify_tools()
        check(
            shutil.disk_usage(Path.home()).free >= host["scratch_mib"] << 20, "insufficient scratch"
        )
        if op == "probe":
            return {"boot": digest(Path("/proc/sys/kernel/random/boot_id").read_bytes())}
        # Never provision after the controller disconnected during doctor.
        print(json.dumps({"reply": "prepared"}), flush=True)
        check(
            select.select([sys.stdin], [], [], 10)[0]
            and sys.stdin.buffer.readline(64) == encode({"commit": True}),
            "start cancelled",
        )
        root.mkdir(exist_ok=True)
    elif op not in ("status", "down"):
        raise Failure("unknown operation")
    elif not root.exists():
        return "absent"
    private(root)
    guard = os.open(root, os.O_DIRECTORY)
    fcntl.flock(guard, fcntl.LOCK_EX)
    if op == "open":
        directory.mkdir()
        (directory / "owner").write_text(token)
        (directory / "placement").write_bytes(encode(nodes))
    elif not directory.exists():
        return "absent"
    private(directory)
    check((directory / "owner").read_text() == token, "ownership mismatch")
    lease = os.open(directory, os.O_DIRECTORY)
    try:
        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        if op == "down":
            (directory / "stop").touch()
        return "active"
    if op == "down":
        shutil.rmtree(directory)
        return "absent"
    if op == "status":
        return "stopped"
    # Keep the lease in unshare and PID 1. No PID lookup for reconciliation.
    os.set_inheritable(lease, True)
    os.chdir(directory)
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(directory),
        "TMPDIR": str(directory),
        "BERTH_BUDGET": str(host["scratch_mib"] << 20),
        "BERTH_LEASE": str(req["inventory"]["timeout_seconds"] + 20),
        "BERTH_PARENT_NET": os.readlink("/proc/self/ns/net"),
    }
    os.execvpe(
        "unshare",
        [
            "unshare",
            "--user",
            "--map-root-user",
            "--net",
            "--pid",
            "--fork",
            "--kill-child",
            "--mount-proc",
            CLI,
            "__island",
        ],
        env,
    )


async def connect(alias, request):
    proc = await aio.create_subprocess_exec(
        *SSH,
        "--",
        alias,
        "berth __lighthouse",
        stdin=aio.subprocess.PIPE,
        stdout=aio.subprocess.PIPE,
        stderr=aio.subprocess.DEVNULL,
        limit=1 << 20,
        env={
            k: os.environ[k] for k in ("PATH", "HOME", "SSH_AUTH_SOCK", "USER") if k in os.environ
        },
    )
    proc.stdin.write(encode(dict(request, alias=alias, version=VERSION, protocol=PROTOCOL)))
    return proc


async def close(proc):
    proc.stdin.close()
    try:
        await aio.wait_for(proc.wait(), 7)
    except TimeoutError:
        if proc.returncode is None:
            proc.kill()
        await proc.wait()


async def request(alias, **body):
    proc = await connect(alias, body)
    try:
        line = await aio.wait_for(proc.stdout.readline(), 25 if body["op"] == "probe" else 9)
        check(line, "SSH or worker unavailable")
        result = json.loads(line)
        if "error" in result:
            reason = result["error"]
            raise Failure(
                reason
                if reason
                in (
                    "worker mismatch",
                    "missing runtime",
                    "runtime mismatch",
                    "isolation unavailable",
                    "insufficient scratch",
                    "ownership mismatch",
                )
                else "worker refused"
            )
        return result["reply"]
    finally:
        await close(proc)


async def reconcile(receipt, op):
    async def one(alias):
        try:
            async with aio.timeout(30):
                while True:
                    status = await request(alias, op=op, token=receipt["token"])
                    check(status in ("absent", "active", "stopped"), "bad status")
                    if op == "status" or status != "active":
                        return status
                    await aio.sleep(0.4)
        except (Failure, OSError, ValueError, TimeoutError, KeyError):
            return "unknown"

    return dict(
        zip(
            receipt["aliases"], await aio.gather(*(one(a) for a in receipt["aliases"])), strict=True
        )
    )


class Channel:
    def __init__(self, alias, lab):
        self.alias = alias
        self.lab = lab
        self.replies = aio.Queue(2)
        self.process = None
        self.reader = None
        self.pending = aio.Queue(512)

    async def deliver(self):
        try:
            while True:
                when, other, line = await self.pending.get()
                await aio.sleep(max(0, when - time.monotonic()))
                if self.lab.cut:
                    self.lab.report["dropped"] += 1
                else:
                    other.stdin.write(line)
                    await other.stdin.drain()
                    self.lab.report["datagrams"] += 1
        finally:
            self.lab.lost.set()

    async def pump(self):
        try:
            while line := await self.process.stdout.readline():
                frame = json.loads(line)
                if "reply" in frame:
                    self.replies.put_nowait(frame["reply"])
                    continue
                check(
                    set(frame) == {"op", "from", "to", "body"} and frame["op"] == "datagram",
                    "unexpected frame",
                )
                src, dst = frame["from"], frame["to"]
                check(
                    self.lab.placement[src] == self.alias and self.lab.placement[dst] != self.alias,
                    "wrong link",
                )
                if self.lab.cut:
                    self.lab.report["dropped"] += 1
                    continue
                other = self.lab.channels[self.lab.placement[dst]].process
                when = time.monotonic() + self.lab.spec["delay_ms"] / 1000
                await self.pending.put((when, other, line))
        finally:
            self.lab.lost.set()

    async def call(self, op=None, **fields):
        if op:
            self.process.stdin.write(encode(dict(fields, op=op)))
            await self.process.stdin.drain()
        return await aio.wait_for(self.replies.get(), 22)


class Lab:
    def __init__(self, spec, receipt, wasm):
        self.spec = spec
        self.receipt = receipt
        self.wasm = wasm
        self.placement = inventory(spec)
        self.channels = {a: Channel(a, self) for a in receipt["aliases"]}
        self.lost = aio.Event()
        self.cut = False
        self.start = time.monotonic()
        self.report = {
            "schema_version": 1,
            "protocol": PROTOCOL,
            "scenario": BULLETIN["id"],
            "placement": self.placement,
            "timeout_seconds": spec["timeout_seconds"],
            "delay_ms": spec["delay_ms"],
            "partition_ms": spec["partition_ms"],
            "runtime": PINS,
            "berth": VERSION,
            "wasm_sha256": digest(wasm),
            "events": [],
            "datagrams": 0,
            "dropped": 0,
            "ready": False,
            "passed": False,
        }

    def record(self, phase, **details):
        events = self.report["events"]
        self.report["phase"] = phase
        events.append(
            dict(
                seq=len(events) + 1,
                elapsed_ms=int(1000 * (time.monotonic() - self.start)),
                phase=phase,
                **details,
            )
        )

    def at(self, node):
        return self.channels[self.placement[node]]

    async def ready(self, nodes):
        self.record("readiness", nodes=nodes)
        async with aio.timeout(40):
            while True:
                obs = []
                for ch in self.channels.values():
                    result = await ch.call("observe")
                    check(result, "worker observation failed")
                    obs.extend(result["observations"])
                    if result["bootstrap"]:
                        self.bootstrap = result["bootstrap"]
                retired = self.publisher_id if 4 in nodes else None
                edges = topology(obs, nodes, retired)
                if edges is not None and hasattr(self, "bootstrap"):
                    if 2 in nodes:
                        self.publisher_id = next(o["id"] for o in obs if o["port"] == 31002)
                        if [1, 3] not in edges:
                            await aio.sleep(0.3)
                            continue
                    self.record(
                        "connected" if len(nodes) > 1 else "gateway ready", edges=edges, nodes=nodes
                    )
                    return
                await aio.sleep(0.3)

    async def start_node(self, n):
        self.record("launch", node=n)
        check(
            await self.at(n).call("start", node=n, bootstrap=None if n == 1 else self.bootstrap),
            "launch failed",
        )

    async def observe(self, node, key, revision, state):
        self.record("retrieve", node=node, revision=revision)
        async with aio.timeout(30):
            while True:
                observed = await self.at(node).call("get", node=node, key=key)
                if observed == digest(state):
                    self.record("verified", node=node, revision=revision, sha256=observed)
                    return
                await aio.sleep(0.4)

    async def exercise(self):
        token = self.receipt["token"]
        boots = set()
        for alias in self.channels:
            self.record("preflight", host=alias)
            info = await request(alias, op="probe", token=token, inventory=self.spec)
            boots.add(info["boot"])
        check(len(boots) == 2, "aliases share a kernel")
        for alias, ch in self.channels.items():
            self.record("isolation", host=alias)
            ch.process = await connect(
                alias, {"op": "open", "token": token, "inventory": self.spec}
            )
            ch.reader = aio.create_task(ch.pump())
            ch.sender = aio.create_task(ch.deliver())
            check(await ch.call() == "prepared", "worker refused")
            ch.process.stdin.write(encode({"commit": True}))
            check(await ch.call() == "isolated", "isolation unavailable")
        await self.start_node(1)
        await self.ready([1])
        await self.start_node(3)
        await self.ready([1, 3])
        await self.start_node(2)
        await self.ready([1, 2, 3])
        self.report["ready"] = True
        data = states(BULLETIN)
        self.record("publish", node=2)
        key = await self.at(2).call("put", node=2, wasm=self.wasm.hex(), state=data["A"].hex())
        check(key and re.fullmatch("[a-zA-Z0-9]{32,48}", key), "publication failed")
        self.report["destination"] = key
        await self.observe(3, key, "A", data["A"])
        self.record("update", node=2)
        check(
            await self.at(2).call("update", node=2, key=key, state=data["B"].hex()), "update failed"
        )
        await self.observe(3, key, "B", data["B"])
        self.record("publisher stop", node=2)
        check(await self.at(2).call("crash", node=2), "publisher still active")
        if self.spec["partition_ms"]:
            self.record("partition")
            self.cut = True
            await aio.sleep(self.spec["partition_ms"] / 1000)
            self.cut = False
            self.record("heal", dropped=self.report["dropped"])
            check(self.report["dropped"] > 0, "no observed link traffic")
        await self.observe(3, key, "B", data["B"])
        await self.start_node(4)
        await self.ready([1, 3, 4])
        await self.observe(4, key, "B", data["B"])
        self.record("complete")

    async def execute(self):
        task = aio.create_task(self.exercise())
        loss = aio.create_task(self.lost.wait())
        try:
            done, _ = await aio.wait(
                [task, loss], timeout=self.spec["timeout_seconds"], return_when=aio.FIRST_COMPLETED
            )
            check(done, "deadline")
            check(task in done, "worker disconnected")
            task.result()
            self.report["passed"] = True
        except (Failure, OSError, ValueError, LookupError, TypeError, aio.CancelledError) as err:
            self.report["failure_phase"] = self.report.get("phase", "startup")
            self.report["failure"] = (
                str(err)
                if isinstance(err, Failure)
                else (
                    "cancelled"
                    if isinstance(err, aio.CancelledError)
                    else "timeout"
                    if isinstance(err, TimeoutError)
                    else "transport or protocol failure"
                )
            )
        finally:
            cleanup_task = aio.create_task(self.finish(task, loss))
            try:
                await aio.shield(cleanup_task)
            except aio.CancelledError:
                await cleanup_task
                self.report["passed"] = False
                self.report.setdefault("failure", "cancelled")
                self.report.setdefault("failure_phase", "cleanup")
        return self.report

    async def finish(self, task, loss):
        task.cancel()
        loss.cancel()
        await aio.gather(task, loss, return_exceptions=True)

        async def stop_channel(ch):
            if ch.process:
                try:
                    if not ch.reader.done():
                        await aio.wait_for(ch.call("stop"), 6)
                except (OSError, TimeoutError):
                    pass
                await close(ch.process)
                ch.reader.cancel()
                ch.sender.cancel()
                await aio.gather(ch.reader, ch.sender, return_exceptions=True)

        await aio.gather(
            *(stop_channel(ch) for ch in self.channels.values()), return_exceptions=True
        )
        cleanup = await reconcile(self.receipt, "down")
        self.report["cleanup"] = cleanup
        if set(cleanup.values()) != {"absent"}:
            self.report.setdefault("failure_phase", "cleanup")
            self.report.setdefault("failure", "retry down with the private receipt")
            self.report["passed"] = False
        self.record("cleanup", hosts=cleanup)
        self.report["duration_ms"] = self.report["events"][-1]["elapsed_ms"]


def arguments(argv):
    parser = argparse.ArgumentParser(prog="berth lighthouse", description=__doc__)
    subs = parser.add_subparsers(dest="action", required=True)
    for action in ("plan", "run"):
        cmd = subs.add_parser(action)
        cmd.add_argument("inventory", type=Path)
        if action == "run":
            cmd.add_argument("--wasm", type=Path, required=True)
            cmd.add_argument("--output", type=Path, required=True)
    for action in ("status", "down"):
        subs.add_parser(action).add_argument("receipt", type=Path)
    return parser.parse_args(argv)


async def main(args):
    if args.action in ("status", "down"):
        receipt = json.loads(args.receipt.read_text())
        check(
            isinstance(receipt, dict)
            and set(receipt) == {"schema_version", "aliases", "token"}
            and number(receipt["schema_version"], 1, 1)
            and re.fullmatch("[0-9a-f]{48}", receipt["token"])
            and isinstance(receipt["aliases"], list)
            and len(receipt["aliases"]) == 2
            and len(set(receipt["aliases"])) == 2
            and all(re.fullmatch(ALIAS, a) for a in receipt["aliases"]),
            "invalid receipt",
        )
        result = await reconcile(receipt, args.action)
        print(json.dumps(result))
        return int(
            "unknown" in result.values() or args.action == "down" and "active" in result.values()
        )
    check(
        args.inventory.is_file() and args.inventory.stat().st_size <= 65536,
        "missing or oversized inventory",
    )
    spec = tomllib.loads(args.inventory.read_text())
    placement = inventory(spec)
    if args.action == "plan":
        print(
            json.dumps(
                dict(
                    spec,
                    peers=[
                        {
                            "node": n,
                            "host": alias,
                            "udp": f"127.0.0.1:{31000 + n}",
                            "api": f"127.0.0.1:{7500 + n}",
                        }
                        for n, alias in sorted(placement.items())
                    ],
                    runtime=PINS,
                    cleanup="~/.berth-lighthouse/<run-token> on each host",
                ),
                indent=2,
            )
        )
        return 0
    check(
        args.wasm.is_file() and args.wasm.stat().st_size <= 3 << 20,
        "need Placeville Wasm up to 3 MiB",
    )
    wasm = args.wasm.read_bytes()
    check(wasm.startswith(b"\0asm\1\0\0\0"), "invalid Wasm header")
    receipt = {
        "schema_version": 1,
        "aliases": [h["alias"] for h in spec["hosts"]],
        "token": secrets.token_hex(24),
    }
    out = args.output
    out.mkdir()
    with (out / "receipt.json").open("xb") as f:
        f.write(encode(receipt))
        f.flush()
        os.fsync(f.fileno())
    reports = out / "reports"
    reports.mkdir()
    task = aio.current_task()
    loop = aio.get_running_loop()

    def interrupt():
        for sig in (signal.SIGINT, signal.SIGTERM):
            loop.add_signal_handler(sig, lambda: None)
        task.cancel()

    for sig in (signal.SIGINT, signal.SIGTERM):
        loop.add_signal_handler(sig, interrupt)
    report = await Lab(spec, receipt, wasm).execute()
    (reports / "report.json").write_bytes(encode(report))
    suite = ET.Element(
        "testsuite", name="lighthouse", tests="1", failures=str(int(not report["passed"]))
    )
    case = ET.SubElement(
        suite,
        "testcase",
        name=report["scenario"],
        time=str(report["events"][-1]["elapsed_ms"] / 1000),
    )
    if not report["passed"]:
        ET.SubElement(case, "failure", message=report["failure_phase"]).text = report["failure"]
    ET.ElementTree(suite).write(reports / "junit.xml", encoding="utf-8")
    print(json.dumps(report))
    if set(report["cleanup"].values()) != {"absent"}:
        import shlex

        print(
            "Retry after reconnecting: berth lighthouse down "
            + shlex.quote(str(out / "receipt.json")),
            file=sys.stderr,
        )
    return int(not report["passed"])


if __name__ == "__main__":
    os.umask(0o077)
    CLI, VERSION = sys.argv[1:3]
    PINS, BULLETIN = map(json.loads, sys.argv[3:5])
    remote = sys.argv[5:] == ["worker"]
    try:
        if remote:
            print(json.dumps({"reply": worker()}))
        else:
            sys.exit(aio.run(main(arguments(sys.argv[5:]))))
    except (
        Failure,
        OSError,
        ValueError,
        LookupError,
        TypeError,
        subprocess.TimeoutExpired,
        KeyboardInterrupt,
    ) as err:
        reason = (
            str(err) if isinstance(err, Failure) else "invalid input or unavailable prerequisite"
        )
        if remote:
            print(json.dumps({"error": reason}))
        else:
            print("berth lighthouse: " + reason, file=sys.stderr)
        sys.exit(1)
