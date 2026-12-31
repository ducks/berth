"""Review exact inputs before executing a local Tributary candidate."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess as sp
import sys
import tarfile
import tempfile
import time

HERE = Path(__file__).resolve().parent
CASES = ("baseline", "none", "one", "both", "missing")


def digest(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def approval(files):
    return hashlib.sha256(json.dumps(files, sort_keys=True).encode()).hexdigest()


def stage(root, archive):
    bundle = root/"bundle"
    bundle.mkdir()
    total = 0
    with tarfile.open(archive, "r:gz") as tf:
        for number, entry in enumerate(tf):
            total += entry.size
            parts = Path(entry.name).parts
            if (number > 128 or total > 64*1024*1024 or not parts or ".." in parts or
                    parts[0] != "tributary-20261227.0.0-linux-x86_64"):
                raise ValueError("archive layout")
            if entry.isdir():
                continue
            if not entry.isfile() or len(parts) < 2:
                raise ValueError("archive entry")
            p = bundle.joinpath(*parts[1:])
            p.parent.mkdir(exist_ok=True, parents=True)
            with p.open("xb") as out:
                shutil.copyfileobj(tf.extractfile(entry), out)
            if p.name in ("install", "tributary"):
                p.chmod(0o700)
    inventory = json.loads((bundle/"runtime.json").read_bytes())
    expected = digest(bundle/"tributary")
    if (inventory["arch"] != "x86_64" or not inventory["runtime"] or
            any(r["sha256"]["/media/tributary"] != expected for r in inventory["runtime"])):
        raise ValueError("runtime inventory")
    return expected, digest(bundle/"runtime.json")


def run_case(case, files, hashes, binary, py):
    started = time.monotonic()
    row = {"case": case, "passed": False, "cleanup": False}
    with tempfile.TemporaryDirectory(prefix="lost-duck-") as d:
        root = Path(d)
        env = {"HOME": d, "PATH": os.environ["PATH"], "TMPDIR": d, "LANG": "C.UTF-8"}

        def berth(*args, timeout=120):
            return sp.run([binary, *args], cwd=root, env=env, stdout=sp.PIPE, stderr=sp.DEVNULL,
                          stdin=sp.DEVNULL, timeout=timeout, check=True).stdout

        try:
            for name in ("archive", "riverctl", "client.py"):
                shutil.copyfile(files[name], root/name)
                if digest(root/name) != hashes[name]:
                    raise ValueError("changed input")
            (root/"riverctl").chmod(0o700)
            expected, row["inventory_sha256"] = stage(root, root/"archive")
            berth("init", "--name", "duck", "--nodes", "4")
            try:
                row["tools"] = json.loads(berth("up", "--network-only", "--json"))["versions"]
                output = berth("exec", "--node", "node-2", "--", sys.executable, "-I", "-B",
                               root/"client.py", os.readlink("/proc/self/ns/net"), case, expected,
                               py, timeout=900)
                result = json.loads(output)
                if not all(type(v) is bool or (isinstance(v, str) and len(v) <= 64)
                           for v in result.values()):
                    raise ValueError("invalid observations")
                row.update(result)
            finally:
                berth("down", "--volumes")
                if (root/".berth/nodes").exists() or (root/".berth/control").exists():
                    raise RuntimeError("cleanup")
                row["cleanup"] = True
        except Exception as error:
            row.update(passed=False, reason=type(error).__name__)
        row["scratch_bytes"] = sum(p.stat().st_blocks * 512 for p in root.rglob("*") if p.is_file())
    row["scratch_removed"] = not root.exists()
    row["elapsed_ms"] = round((time.monotonic()-started)*1000)
    return row


def stop(*_):
    raise KeyboardInterrupt


def main():
    p = argparse.ArgumentParser()
    p.add_argument("archive", type=Path)
    p.add_argument("--riverctl", type=Path, default=shutil.which("riverctl"))
    p.add_argument("--approve")
    p.add_argument("--output", type=Path)
    args = p.parse_args()
    os.umask(0o077)
    files = {"archive": args.archive, "riverctl": args.riverctl,
             "client.py": HERE/"client.py", "run.py": HERE/"run.py"}
    for name, path in files.items():
        if not path or not path.is_file():
            p.error("missing " + name + ". See examples/lost-duck/README.md")
    hashes = {k: digest(v) for k,v in files.items()}
    token = approval(hashes)
    if not args.approve:
        print(json.dumps(dict(cases=CASES, sha256=hashes, approval=token), indent=2))
        return
    if token != args.approve or not args.output:
        p.error("review changed inputs, supply --approve DIGEST and a new --output directory")
    try:
        import pyte
    except ImportError:
        p.error("install pyte 0.8.2 in the selected Python environment")
    binary = Path(os.getenv("BERTH_BIN", "target/release/berth")).resolve()
    if not binary.is_file():
        p.error("run make release or supply BERTH_BIN")
    if not all(shutil.which(cmd) for cmd in ("freenet", "fdev", "ip", "unshare", "setsid")):
        p.error("missing Freenet, fdev, ip or util-linux. Run nix develop")
    args.output.mkdir(parents=True)
    info = dict(schema_version=1, provenance="local_candidate_unsigned", sha256=hashes,
                berth_sha256=digest(binary), cases=CASES, loss="profile_only",
                sent_dm_history="unverified", dm_carrier="Builders")
    (args.output/"run.json").write_text(json.dumps(info, indent=2)+"\n")
    signal.signal(signal.SIGTERM, stop)
    passed = True
    with (args.output/"trials.jsonl").open("x") as log:
        for case in CASES:
            row = run_case(case, files, hashes, binary, Path(pyte.__file__).parent.parent)
            print(json.dumps(row), file=log, flush=True)
            print(case, row.get("reason", "pass"), flush=True)
            passed &= row["passed"] and row["scratch_removed"] and row["cleanup"]
            if not row["cleanup"] or row.get("reason") == "blocked_room_stdin":
                break
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit("interrupted")
