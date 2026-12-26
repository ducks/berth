"""Reserve the private website identity before compiling Dioxus asset paths."""
from pathlib import Path
import os
import re
import subprocess as sp

base = [os.getenv("BERTH_BIN", "berth"), "exec", "--node", "node-2", "--",
        "fdev", "network", "website"]
keys = sp.check_output(base + ["list"], text=True)
line = re.search(r"^berth-river\s+([1-9A-HJ-NP-Za-km-z]{32,44})$", keys, re.M)
if not line:
    sp.run(base + ["init", "berth-river"], stdout=sp.DEVNULL, check=True)
    keys = sp.check_output(base + ["list"], text=True)
    line = re.search(r"^berth-river\s+([1-9A-HJ-NP-Za-km-z]{32,44})$", keys, re.M)
if not line:
    raise SystemExit("Unable to identify private website")
key = line[1]
path = Path("website-id")
if path.is_symlink() or (path.exists() and path.read_text() != key):
    raise SystemExit("Website identity changed. Inspect website-id before removing it.")
if not path.exists():
    with path.open("x") as f:
        f.write(key)
print("Reserved private website", key)
