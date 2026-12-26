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

import json
root = src / "apps/freenet-ping"
contract = root / "contracts/ping"
# Same commands as run-ping.mk, with paths passed as arguments for spaces.
sp.run(["fdev", "build", "--features", "contract"], cwd=contract, check=True,
       env=dict(os.environ, CARGO_TARGET_DIR=str(contract / "target")))
sp.run(["cargo", "build", "--locked"], cwd=root / "app", check=True)
info = sp.check_output(["fdev", "inspect", contract / "build/freenet/freenet_ping_contract", "code"], text=True)
code = next(line.split()[-1] for line in info.splitlines() if line.startswith("code hash:"))
shutil.copyfile(contract / "target/wasm32-unknown-unknown/release/freenet_ping_contract.wasm", out / "contract.wasm")
params = dict(ttl="1m", frequency="1s", tag="berth", code_key=code)
(out / "parameters.bin").write_text(json.dumps(params, separators=(",", ":")))
(out / "initial.bin").write_bytes(b'{"from":{}}')
