"""Run by the NixOS test driver. Trust only guest console supplied host keys."""

import json
import os
import shlex
import shutil
import sys
from pathlib import Path

root = Path(os.environ["BERTH_REPO"]) / "experiments/lighthouse"
sys.path.insert(0, str(root))
from suite import CLI, SOURCE, save, tools  # noqa: E402

out = Path(os.environ["SUITE_OUTPUT"])
out.mkdir(parents=True)
east, west = globals()["east"], globals()["west"]


def user(vm, cmd):
    return vm.succeed("su - operator -c " + shlex.quote(cmd), timeout=75)


for vm in (east, west):
    vm.wait_for_unit("sshd.service")
    vm.succeed("mkdir /opt/suite -p")
    user(vm, "mkdir -m700 .ssh")
    vm.copy_from_host(str(root / "application.py"), "/opt/application.py")
    vm.succeed("chmod 644 /opt/application.py")

user(west, "ssh-keygen -q -t ed25519 -N '' -f .ssh/id_ed25519")
client = user(west, "cat .ssh/id_ed25519.pub").strip()
host = east.succeed("cat /etc/ssh/ssh_host_ed25519_key.pub").strip()
ip = west.succeed("getent ahostsv4 east | head -1 | cut -d' ' -f1").strip()
user(west, "echo " + shlex.quote(ip + " " + host) + " >.ssh/known_hosts")
user(
    east,
    "echo "
    + shlex.quote('restrict,port-forwarding,permitopen="127.0.0.1:7509",command="false" ' + client)
    + " >.ssh/authorized_keys",
)
west.copy_from_host(str(SOURCE["everyware"] / "scripts/everyware"), "/opt/everyware")
west.succeed("chmod 644 /opt/everyware")
for name, path in {**CLI, "riverctl": shutil.which("riverctl")}.items():
    east.copy_from_host(str(path), "/opt/" + name)
    east.succeed(
        f'chmod 755 /opt/{name} && patchelf --set-interpreter "$(cat /etc/loader)" --set-rpath "$(cat /etc/libs)" /opt/{name}'
    )
save(Path("versions.json"), tools())
east.copy_from_host(str(Path("versions.json").absolute()), "/opt/versions.json")
for path in root.glob("*.py"):
    east.copy_from_host(str(path), "/opt/suite/" + path.name)
for path, dest in [
    (root / "fixture", "suite/fixture"),
    (SOURCE["yhteys"] / "examples/feed/placeville", "examples/feed/placeville"),
    (SOURCE["tributary"] / "target/py", "target/py"),
]:
    east.succeed("mkdir -p /opt/" + str(Path(dest).parent))
    east.copy_from_host(str(path), "/opt/" + dest)
east.succeed("chmod -R a+rX /opt")
env = "PATH=/opt:$PATH YHTEYS_ROOT=/opt TRIBUTARY_ROOT=/opt " + " ".join(
    f"{n.upper()}_BIN=/opt/{n}" for n in CLI
)
user(
    east,
    f"( {env} python3 -I /opt/suite/suite.py guest-worker; echo $? >done ) >progress 2>&1 </dev/null &",
)
for seq in (1, 2):
    req = f"/home/operator/run/request-{seq}.json"
    east.wait_until_succeeds(f"test -f {req} || test -f /home/operator/done", timeout=470)
    if east.execute("test -f /home/operator/done")[0] == 0:
        break
    dest = json.loads(east.succeed("cat " + req))
    code, data = west.execute(
        "su - operator -c "
        + shlex.quote(
            f"python3 -I /opt/everyware connect --host {ip} --user operator --identity .ssh/id_ed25519 --port 8511 --no-reconnect -- python3 -I /opt/application.py read {shlex.quote(dest)}"
        ),
        timeout=52,
    )
    receipt = {} if code else json.loads(data.strip().splitlines()[-1])
    user(east, f"echo {shlex.quote(json.dumps(receipt))} >tmp && mv tmp run/response-{seq}.json")
east.wait_until_succeeds("test -f /home/operator/done", timeout=150)
print(east.succeed("grep -E '^[a-z_]+ (pass|fail) [0-9]+$' /home/operator/progress || true"))
for name in ("manifest", "events"):
    save(out / (name + ".json"), json.loads(user(east, f"cat run/{name}.json")))
