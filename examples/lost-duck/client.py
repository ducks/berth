"""Reviewed synthetic workload. Run only through run.py in a Berth namespace."""
import hashlib
import json
import os
from pathlib import Path
import pty
import secrets
import select
import shutil
import subprocess as sp
import sys
import termios
import tempfile
import time


class Failure(Exception):
    pass


def check(ok, reason):
    if not ok:
        raise Failure(reason)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def env(home):
    return dict(HOME=str(home), PATH="/usr/bin:/bin", TMPDIR=str(home), TERM="xterm-256color",
                LANG="C.UTF-8", **{"XDG_" + k: str(home) for k in
                ("CONFIG_HOME", "STATE_HOME", "CACHE_HOME", "RUNTIME_DIR", "DATA_HOME")})


def call(home, args, stage, data=b"", timeout=90):
    with tempfile.TemporaryFile(dir=home) as out:
        p = sp.run(args, cwd=home, env=env(home), input=data, stdout=out, stderr=sp.DEVNULL,
                   timeout=timeout)
        check(p.returncode == 0, stage)
        check(out.tell() < 2**20, "output_limit")
        out.seek(0)
        return out.read()


def preflight(app, expected):
    check(app.is_file(), "missing_runtime")
    check(digest(app) == expected, "changed_runtime")


def install(home):
    app = home / ".local/bin/tributary"
    call(home, [bundle / "install"], "install")
    preflight(app, expected)
    return app


def endpoint(n):
    return f"ws://127.0.0.1:750{n}/v1/contract/command?encodingProtocol=native"


def river(n, *args, data=b""):
    home = homes[n]
    return json.loads(call(home, [ctl, "--no-version-check", "--format", "json",
                           "--config-dir", home/"profile", "--node-url", endpoint(n), *args],
                           "river_" + "_".join(args[:2]), data))


def client(n):
    home = homes[n]
    return [home / ".local/bin/tributary", "--riverctl", ctl, "--river-config-dir",
            home/"profile", "--node-url", endpoint(n)]


def identity(n, *args):
    return call(homes[n], [*client(n), "identity", *args], "identity_" + args[0], b"y\n", 190)


def who(n, room):
    return river(n, "identity", "whoami", room)["verifying_key"]


def rooms(n):
    return {r["owner_key"] for r in river(n, "room", "list")}


def history(n, room):
    return river(n, "message", "list", room, "--limit", "200")


def observe(read):
    end = time.monotonic() + 50
    while True:
        if read():
            return
        check(time.monotonic() < end, "independent_observation_timeout")
        time.sleep(.35)


def exchange(n, room, alice, bob, direct=False):
    import pyte
    marker = secrets.token_hex(8)
    private.append(marker)
    fd, tty = pty.openpty()
    termios.tcsetwinsize(tty, (28, 104))
    screen = pyte.Screen(104, 28)
    stream = pyte.ByteStream(screen)
    home = homes[n]
    p = sp.Popen([*client(n), "--room", room], stdin=tty, stdout=tty, stderr=tty,
                 cwd=home, env=env(home), start_new_session=True)

    def wait(text, stage):
        end = time.monotonic() + 90
        while text not in "\n".join(screen.display):
            check(p.poll() is None and time.monotonic() < end, "pty_" + stage)
            if select.select([fd], [], [], .15)[0]:
                stream.feed(os.read(fd, 65536))

    def send(s):
        os.write(fd, s.encode())

    try:
        wait("[y/N]", "approval")
        send("y\r")
        wait("Alice#" + alice[:5], "identity")
        wait(" live", "live")
        if direct:
            send("m")
            wait(bob[:12], "recipient")
            send("d")
            wait("DIRECT", "carrier")
            wait("snapshot", "thread")
        send("i" + marker + "\r")
        if direct:
            wait("observed locally", "dm_send")
            observe(lambda: any(m["direction"] == "incoming" and m["body"] == marker
                                for t in river(3, "dm", "list", room, "--with", alice)
                                for m in t["messages"]))
            reply = secrets.token_hex(8)
            private.append(reply)
            river(3, "dm", "send", room, alice, "--stdin", data=reply.encode())
            send("R")
            wait(reply, "reply")
        else:
            wait("observed in room", "send")
            observe(lambda: any(m["content"] == marker and m["author_verifying_key"] == alice
                                for m in history(3, room)))
        send("\x03")
        p.wait(timeout=10)
    finally:
        if p.poll() is None:
            p.kill()
            p.wait()
        os.close(tty)
        os.close(fd)
    return marker


