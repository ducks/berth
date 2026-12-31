"""Controller. Only the fixed inside adapter executes in Berth's lab."""

import datetime as dt
import fcntl
import hashlib
import json
import os
import re
import secrets
import select
import shutil
import subprocess as sp
import sys
import tempfile
import time
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
PRODUCTS = ["berth", "yhteys", "majakka", "tributary", "everyware"]
SOURCE = {
    n: Path(os.getenv(n.upper() + "_ROOT", REPO if n == "berth" else REPO.parent / n)).resolve()
    for n in PRODUCTS
}
CLI = {
    n: Path(
        os.getenv(
            n.upper() + "_BIN", SOURCE[n] / "target" / ("release" if n == "berth" else "debug") / n
        )
    ).resolve()
    for n in PRODUCTS[:4]
}
PATH = "/news/flood.html"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def need(ok, why):
    if not ok:
        raise ValueError(why)


def save(path, value):
    with tempfile.NamedTemporaryFile(dir=path.parent, mode="w", delete=False) as f:
        json.dump(value, f, indent=2)
        f.write("\n")
    Path(f.name).replace(path)


def git(root, *args):
    return sp.check_output(
        ["git", "--no-optional-locks", "-C", root, *args], text=True, timeout=10
    ).strip()


def tools():
    result = {}
    for n, p in SOURCE.items():
        if not (p / ".git").exists():
            continue
        version = (
            tomllib.loads((p / "Cargo.toml").read_text())["package"]["version"]
            if n != "everyware"
            else re.search('VERSION = "([.0-9]+)"', (p / "scripts/everyware").read_text())[1]
        )
        binary = CLI.get(n, p / "scripts/everyware")
        result[n] = dict(
            commit=git(p, "rev-parse", "HEAD"),
            dirty=bool(git(p, "status", "--porcelain")),
            version=version,
            binary=sha(binary.read_bytes()) if binary.is_file() else None,
        )
    return result


