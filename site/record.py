"""Record a real Linux terminal session. Run only on a trusted development host."""

import json
import os
import pty
import re
import select
import shutil
import subprocess
import tempfile
import time
from pathlib import Path


def capture(root):
    # Use a real shell with terminal echo and no user startup files.
    master, slave = pty.openpty()
    env = {"PATH": os.environ["PATH"], "HOME": str(root), "PS1": "$ ", "TERM": "dumb"}
    with subprocess.Popen(
        [shutil.which("bash"), "--noprofile", "--norc", "--noediting", "-ie"],
        cwd=root,
        env=env,
        stdin=slave,
        stdout=slave,
        stderr=slave,
        start_new_session=True,
    ) as shell:
        start = time.monotonic()
        events = []

        def read():
            if not select.select([master], [], [], 75)[0]:
                raise TimeoutError("No terminal output")
            return os.read(master, 8192).decode().replace("\r", "")

        def record(text):
            events.append([round((time.monotonic() - start) * 1000), text])

        try:
            # Strip interactive job-control notices before the first prompt.
            prompt = ""
            while not prompt.endswith("$ "):
                prompt += read()
            record(prompt[-2:])
            for command in ["berth init --name demo --nodes 5", "berth up"]:
                time.sleep(0.55)
                for key in command + "\n":
                    os.write(master, key.encode())
                    echo = read()
                    record(echo)
                    time.sleep(0.052)
                output = echo
                while not output.endswith("$ "):
                    line = read()
                    record(line)
                    output += line
            os.write(master, b"exit\n")
            if shell.wait(timeout=5):
                raise RuntimeError("Interactive command failed")
        finally:
            if shell.poll() is None:
                shell.kill()
            os.close(slave)
            os.close(master)
    for event in events:
        event[1] = re.sub(
            r"supervisor [0-9]+", "supervisor …", event[1].replace(str(root) + "/", "")
        )
    text = "".join(chunk for _, chunk in events)
    if (
        str(root) in text
        or "running\n" not in text
        or len(re.findall(r"node-\d +alive", text)) != 5
    ):
        raise RuntimeError("Unexpected transcript")
    print(text)
    return events


with tempfile.TemporaryDirectory() as tmp:
    project = Path(tmp)
    version = subprocess.check_output(["berth", "--version"], text=True).split()[1]
    try:
        events = capture(project)
        status = json.loads(
            subprocess.check_output(["berth", "ps", "--json"], cwd=project, timeout=15)
        )
        if status["status"] != "running" or len(status["nodes"]) != 5:
            raise RuntimeError("Five-node readiness check failed")
    finally:
        if (project / "berth.toml").exists():
            subprocess.run(
                ["berth", "down", "--volumes"], check=True, cwd=project, timeout=30
            )
    Path(__file__).with_name("startup.json").write_text(
        json.dumps({"version": version, "events": events}, indent=2) + "\n"
    )
