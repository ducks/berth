"""Build the same WASM for deployment and the disposable test scenario."""
import os
from pathlib import Path
import shutil
import subprocess

target = "wasm32-unknown-unknown"
subprocess.run(["cargo", "build", "--locked", "--manifest-path", "contract/Cargo.toml",
                "--release", "--target", target, "--target-dir", "target"], check=True)
out = Path(os.environ["BERTH_OUT"])
shutil.copyfile(Path("target", target, "release", "berth_counter.wasm"), out / "contract.wasm")
for name in ["initial.bin", "parameters.bin"]:
    shutil.copyfile(name, out / name)