def trial(case, result):
    check(call(root, [ctl, "--version"], "river_version").strip() == b"river 0.2.37", "river_version")
    for verb in ("message", "dm"):
        result[verb+"_stdin"] = b"--stdin" in call(root, [ctl, "--no-version-check", verb, "send",
                                                          "--help"], "help")
    result["protected_dm"] = "unrun" if result["dm_stdin"] else "blocked_no_stdin"
    check(result["message_stdin"], "blocked_room_stdin")
    old = install(homes[2])
    result["installed"] = digest(old)
    result["version"] = call(homes[2], [old, "--version"], "version").decode().strip().split()[-1]
    check(result["version"] == "20261227.0.0", "candidate_version")
    keys = {}
    for name in ("General", "Builders"):
        room = river(3, "room", "create", "--private", "--name", name, "--nickname", "Bob")["owner_key"]
        code = river(3, "invite", "create", room)["invitation_code"]
        private.append(code)
        river(2, "invite", "accept", "--nickname", "Alice", code)
        a, b = who(2, room), who(3, room)
        check(a != b and min(map(len, (room, a, b))) >= 40, "distinct_signers")
        keys[name] = (room, a, b)
    check(len({x[1] for x in keys.values()}) == 2 and rooms(2) == rooms(3) == {x[0] for x in keys.values()},
          "distinct_rooms")
    markers = {name: exchange(2, *triple) for name, triple in keys.items()}
    result["baseline_bob_both"] = True
    if result["dm_stdin"]:
        exchange(2, *keys["Builders"], direct=True)
        result["protected_dm"] = "baseline_exchange"
    if case == "baseline":
        check(all(who(2, room) == a for room, a, b in keys.values()), "baseline_keys")
        return
    saved = {}
    for name, (room, a, b) in keys.items():
        if case == "none" or (case == "one" and name == "Builders"):
            continue
        dest = root / (name + ".backup")
        out = identity(2, "backup", "--room", room, "--output", dest)
        check(room.encode() in out and a.encode() in out and dest.stat().st_mode & 0o777 == 0o600, "export")
        saved[name] = (dest, digest(dest))
        private.extend(line for line in dest.read_text().splitlines() if len(line) > 16)
    # All PTYs and CLI calls have completed. Reject lingering client processes.
    for proc in Path("/proc").glob("[0-9]*/exe"):
        try:
            exe = proc.readlink()
        except FileNotFoundError:
            continue
        check(exe not in (old, ctl), "client_still_running")
    shutil.rmtree(homes[2])
    check(not homes[2].exists(), "original_home")
    result["original_removed"] = True
    new = install(homes[4])
    check(new != old and digest(new) == result["installed"], "replacement")
    if case == "missing":
        new.unlink()
        try:
            preflight(new, expected)
        except Failure as error:
            check(str(error) == "missing_runtime" and all(digest(p) == h for p,h in saved.values()),
                  "wrong_negative")
            result["rejected_before_import_backups_intact"] = True
            return
        raise Failure("accepted_missing")
    check(b"No rooms" in identity(4, "list") and not rooms(4), "inherited_membership")
    result["blank"] = True
    if case == "none":
        room, a, _ = keys["Builders"]
        code = river(3, "invite", "create", room)["invitation_code"]
        private.append(code)
        river(4, "invite", "accept", "--nickname", "Alice", code)
        check(who(4, room) != a, "same_key_rejoin")
        result["same_nickname_new_key"] = True
        return
    restored = set()
    for name, (dest, checksum) in saved.items():
        room, a, b = keys[name]
        check(digest(dest) == checksum, "changed_backup")
        out = identity(4, "restore", "--input", dest, "--expected-member", a)
        restored.add(room)
        check(b"key matches" in out and who(4, room) == a and rooms(4) == restored and
              who(3, room) == b, "restore_keys")
        result[name+"_full_keys"] = True
        if name == "General":
            result["builders_absent_after_general"] = True
        result[name+"_history"] = any(m["content"] == markers[name] for m in history(4, room))
        exchange(4, room, a, b)
        result[name+"_bob_recognized"] = True
        if name == "Builders" and result["dm_stdin"]:
            exchange(4, room, a, b, True)
            result["protected_dm"] = "restored_exchange"


if __name__ == "__main__":
    os.umask(0o077)
    root = Path.cwd()
    private = [secrets.token_hex(32)]
    result = {}
    try:
        _, host, case, expected, py = sys.argv
        sys.path.insert(0, py)
        check(os.readlink("/proc/self/ns/net") != host and os.environ["BERTH_NODE"] == "node-2"
              and {s.split(":")[0].strip() for s in Path("/proc/net/dev").read_text().splitlines()[2:]}
              == {"lo"} and len(Path("/proc/net/route").read_text().splitlines()) == 1, "namespace")
        bundle = root/"bundle"
        ctl = root/"riverctl"
        homes = {i: root/str(i) for i in (2, 3, 4)}
        for h in homes.values():
            (h/"profile").mkdir(parents=True)
        (homes[2]/"canary").write_text(private[0])
        trial(case, result)
        result["passed"] = True
    except Exception as exc:
        result["passed"] = False
        result["reason"] = str(exc) if isinstance(exc, Failure) else type(exc).__name__
    encoded = json.dumps(result)
    if any(x in encoded for x in private):
        sys.exit(1)
    print(encoded)
