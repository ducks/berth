"""Launch the NixOS test driver outside the build sandbox, with fresh disks."""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

with tempfile.TemporaryDirectory() as work:
    repo = Path.cwd()
    env = dict(
        os.environ,
        BERTH_REPO=str(repo),
        BERTH_CLI=str(Path(sys.argv[2]).resolve()),
        out=work,
    )
    subprocess.run([Path(sys.argv[1]) / "bin/nixos-test-driver"], cwd=work, env=env, check=True)
