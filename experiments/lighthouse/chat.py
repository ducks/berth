"""Drive two real Tributary terminals and cross-check the recipient's River view."""

import contextlib
import hashlib
import json
import os
import pty
import select
import socket
import subprocess as sp
import sys
import termios
import time
from pathlib import Path


def check(ok):
    if not ok:
        raise RuntimeError("River observation failed")


def endpoint(i):
    i = {2: 4, 3: 1}[i]
    return f"ws://127.0.0.1:750{i}/v1/contract/command?encodingProtocol=native"


def river(i, *args):
    proc = sp.run(
        [
            "riverctl",
            "--no-version-check",
            "--format",
            "json",
            "--config-dir",
            home / str(i),
            "--node-url",
            endpoint(i),
            *args,
        ],
        env=environment,
        capture_output=True,
        timeout=40,
    )
    check(proc.returncode == 0)
    return json.loads(proc.stdout)


@contextlib.contextmanager
def terminal(i, key, nick, identity):
    import pyte

    fd, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (32, 150))
        screen = pyte.Screen(150, 32)
        stream = pyte.ByteStream(screen)

        def wait(text):
            end = time.monotonic() + 36
            while text not in "\n".join(screen.display):
                check(time.monotonic() < end and child.poll() is None)
                if select.select([fd], [], [], 0.15)[0]:
                    stream.feed(os.read(fd, 65536))

        args = [
            sys.argv[1],
            "--room",
            key,
            "--allow-argv",
            "--river-config-dir",
            home / str(i),
            "--node-url",
            endpoint(i),
        ]
        with sp.Popen(
            args, env=environment, stdin=slave, stdout=slave, stderr=slave, start_new_session=True
        ) as child:
            try:
                wait("[y/N]")
                os.write(fd, b"y\r")
                wait(nick + "#" + identity[:5])
                wait(" live")
                yield fd, wait
            finally:
                if child.poll() is None:
                    os.write(fd, b"\x03")
                    try:
                        child.wait(4)
                    except sp.TimeoutExpired:
                        child.kill()
    finally:
        os.close(slave)
        os.close(fd)


def delivery(rows, key, alice, prefix, payload):
    (msg,) = [m for m in rows if m["content"] == payload and m["author_verifying_key"] == alice]
    return dict(
        room=hashlib.sha256(key.encode()).hexdigest(),
        message=hashlib.sha256(msg["message_id"].encode()).hexdigest(),
        received=msg["content"][len(prefix) :],
    )


def share(req):
    room = home / "room"
    if req["revision"] == 1:
        key = river(2, "room", "create", "--private", "--name", "Builders", "--nickname", "Alice")[
            "owner_key"
        ]
        invitation = river(2, "invite", "create", key)["invitation_code"]
        river(3, "invite", "accept", "--nickname", "Bob", invitation)
        room.write_text(key)
    key = room.read_text()
    alice, bob = [river(i, "identity", "whoami", key)["verifying_key"] for i in (2, 3)]
    check(alice != bob)
    prefix = str(req["revision"]) + " | "
    payload = prefix + req["destination"]
    with (
        terminal(3, key, "Bob", bob) as (_, receive),
        terminal(2, key, "Alice", alice) as (fd, sent),
    ):
        os.write(fd, b"i" + payload.encode() + b"\r")
        sent("observed in room")
        receive(payload)
    rows = river(3, "message", "list", key, "--limit", "200")
    return delivery(rows, key, alice, prefix, payload)


if __name__ == "__main__":
    check(socket.if_nameindex() == [(1, "lo")] and os.environ["BERTH_PROJECT"] == "beacon")
    os.umask(0o077)
    sys.dont_write_bytecode = True
    sys.path.insert(0, sys.argv[2])
    home = Path.cwd() / "river"
    home.mkdir(exist_ok=True)
    environment = dict(
        HOME=str(home),
        PATH=os.environ["PATH"],
        RIVERCTL_NO_VERSION_CHECK="1",
        TERM="xterm-256color",
        LANG="C.UTF-8",
    )
    print(json.dumps(share(json.load(sys.stdin))))
