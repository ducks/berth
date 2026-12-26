from pathlib import Path
import os
import shutil
import subprocess as sp
import sys

src = Path("source").resolve()
out = Path(os.environ["BERTH_OUT"])
url, pin = sys.argv[1:]
if (sp.check_output(["git", "remote", "get-url", "origin"], cwd=src, text=True).strip() != url
        or sp.check_output(["git", "rev-parse", "HEAD"], cwd=src, text=True).strip() != pin):
    sys.exit("Unexpected checkout. Check the pinned source before building.")

import re
key = Path("website-id").read_text()
if not re.fullmatch("[1-9A-HJ-NP-Za-km-z]{32,44}", key):
    sys.exit("Invalid website-id. Run prepare.py inside your project.")
if not sp.check_output(["dx", "--version"], text=True).startswith("dioxus 0.7.10 "):
    sys.exit("Install dx 0.7.10")
ui = src / "ui"
sp.run(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"], cwd=ui, check=True)
sp.run(["npm", "run", "build:css"], cwd=ui, check=True)
sp.run(["dx", "build", "--release", "--features", "", "--base-path", "v1/contract/web/"+key],
       cwd=ui, check=True, env=dict(os.environ, CARGO_TARGET_DIR=str(src / "target")))
public = src / "target/dx/river-ui/release/web/public"
if f"/v1/contract/web/{key}/" not in (public / "index.html").read_text():
    sys.exit("Incorrect River asset root")
shutil.copytree(public, out / "website")
