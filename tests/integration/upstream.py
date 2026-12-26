"""Explicit, disposable real upstream tests. Never trust a developer's working copy."""
import json
import os
from pathlib import Path
import selectors
import shutil
import signal
import subprocess as sp
import sys
import tempfile
import time
import tomllib
import uuid

repo = Path.cwd()
cli = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()
name = sys.argv[1]
fixture = repo / "examples/upstream" / name
marker = uuid.uuid4().hex
tools = dict(os.environ)
tools.pop("CARGO_TARGET_DIR", None)


def run(*args, timeout=90, check=True):
    proc = sp.Popen([cli, *args], env=tools, stdout=sp.PIPE, text=True, stdin=sp.DEVNULL)
    try:
        output, _ = proc.communicate(timeout=timeout)
    finally:
        stop(proc)
    if check and proc.returncode:
        raise RuntimeError(f"{args[0]} failed ({proc.returncode})")
    if not check and not proc.returncode:
        raise RuntimeError(f"{args[0]} unexpectedly succeeded")
    return output.strip()


def stop(proc):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(15)
        except sp.TimeoutExpired:
            proc.kill()
            proc.wait()


def status():
    return json.loads(run("apps", "--json"))["applications"][0]


def state(key, node=3):
    path = Path("read.bin").resolve()
    path.unlink(missing_ok=True)
    run("exec", "--node", f"node-{node}", "--", "fdev", "network", "execute",
        "get", key, "-o", path, "--timeout", "6", timeout=12)
    return json.loads(path.read_bytes())


def until(check, seconds, phase):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(.25)
    raise TimeoutError(phase)


def ping(row):
    settings = json.loads((Path(".berth/builds") / row["built"] / "parameters.bin").read_text())
    children = []
    try:
        for n in (2, 3):
            log = Path(f"ping-{n}.log")
            with log.open("w") as out:
                children.append(sp.Popen([cli, "exec", "--node", f"node-{n}", "--",
                    "source/apps/freenet-ping/target/debug/freenet-ping", "--host", f"127.0.0.1:750{n}",
                    "--ttl", settings["ttl"], "--frequency", settings["frequency"], "--tag", settings["tag"],
                    "--code-key", settings["code_key"], "--node-id", marker + str(n)],
                    stdout=out, stderr=sp.STDOUT, env=tools))
            until(lambda: "subscribed successfully" in log.read_text(), 25, "Ping subscription")
        until(lambda: marker+"3 last updated" in Path("ping-2.log").read_text()
              or marker+"2 last updated" in Path("ping-3.log").read_text(), 35, "cross-client notification")
        until(lambda: all(state(row["key"], 1)["from"].get(marker+str(i)) for i in (2, 3)),
              25, "gateway GET of both Ping ids")
        print("Both subscriptions, cross-client notification and independent GET passed")
    finally:
        for child in children:
            if child.poll() is None:
                child.send_signal(signal.SIGINT)
            stop(child)


def browser(key, action, text, title="Today on Freenet"):
    with tempfile.TemporaryDirectory() as home:
        return run("exec", "--node", "node-2", "--", "env", "HOME="+home, "TMPDIR="+home,
                   "PLAYWRIGHT_BROWSERS_PATH="+tools["PLAYWRIGHT_BROWSERS_PATH"], "node",
                   repo / "tests/integration/raven.cjs", tools["BERTH_PLAYWRIGHT"],
                   key, text, action, title, timeout=110)


def dashboard(key):
    data = run("top", "--once", "--json")
    assert all(secret not in data for secret in (marker, "Alice", "Bob", "\u001b"))
    snap = json.loads(data)
    app, = snap["applications"]
    assert app["deployed"] and app["deployed"]["key"] == key, snap["sources"]
    assert app["deployed"]["reader"] == "node-3"
    return app


def raven(row):
    key = row["key"]
    run("open", "--print-url", check=False)
    run("forward", "--node", "node-2", "--port", "7502", check=False, timeout=6)
    run("open", "--lab-browser", "--headless")
    shard = browser(key, "write", marker)
    start = time.monotonic()
    until(lambda: marker in [p["content"] for p in state(shard)["posts"]], 30, "node-3 shard read")
    print("Independent read after reload in", round(1000*(time.monotonic()-start)), "ms", shard)
    browser(key, "offline", marker)
    # A different fresh marker must also fail the independent assertion.
    assert uuid.uuid4().hex not in [p["content"] for p in state(shard)["posts"]]
    assert browser(key, "read", marker) == shard

    # Simulate interruption after remote publish, before verified record rename.
    record = Path(".berth/nodes/node-1/apps/raven.json")
    record.rename(record.with_suffix(".pending"))
    assert status()["pending"]
    run("deploy")
    assert status()["key"] == key and not status()["pending"]
    run("up", timeout=240)
    assert status()["key"] == key
    src = Path("source/web/src/components/Feed.svelte")
    before = src.read_text()
    title = "Lab " + marker[:8]
    watcher = sp.Popen([cli,"watch","--json"], env=tools, stdout=sp.PIPE, bufsize=0)
    def event(op, expected="ok"):
        with selectors.DefaultSelector() as sel:
            sel.register(watcher.stdout, selectors.EVENT_READ)
            if not sel.select(180):
                raise TimeoutError("watch " + op)
            result = json.loads(watcher.stdout.readline())
            assert (result["operation"],result["result"]) == (op, expected), result
    try:
        event("build")
        event("deploy")
        src.write_text(before.replace("Today on Freenet", title))
        event("build")
        event("deploy")
        assert status()["deployed"] != row["deployed"]
        assert browser(key, "read", marker, title) == shard
        previous = dashboard(key)
        src.write_text("<script>const = </script>")
        event("build","failed")
        failure = dashboard(key)
        assert failure["build"]["result"] == "failed"
        assert failure["build"]["reason"] and failure["incomplete"]
        assert failure["deployed"] == previous["deployed"]
        print("Dashboard retained verification through", failure["build"]["reason"], flush=True)
        assert browser(key, "read", marker, title) == shard
        run("deploy", check=False)
        src.write_text(before)
        event("build")
        event("deploy")
        fixed = dashboard(key)
        assert fixed["build"]["result"] == fixed["deploy"]["result"] == "ok"
        assert fixed["deployed"]["revision"] == fixed["build"]["revision"]
        assert fixed["build"]["id"] > failure["build"]["id"]
    finally:
        stop(watcher)
        src.write_text(before)
    run("down")
    run("start",timeout=240)
    assert status()["key"] == key
    assert browser(key, "read", marker) == shard
    assert marker in [p["content"] for p in state(shard)["posts"]]
    print("Fresh profile, watch, failed build, recovery and persistent restart passed")


