"""NixOS driver script. The SSH controller runs on east as operator."""

import json
import os
import shlex
from pathlib import Path

repo = Path(os.environ["BERTH_REPO"])
guests = [east, west]
start_all()


def user(vm, command, timeout=240):
    return vm.succeed("su - operator -c " + shlex.quote(command), timeout=timeout)


for vm in guests:
    vm.wait_for_unit("multi-user.target")
    vm.wait_for_unit("sshd.service")
    vm.succeed("mkdir -p /opt")
    vm.copy_from_host(os.environ["BERTH_CLI"], "/opt/berth")
    vm.succeed(
        'chmod 755 /opt/berth && patchelf --set-interpreter "$(cat /etc/loader)" --set-rpath "$(cat /etc/libs)" /opt/berth'
    )
    user(vm, "mkdir -m700 .ssh && berth --version")

user(east, "ssh-keygen -q -t ed25519 -N '' -f .ssh/id_ed25519")
client = user(east, "cat .ssh/id_ed25519.pub").strip()
for vm, alias in zip(guests, ["east", "west"]):
    host = vm.succeed("cat /etc/ssh/ssh_host_ed25519_key.pub").strip()
    user(east, "echo " + shlex.quote(alias + " " + host) + " >>.ssh/known_hosts")
    user(vm, "echo " + shlex.quote(client) + " >.ssh/authorized_keys")
    user(east, "ssh -oStrictHostKeyChecking=yes -oBatchMode=yes " + alias + " berth --version")
east.copy_from_host(str(repo / "examples/lighthouse/inventory.toml"), "/tmp/base.toml")
east.copy_from_host(
    str(repo / "examples/guestbook/contract/target/wasm32-unknown-unknown/release/placeville.wasm"),
    "/tmp/app.wasm",
)
east.succeed("chmod 644 /tmp/base.toml /tmp/app.wasm")
user(
    east,
    "sed 's/partition_ms = 0/partition_ms = 3500/' /tmp/base.toml | sed 's/delay_ms = 0/delay_ms = 2/' >cut.toml",
)
user(west, "berth new control --nodes 2 && cd control && berth up --network-only")


def control():
    snapshot = json.loads(user(west, "cd control && berth top --json"))
    assert snapshot["connected"] and not snapshot["fault"]
    return snapshot["generation"]


def management():
    return [vm.succeed("ip route && ip -6 route show default | cut -d ' ' -f1-5") for vm in guests]


generation = control()
routes = management()


def run(name, config):
    command = f"berth lighthouse run {config} --wasm /tmp/app.wasm --output {name}"
    user(east, command + " > /dev/null || test -f " + name + "/reports/report.json")
    report = json.loads(user(east, "cat " + name + "/reports/report.json"))
    print("LIGHTHOUSE", name, json.dumps(report), flush=True)
    assert report["passed"] and report["ready"] and report["datagrams"] > 0, report
    assert report["cleanup"] == {"east": "absent", "west": "absent"}
    verified = [e for e in report["events"] if e["phase"] == "verified"]
    assert [(e["node"], e["revision"]) for e in verified] == [
        (3, "A"),
        (3, "B"),
        (3, "B"),
        (4, "B"),
    ]
    assert len({e["sha256"] for e in verified[1:]}) == 1
    if name == "interruption":
        assert report["dropped"] > 0

    for op in ("status", "down", "down"):
        assert set(
            json.loads(user(east, f"berth lighthouse {op} {name}/receipt.json")).values()
        ) == {"absent"}
    assert routes == management()
    assert control() == generation


run("normal", "/tmp/base.toml")
run("interruption", "cut.toml")

# These adapters only kill a direct child they launched in the guest.
for vm, tool in [(east, "ssh"), (west, "unshare")]:
    vm.succeed("install -d /opt/fault")
    vm.copy_from_host(str(repo / "tests/integration/lighthouse_fault.py"), "/opt/fault/" + tool)
    vm.succeed("chmod 755 /opt/fault/" + tool)
west.succeed("mkdir /opt/wrong && ln -s /run/current-system/sw/bin/true /opt/wrong/fdev")
for case in ("transport", "crash", "mismatch"):
    prefix = ""
    if case == "transport":
        prefix = "PATH=/opt/fault:$PATH "
    else:
        path = "wrong" if case == "mismatch" else "fault"
        forced = f'command="PATH=/opt/{path}:$PATH exec berth __lighthouse" ' + client
        user(west, "echo " + shlex.quote(forced) + " >.ssh/authorized_keys")
    user(
        east,
        "! "
        + prefix
        + "berth lighthouse run /tmp/base.toml --wasm /tmp/app.wasm --output "
        + case
        + " >/dev/null",
    )
    result = json.loads(user(east, "cat " + case + "/reports/report.json"))
    print("LIGHTHOUSE", case, json.dumps(result), flush=True)
    assert not result["passed"] and set(result["cleanup"].values()) == {"absent"}
    if case == "mismatch":
        assert result["failure"] == "runtime mismatch"
    else:
        assert result["failure_phase"] == "isolation"
        vm, tool = (east, "ssh") if case == "transport" else (west, "unshare")
        user(vm, "test -f triggered-" + tool)
    user(west, "echo " + shlex.quote(client) + " >.ssh/authorized_keys")
    assert routes == management()
    assert control() == generation
for vm in guests:
    user(vm, 'test -z "$(ls -A .berth-lighthouse)"')

east.copy_from_host(str(repo / "tests/integration/lighthouse_cancel.py"), "/tmp/cancel.py")
east.succeed("chmod 644 /tmp/cancel.py")
user(east, "python3 -I /tmp/cancel.py")
print("LIGHTHOUSE cancellation", user(east, "cat cancelled/reports/report.json"), flush=True)
assert control() == generation and routes == management()
user(west, "cd control && berth down --volumes")
