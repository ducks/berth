"""NixOS driver entry point for a fresh isolated guest pair."""

import os
import runpy

start_all()
runpy.run_path(
    os.path.join(os.environ["BERTH_REPO"], "experiments/lighthouse/pair.py"),
    init_globals={"east": east, "west": west},
)
