"""Render the same register with the upstream browser client."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess as sp

builds = Path(".berth/builds")
revision = json.loads((builds / "guestbook.json").read_text())["revision"]
if not re.fullmatch("[0-9a-f]{64}", revision):
    raise ValueError("invalid guestbook build")
key = sp.check_output(["fdev", "get-contract-id", "--code", "contract.wasm",
                       "--parameters", "parameters.bin"], cwd=builds / revision, text=True).strip()
if not re.fullmatch("[1-9A-HJ-NP-Za-km-z]{32,44}", key):
    raise ValueError("unexpected contract id")
web = Path(os.environ["BERTH_OUT"]) / "website"
web.mkdir()
(web / "index.html").write_text(Path("web/index.html").read_text().replace('="/', '="./'))
shutil.copyfile("web/style.css", web / "style.css")
sp.run(["npm","ci","--no-audit","--no-fund","--ignore-scripts"], cwd="native",check=True)
sp.run(["node_modules/.bin/esbuild", "--bundle", "--outfile="+str(web / "app.js"),
        "--define:STATE_KEY="+json.dumps(key)], check=True, cwd="native", text=True,
       input=Path("native/client.js").read_text()+Path("web/app.js").read_text())
