"""The application owns its build tools. Berth supplies a fresh staging directory."""
import json
import os
import shutil
import subprocess
from pathlib import Path

out = Path(os.environ["BERTH_OUT"])
subprocess.run(["node", "--check"], check=True)
compile(Path("preview.py").read_text(), "preview.py", "exec")
args = ["cargo", "build", "--locked", "--manifest-path", "contract/Cargo.toml",
        "--target", "wasm32-unknown-unknown", "--release", "--message-format=json-render-diagnostics"]
messages = subprocess.check_output(args, text=True)
wasm, = [file for event in map(json.loads, messages.splitlines())
         if event.get("target", {}).get("name") == "placeville"
         for file in event.get("filenames", []) if file.endswith(".wasm")]
shutil.copyfile(wasm, out / "contract.wasm")
for name in ["initial.bin", "parameters.bin", "preview.py", "web/index.html", "web/style.css"]:
    shutil.copyfile(name, out / Path(name).name)
(out / "app.js").write_text(Path("web/transport.js").read_text() + Path("web/app.js").read_text())
subprocess.run(["node", "--check", out / "app.js"], check=True)
