from pathlib import Path
import os
import tempfile
import shutil
import subprocess as sp
import sys
import tomllib

src = Path("source").resolve()
out = Path(os.environ["BERTH_OUT"])
url, pin = sys.argv[1:]
if (sp.check_output(["git", "remote", "get-url", "origin"], cwd=src, text=True).strip() != url
        or sp.check_output(["git", "rev-parse", "HEAD"], cwd=src, text=True).strip() != pin):
    sys.exit("Unexpected checkout. Check the pinned source before building.")

# Upstream writes into tracked web/dist. Compile in a fresh copy with a warm target.
cache = Path("target").resolve()
cache.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(dir=cache) as tmp:
    root = Path(tmp) / "raven"
    shutil.copytree(src, root, ignore=shutil.ignore_patterns(".git", "node_modules", "dist", "target"))
    (root / "target").symlink_to(cache / "rust", target_is_directory=True)
    (cache / "rust").mkdir(exist_ok=True)
    os.chdir(root)
    os.environ.update(CARGO_MAKE_WORKING_DIRECTORY=str(root), BUILD_PROFILE="release",
                      CONTRACT_TARGET="wasm32-unknown-unknown", GIT_DIR=str(src / ".git"),
                      GIT_WORK_TREE=str(src))
    tasks = tomllib.loads(Path("Makefile.toml").read_text())["tasks"]
    for name in ("user-shard", "thread-shard", "global-index-shard", "inbox-shard", "identity"):
        sp.run(["bash", "-ec", tasks["build-" + name]["script"]], check=True)
    sp.run(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"], cwd="web", check=True)
    sp.run(["npm", "run", "build"], cwd="web", check=True)
    shutil.copytree("web/dist", out / "website")
    shutil.copyfile("delegates/identity/build/freenet/freenet_microblogging_identity", out / "delegate")