class Trial:
    def __init__(self, out, case, index=1, guest=False):
        self.index = index
        self.mode = "guests" if guest else "local"
        self.out = out
        self.case = case
        self.lab = out / "private"
        self.run = secrets.token_hex(12)
        self.events = []
        self.start = time.monotonic()
        self.stage = "start"

    def berth(self, *args, data=None, timeout=100):
        result = sp.run(
            [CLI["berth"], *args],
            cwd=self.lab,
            env={"HOME": str(self.lab), "PATH": os.environ["PATH"], "TMPDIR": str(self.lab)},
            capture_output=True,
            input=json.dumps(data).encode(),
            timeout=timeout,
        )
        if result.returncode:
            (self.lab / "last-error").write_bytes(result.stderr)
            raise RuntimeError(self.stage)
        return result.stdout

    def inside(self, op, *, node=1, **kwargs):
        return json.loads(
            self.berth(
                "exec",
                "--node",
                f"node-{node}",
                "--",
                "python3",
                "-I",
                HERE / "inside.py",
                CLI["yhteys"],
                CLI["majakka"],
                data=dict(op=op, **kwargs),
                timeout=170,
            )
        )

    def record(self, stage, func, **details):
        self.stage = stage
        details.setdefault(
            "deadline_s",
            {
                "room": 200,
                "chat": 200,
                "connect": 85,
                "ready": 105,
                "cleanup": 200,
                "restore": 110,
            }.get(stage, 170),
        )
        start = time.monotonic()
        try:
            data = func()
            outcome = "pass"
        except BaseException as exc:
            outcome = "fail"
            data = {
                "reason": "timeout"
                if isinstance(exc, sp.TimeoutExpired)
                else "command"
                if isinstance(exc, RuntimeError)
                else "interrupted"
                if isinstance(exc, KeyboardInterrupt)
                else "assertion"
            }
            if stage == "cold" and self.case in ("dual-a", "dual-b"):
                home = self.lab / ("fresh" + str(details["revision"]))
                data["phase"] = (
                    "article"
                    if (home / "resolved").exists()
                    else "directory"
                    if (home / "connected").exists()
                    else "join"
                )
            raise
        finally:
            details.setdefault("attempts", data.pop("attempts", 1))
            event = dict(
                schema=1,
                run=self.run,
                seq=len(self.events) + 1,
                stage=stage,
                utc=dt.datetime.now(dt.timezone.utc).isoformat(),
                elapsed_ms=int((time.monotonic() - self.start) * 1000),
                duration_ms=int((time.monotonic() - start) * 1000),
                outcome=outcome,
                evidence=details.pop("evidence_type", "live-" + self.mode),
                **details,
                **data,
            )
            self.events.append(event)
            save(self.out / "events.json", self.events)
            print(stage, outcome, event["duration_ms"], flush=True)
        return data

    def execute(self):
        versions = (
            tools() if self.mode == "local" else json.loads(Path("/opt/versions.json").read_bytes())
        )
        self.out.mkdir(parents=True)
        with (self.out / ".lease").open("xb") as lease:
            fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.run_owned(versions)

    def owner(self):
        st = self.lab.lstat()
        need(
            not self.lab.is_symlink() and self.lab.is_dir() and st.st_uid == os.getuid(),
            "unsafe directory",
        )
        return sha(f"{self.run}:{self.lab}:{st.st_dev}:{st.st_ino}".encode())

    def run_owned(self, versions):
        dual = self.case in ("dual-a", "dual-b")
        self.standby = None
        self.lab.mkdir()
        (self.lab / "berth.toml").write_text(
            f'schema_version=1\n[project]\nname="beacon"\n[network]\nnodes={3 if dual else 4}\n'
        )
        (self.lab / "owner").write_text(self.owner())
        retention = (
            {"hours": int(os.environ["HOURS"])} if self.case in ("probed", "untouched") else {}
        )
        save(
            self.out / "manifest.json",
            dict(
                schema=1,
                run=self.run,
                case=self.case,
                tools=versions,
                **retention,
                mode=self.mode,
                trial=self.index,
                logical="placeville/flood-1",
                directory="moist/news",
                runtime=dict(
                    freenet="1.0.0", fdev="0.3.344", river="0.2.38" if self.case == "chat" else None
                ),
                topology={
                    "W/R": 1,
                    "P": 2,
                    "D": 3,
                    "other": 4,
                    "C": [5, 6],
                    "T": [4, 1] if self.case == "chat" else [],
                    "E": "west" if self.mode == "guests" else None,
                },
            ),
        )
        try:

            def prepare():
                source = SOURCE["yhteys"] / "examples/feed/placeville"
                need(not any(f.is_symlink() for f in source.rglob("*")), "fixture symlink")
                shutil.copytree(source, self.lab / "publisher")
                return self.up()

            self.record("ready", prepare)
            if dual:
                self.record("standby", self.start_standby)
            self.record("unknown", lambda: self.inside("negative"))
            keys = self.record("pins", lambda: self.inside("introduce"))
            trust = {n: keys[n] for n in ("publisher", "signer", "address")}

            def chat(seq):
                return json.loads(
                    self.berth(
                        "exec",
                        "--",
                        "python3",
                        "-I",
                        HERE / "chat.py",
                        CLI["tributary"],
                        SOURCE["tributary"] / "target/py",
                        data=dict(revision=seq, destination=keys["contract"] + PATH),
                        timeout=200,
                    )
                )

            for seq in (1, 2):
                if seq == 2 and self.case != "baseline" and not dual:
                    self.record("restore", lambda: self.restore())

                def stop():
                    self.record(
                        "stop",
                        lambda: self.command("fault", "crash", "--node", "node-2"),
                        revision=seq,
                    )
                    self.record("unreachable", lambda: self.inside("offline"), revision=seq)

                def announce():
                    return self.record(
                        "announce",
                        lambda: self.inside(
                            "announce", seq=seq, contract=keys["contract"], address=keys["address"]
                        ),
                        revision=seq,
                    )

                if self.case == "early":
                    announcement = announce()
                partition = self.case == "partition" and seq == 2
                if partition:
                    self.record(
                        "partition", lambda: self.command("fault", "partition", "--group", "node-1")
                    )
                if not partition:
                    self.record(
                        "publish",
                        lambda: self.inside("publish", seq=seq, early=self.case == "early"),
                        revision=seq,
                    )
                else:
                    with ThreadPoolExecutor(max_workers=1) as pool:
                        pending = pool.submit(self.inside, "publish", seq=seq)
                        time.sleep(2)
                        self.record(
                            "stale", lambda: self.inside("stale", contract=keys["contract"])
                        )

                        def heal():
                            fault = json.loads(self.berth("top", "--json"))["fault"]
                            self.berth("heal")
                            need(
                                fault["installed"]
                                and fault["counters"]["drops"] > 0
                                and not json.loads(self.berth("top", "--json"))["fault"],
                                "fault",
                            )
                            return dict(drops=fault["counters"]["drops"])

                        self.record("heal", heal)
                        self.record("publish", pending.result, revision=seq)

                def read():
                    actual = self.inside(
                        "read", contract=keys["contract"], publisher=keys["publisher"]
                    )
                    self.compare(actual, keys, seq)
                    return actual

                if self.case == "early":
                    stop()
                    self.record("survivor", read, revision=seq)
                    return
                self.record("warm", read, revision=seq)
                announcement = announce()

                def resolve():
                    dest = self.inside("discover", address=keys["address"], signer=keys["signer"])
                    need(
                        dest["directory_sequence"] == seq
                        and dest["directory_hash"] == announcement["directory_hash"]
                        and dest["contract"] == keys["contract"]
                        and dest["path"] == PATH
                        and dest["pin"] == keys["contract"] + PATH,
                        "wrong directory",
                    )
                    return dest

                self.record("discover", resolve, revision=seq)

                def cold():
                    actual = self.inside(
                        "cold",
                        node=3 if dual else 1,
                        label="fresh" + str(seq),
                        trust=trust,
                        bootstrap=4 if dual else 1,
                    )
                    self.compare(actual, keys, seq)
                    need(
                        actual["discovery"]["directory_hash"] == announcement["directory_hash"],
                        "directory revision",
                    )
                    return actual

                if dual:
                    if seq == 1 and self.case == "dual-b":
                        continue
                    stop()
                    self.record(
                        "stop_warm",
                        lambda: self.command("fault", "crash", "--node", "node-1"),
                        revision=seq,
                    )
                    self.record("outage", lambda: self.inside("outage", node=3), revision=seq)
                    try:
                        self.record("cold", cold, revision=seq)
                    finally:
                        self.record(
                            "still_offline", lambda: self.inside("outage", node=3), revision=seq
                        )
                    return
                if self.case == "chat":
                    self.record("chat", lambda: chat(seq), revision=seq)
                if self.case == "directory":
                    self.record(
                        "directory_stop", lambda: self.command("fault", "crash", "--node", "node-3")
                    )

                    def cached():
                        data = self.inside("cached")
                        need(data == dict(contract=keys["contract"], path=PATH), "cached mismatch")
                        return data

                    self.record("cached", cached)
                    self.record("known", read, revision=seq)
                elif self.case != "baseline":
                    stop()
                    if self.case not in ("probed", "untouched"):
                        self.record("survivor", read, revision=seq)
                if self.case == "empty":
                    self.record(
                        "empty",
                        lambda: self.inside(
                            "cold", label="alone", trust={}, isolated=keys["contract"]
                        ),
                    )
                    return
                if self.case in ("probed", "untouched"):
                    hours = int(os.environ["HOURS"])
                    need(1 <= hours <= 24, "hours")
                    base = time.monotonic()
                    for hour in range(1, hours + 1):
                        time.sleep(max(0, base + hour * 3600 - time.monotonic()))
                        if self.case == "probed" or hour == hours:
                            self.record(
                                "sample",
                                read,
                                revision=seq,
                                hour=hour,
                                waited_s=int(time.monotonic() - base),
                            )
                    return
                if seq == 2:
                    self.record(
                        "tamper",
                        lambda: self.inside(
                            "tamper",
                            publisher=keys["publisher"],
                            contract=keys["contract"],
                            address=keys["address"],
                        ),
                        revision=seq,
                    )
                    self.record(
                        "replay",
                        lambda: self.inside(
                            "replay", address=keys["address"], contract=keys["contract"]
                        ),
                        revision=seq,
                        evidence_type="simulated",
                    )

                self.record("cold", cold, revision=seq)
                if self.case == "restart":

                    def resume():
                        result = self.inside(
                            "cold", label="fresh" + str(seq), trust=trust, restart=True
                        )
                        self.compare(result, keys, seq)
                        return result

                    self.record("resume", resume, revision=seq)
                if self.case == "directory":
                    return
                if self.mode == "guests":
                    self.record(
                        "connect", lambda: self.connect(keys["contract"] + PATH, seq), revision=seq
                    )
        finally:
            self.record("cleanup", self.down)

    def compare(self, result, keys, seq):
        data = (HERE / "fixture" / ("a.html" if seq == 1 else "b.html")).read_bytes()
        need(
            result["sequence"] == seq
            and result["article"] == sha(data)
            and result["publisher"] == keys["publisher"]
            and result["contract"] == keys["contract"]
            and result["length"] == len(data),
            "mismatch",
        )

    def connect(self, dest, seq):
        def start(*args):
            return sp.Popen(
                [CLI["berth"], *args],
                cwd=self.lab,
                env={"HOME": str(self.lab), "PATH": os.environ["PATH"]},
                stdin=sp.PIPE,
                stdout=sp.PIPE,
                stderr=sp.DEVNULL,
            )

        def stop(proc):
            proc.terminate()
            try:
                proc.wait(5)
            except sp.TimeoutExpired:
                proc.kill()
                proc.wait()

        with start("exec", "--", "python3", "-I", HERE / "application.py", "serve", dest) as app:
            try:
                need(
                    select.select([app.stdout], [], [], 10)[0]
                    and app.stdout.readline() == b"ready\n",
                    "app unavailable",
                )
                with start(
                    "forward",
                    "--node",
                    "node-1",
                    "--port",
                    "8123",
                    "--local-port",
                    "7509",
                    "--json",
                ) as link:
                    try:
                        need(
                            select.select([link.stdout], [], [], 10)[0]
                            and json.loads(link.stdout.readline())["local_port"] == 7509,
                            "forward",
                        )
                        save(self.out / f"request-{seq}.json", dest)
                        end = time.monotonic() + 70
                        response = self.out / f"response-{seq}.json"
                        while not response.exists():
                            need(
                                link.poll() is None
                                and app.poll() is None
                                and time.monotonic() < end,
                                "forward unavailable",
                            )
                            time.sleep(0.3)
                        result = json.loads(response.read_bytes())
                        expected = (
                            HERE / "fixture" / ("a.html" if seq == 1 else "b.html")
                        ).read_bytes()
                        need(
                            result
                            == dict(received=dest, length=len(expected), article=sha(expected)),
                            "application mismatch",
                        )
                        return result
                    finally:
                        stop(link)
            finally:
                stop(app)

    def start_standby(self):
        # This fourth peer needs --is-gateway, unlike Berth's ordinary joining
        # peers. Keep it under an exec lease for the duration of the trial.
        self.standby = sp.Popen(
            [
                CLI["berth"],
                "exec",
                "--node",
                "node-3",
                "--",
                "python3",
                "-I",
                HERE / "inside.py",
                CLI["yhteys"],
                CLI["majakka"],
                "standby",
            ],
            cwd=self.lab,
            env={"PATH": os.environ["PATH"], "HOME": str(self.lab)},
            stdin=sp.PIPE,
            stdout=sp.PIPE,
            stderr=sp.DEVNULL,
        )
        need(select.select([self.standby.stdout], [], [], 50)[0], "standby timeout")
        status = json.loads(self.standby.stdout.readline())
        need(status.get("joined") is True and type(status["attempts"]) is int, "standby readiness")
        return dict(joined=True, attempts=status["attempts"])

    def restore(self):
        timed_out = False
        try:
            self.command("restart", "--node", "node-2", "--timeout", "6s")
        except RuntimeError:
            if b"readiness timed out" not in (self.lab / "last-error").read_bytes():
                raise
            timed_out = True
        top = json.loads(self.berth("top", "--json"))
        seen = {"node-1"}
        for _ in range(3):
            for a, b in top["reciprocal"]:
                if a in seen or b in seen:
                    seen.update((a, b))
        need(len(seen) == 4, "managed peers disconnected")
        return dict(readiness_timeout=timed_out, managed=len(seen), unmatched=top["unmatched"])

    def command(self, *args):
        self.berth(*args)
        return {}

    def up(self):
        self.berth("up", "--network-only")
        top = json.loads(self.berth("top", "--json"))
        need(top["connected"], "not connected")
        return dict(lab=sha(top["generation"].encode()), connected=True)

    def down(self):
        need(
            not (self.lab / "owner").is_symlink()
            and (self.lab / "owner").read_text() == self.owner(),
            "ownership",
        )
        if self.events and self.events[0].get("lab") and (self.lab / ".berth/state.json").is_file():
            top = json.loads(self.berth("top", "--json"))
            need(
                not top.get("generation")
                or sha(top["generation"].encode()) == self.events[0]["lab"],
                "lab changed",
            )
        if getattr(self, "standby", None) is not None:
            self.standby.stdin.close()
            self.standby.stdout.close()
            try:
                self.standby.wait(8)
            except sp.TimeoutExpired:
                self.standby.kill()
                self.standby.wait()
        self.berth("down", "--volumes")
        need(json.loads(self.berth("ps", "--json"))["status"] == "absent", "cleanup")
        shutil.rmtree(self.lab)
        return dict(clean=True)


if __name__ == "__main__":
    os.umask(0o077)
    if sys.argv[1:] == ["guest-worker"]:
        Trial(Path.cwd() / "run", "chat", guest=True).execute()
    else:
        sys.path.insert(0, str(HERE))
        sys.modules["suite"] = sys.modules[__name__]
        from run import main

        try:
            sys.exit(main())
        except KeyboardInterrupt:
            sys.exit(130)
        except (
            OSError,
            RuntimeError,
            TypeError,
            ValueError,
            KeyError,
            IndexError,
            sp.SubprocessError,
        ) as exc:
            sys.exit(
                "Invalid evidence, prerequisites or run ownership ("
                + type(exc).__name__
                + "). See docs/lighthouse-suite.md."
            )
