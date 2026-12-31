#!/run/current-system/sw/bin/python3
"""Fault adapter used exclusively inside disposable guests."""

import os
import subprocess
import sys
from pathlib import Path

tool = Path(sys.argv[0]).name
command = [f"/run/current-system/sw/bin/{tool}", *sys.argv[1:]]
if (tool == "ssh" and sys.argv[-2] != "west") or (tool == "unshare" and sys.argv[-1] != "__island"):
    os.execv(command[0], command)
with subprocess.Popen(command, stdout=subprocess.PIPE) as child:
    line = child.stdout.readline()
    if b'"prepared"' in line:
        sys.stdout.buffer.write(line)
        sys.stdout.buffer.flush()
        line = child.stdout.readline()
    if b'"isolated"' in line:
        Path("/home/operator").joinpath("triggered-" + tool).touch()
        child.kill()
    else:
        sys.stdout.buffer.write(line)
    sys.exit(child.wait())