def river(row):
    assert row["key"] == Path("website-id").read_text()
    with tempfile.TemporaryDirectory() as home:
        print(run("exec","--node","node-2","--","env","HOME="+home,"TMPDIR="+home,
                  "PLAYWRIGHT_BROWSERS_PATH="+tools["PLAYWRIGHT_BROWSERS_PATH"],"node",
                  repo / "tests/integration/river.cjs", tools["BERTH_PLAYWRIGHT"], row["key"],
                  "7503", marker, timeout=320))
        dashboard(row["key"])


def native(lab):
    from urllib.request import Request, urlopen
    shutil.copytree(repo/"examples/guestbook", lab, dirs_exist_ok=True,
                    ignore=shutil.ignore_patterns(".berth", "node_modules", "target", ".git"))
    shutil.copyfile("native.toml","berth.toml")
    run("trust")
    try:
        run("up", timeout=600)
        state_row, web = json.loads(run("apps","--json"))["applications"]
        url = run("open", "guestbook", "--print-url")
        data = json.dumps(dict(id=uuid.uuid4().hex,name="Preview",message=marker)).encode()
        with urlopen(Request(url+"entries",data,{"Origin":url.rstrip("/"),"Content-Type":"application/json"}),timeout=30) as r:
            assert r.status==200
        second = uuid.uuid4().hex
        with tempfile.TemporaryDirectory() as home:
            run("exec","--node","node-2","--","env","HOME="+home,"TMPDIR="+home,
                "PLAYWRIGHT_BROWSERS_PATH="+tools["PLAYWRIGHT_BROWSERS_PATH"],"node",
                repo/"tests/integration/native.cjs",tools["BERTH_PLAYWRIGHT"],web["key"],marker,second,timeout=120)
        until(lambda: {marker,second}.issubset({x["message"] for x in state(state_row["key"])}),25,"both entries on node-3")
        print("Same register on both transports",state_row["key"])
    finally:
        run("down","--volumes")
        os.chdir(repo)


def exercise(root):
    tools["XDG_STATE_HOME"] = str(root / "approval")
    lab = root / "private lab"
    lab.mkdir()
    os.chdir(lab)
    if name=="native":
        return native(lab)
    for file in ("berth.toml", "build.py"):
        shutil.copyfile(fixture / file, file)
    _, _, url, pin = tomllib.loads(Path("berth.toml").read_text())["applications"][name]["build"]
    if not (fixture / "source/.git").is_dir():
        sys.exit(f"Missing reviewed checkout. Run make fetch-{name} and inspect source.")
    sp.run(["git","-c","advice.detachedHead=false","clone","--quiet","--no-local","--depth=1",
            fixture / "source","source"], check=True)
    sp.run(["git","-C","source","remote","set-url","origin",url], check=True)
    assert sp.check_output(["git","-C","source","rev-parse","HEAD"], text=True).strip()==pin
    print(name, pin, flush=True)
    if name=="river":
        shutil.copyfile(fixture / "prepare.py", "prepare.py")
    run("trust")
    try:
        start = time.monotonic()
        run("up","--network-only")
        print("Network ms", round((time.monotonic()-start)*1000), flush=True)
        if name=="river":
            sp.run([sys.executable,"prepare.py"],env=dict(tools, BERTH_BIN=str(cli)), check=True,timeout=45)
        for phase in ["build","deploy"]:
            print(run(phase,"--json",timeout=930), flush=True)
        row = status()
        assert row["independent_read"] and row["reader"]=="node-3"
        print(row["key"], row["artifacts"], flush=True)
        {"ping":ping, "raven":raven, "river":river}[name](row)
        assert not sp.check_output(["git","-C","source","status","--porcelain"])
    finally:
        run("down","--volumes")
        assert not Path(".berth/nodes").exists()
        os.chdir(repo)


def interrupt(*_):
    raise KeyboardInterrupt


signal.signal(signal.SIGTERM,interrupt)
with tempfile.TemporaryDirectory(prefix="berth-upstream-") as work:
    exercise(Path(work))
