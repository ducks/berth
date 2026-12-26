"""Exercise the real website journal and browser in two independent labs."""
from pathlib import Path
import json
import os
import signal
import subprocess as sp
import sys
import tempfile
import uuid

binary = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()


def interrupt(*_):
    raise KeyboardInterrupt


signal.signal(signal.SIGTERM, interrupt)
with tempfile.TemporaryDirectory(prefix="website-") as work:
    root = Path(work)
    env = dict(os.environ, TMPDIR=work, XDG_STATE_HOME=str(root / "trust"))
    a, b = root/"one", root/"two"

    def run(lab, *args, fail=False, overrides=None):
        result = sp.run([binary, *args], cwd=lab, env=env | (overrides or {}),
                        text=True, stdout=sp.PIPE, timeout=105, stdin=sp.DEVNULL)
        assert bool(result.returncode) == fail, args
        return result.stdout

    def row(lab):
        return json.loads(run(lab, "apps", "--json"))["applications"][0]

    def start(lab):
        lab.mkdir()
        (lab/"berth.toml").write_text("""schema_version=1
[project]
name="same"
[network]
nodes=3
[applications.web]
build=["sh","build"]
watch=["build","text"]
review=["build"]
""")
        (lab/"build").write_text('set -eu\nmkdir "$BERTH_OUT/website"\ncp text "$BERTH_OUT/website/index.html"\n')
        (lab/"text").write_text(uuid.uuid4().hex)
        run(lab, "trust")
        run(lab, "up")
        return row(lab)

    # Interrupt only the reading client's GET after an actual signed update.
    # The publisher, HTTP service, state and all peers are real.
    shim = root/"fdev"
    shim.write_text(f"""#!{sys.executable}
import os, pathlib, shutil, subprocess, sys
real = shutil.which("fdev", path=os.environ["PATH"].split(":",1)[1])
updated = pathlib.Path(__file__).with_name("updated")
if sys.argv[1:4] == ["network","website","update"]:
    subprocess.run([real,*sys.argv[1:]],check=True)
    updated.touch()
    sys.exit(0)
if updated.exists() and os.environ.get("BERTH_NODE")=="node-3" and sys.argv[1:4]==["network","execute","get"]:
    sys.exit(42)
os.execv(real,[real,*sys.argv[1:]])
""")
    shim.chmod(0o700)
    try:
        one, two = start(a), start(b)
        assert one["key"] != two["key"] and not one["listener"] and not two["listener"]
        assert not run(a, "open", "--print-url", fail=True)
        run(a, "open", "--lab-browser", "--headless", fail=True,
            overrides={"BERTH_PLAYWRIGHT":str(root/"missing")})
        (a/"text").write_text(uuid.uuid4().hex)
        run(a,"build")
        run(a,"deploy", fail=True, overrides={"PATH":work+":"+env["PATH"]})
        assert (root/"updated").exists()
        partial = row(a)
        assert partial["pending"] and partial["deployed"] == one["deployed"]
        app, = json.loads(run(a, "top", "--json"))["applications"]
        assert app["deployed"]["revision"] == one["deployed"]
        assert app["pending"]["revision"] == partial["built"]
        assert app["pending"]["verified_at_s"] is None and app["pending"]["reader"] is None
        assert app["deploy"]["result"] == "failed"
        run(a,"deploy")
        app, = json.loads(run(a, "top", "--json"))["applications"]
        assert app["pending"] is None and app["deployed"]["revision"] == partial["built"]
        assert app["deploy"]["result"] == "ok" and app["available"] is None
        assert row(a)["key"] == one["key"] and not row(a)["pending"]
        assert row(a)["deployed"] == partial["built"]
        run(a,"down","--volumes")
        assert row(b)["key"] == two["key"]
        for _ in range(2):
            assert json.loads(run(b,"open","--lab-browser","--headless","--json"))["frame_loaded"]
            assert not list(root.glob("berth-browser-*"))
        print("Distinct websites, reader outage, journal recovery, repeated Firefox and cleanup passed")
    finally:
        for lab in (a,b):
            if (lab/"berth.toml").exists():
                run(lab,"down","--volumes")
