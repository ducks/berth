"""Acquisition only. No package installs or upstream scripts."""
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import tomllib

base = Path(__file__).resolve().parent / sys.argv[1]
manifest = tomllib.loads((base / "berth.toml").read_text())
_, _, url, pin = manifest["applications"][base.name]["build"]
dest = base / "source"


def git(path, *args):
    return sp.check_output(["git", "-C", path, *args], text=True).strip()


if not dest.exists():
    with tempfile.TemporaryDirectory(dir=base) as tmp:
        checkout = Path(tmp) / "source"
        sp.run(["git", "init", "-q", checkout], check=True)
        git(checkout, "remote", "add", "origin", url)
        git(checkout, "fetch", "--depth=1", "origin", pin)
        git(checkout, "checkout", "--detach", pin)
        checkout.rename(dest)
if (dest.is_symlink() or git(dest, "remote", "get-url", "origin") != url
        or git(dest, "rev-parse", "HEAD") != pin or git(dest, "status", "--porcelain")):
    sys.exit("Checkout changed. Preserve your edits and use a fresh directory.")
print(url, pin)
