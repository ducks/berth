"""Single request inside a verified Berth namespace. No host network fallback."""

import errno
import hashlib
import http.client
import json
import os
import re
import select
import shutil
import socket
import subprocess as sp
import sys
import time
from pathlib import Path

ROOT = Path.cwd()
HOST = "127.0.0.1"
PATH = "/news/flood.html"


def need(ok, why):
    if not ok:
        raise RuntimeError(why)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def env(home):
    return dict(
        PATH=os.environ["PATH"],
        HOME=str(home),
        TMPDIR=str(home),
        XDG_DATA_HOME=str(home / "data"),
        XDG_CONFIG_HOME=str(home / "config"),
        XDG_CACHE_HOME=str(home / "cache"),
        MAJAKKA_HOME=str(home / "profile"),
        LANG="C.UTF-8",
    )


def invoke(home, *args, reader=False, negative=False):
    home.mkdir(exist_ok=True)
    e = env(home)
    if reader:
        # No publisher tree, node volumes, controller files or host profiles.
        mounts = []
        for folder in ("/lib", "/lib64", "/usr/lib", "/usr/lib64", "/nix/store"):
            if Path(folder).exists():
                mounts += ["--ro-bind", folder, folder]
        e = env(Path("/profile"))
        args = [
            "bwrap",
            "--die-with-parent",
            "--unshare-pid",
            "--dev",
            "/dev",
            *mounts,
            "--bind",
            home,
            "/profile",
            "--chdir",
            "/profile",
            "--ro-bind",
            args[0],
            "/client",
            "/client",
            *args[1:],
        ]
    result = sp.run(args, cwd=home, env=e, capture_output=True, timeout=55)
    if bool(result.returncode) != negative:
        (ROOT / "private-error").write_bytes(result.stderr[-2048:])
        raise RuntimeError("client rejected request")
    return result.stdout.decode().strip()


def retry(op, seconds=32):
    start = time.monotonic()
    count = 0
    while True:
        count += 1
        try:
            return op(), count
        except (OSError, RuntimeError, ValueError, http.client.HTTPException):
            if time.monotonic() - start >= seconds:
                raise
            time.sleep(0.6)


def website(home, name):
    invoke(home, "fdev", "website", "init", name)
    return dict(line.split() for line in invoke(home, "fdev", "website", "list").splitlines())[name]


def mj(home, *args):
    return json.loads(invoke(home, M, *args, "--json", reader=home.name != "directory"))["result"]


def directory(home, *args):
    return mj(home, "directory", *args)


def introduce():
    pub = ROOT / "publisher"
    did = invoke(pub, Y, "identity", "init")
    contract = website(pub, "placeville")
    d = ROOT / "directory"
    mj(d, "init")
    fp = directory(d, "keygen")["fingerprint"]
    address = website(d, "directory")
    config = pub / "yhteys.toml"
    config.write_text(
        "gateway_port = 7502\n"
        + config.read_text()
        + f'\n[[targets]]\nname = "lab"\nkey = "placeville"\ncontract = "{contract}"\nreader_port = 7501\n'
    )
    return dict(publisher=did, contract=contract, signer=fp, address=address)


def publish(rev, EARLY):
    pub = ROOT / "publisher"
    cfg = pub / "yhteys.toml"
    if rev == 2:
        cfg.write_text(
            cfg.read_text()
            .replace('source = "a"', 'source = "b"')
            .replace("sequence = 1", "sequence = 2")
            .replace("bridge closed", "bridge reopened")
            .replace("is closed. Use the hill road.", "has reopened. The hill road remains open.")
        )
    plan = json.loads(
        invoke(
            pub, Y, "publish", "--target", "lab", "--execute", *(["--update"] if rev == 2 else [])
        )
    )
    need(plan["status"] == "submitted", "not submitted")
    if EARLY:
        return {"submitted": True}
    _, attempts = retry(lambda: invoke(pub, Y, "verify-delivery", "--target", "lab"))
    return {"submitted": True, "attempts": attempts}


def announce(seq, contract, address):
    d = ROOT / "directory"
    if seq == 1:
        listing = d / "listing.json"
        listing.write_text(
            json.dumps(
                dict(
                    version=1,
                    entries=[
                        dict(
                            origin="news",
                            title="Placeville",
                            kind="bulletin",
                            contract=contract,
                            path=PATH,
                            description="placeville/flood-1",
                            basis="curated",
                        )
                    ],
                )
            )
        )
        mj(d, "source", "add", "local", "--file", listing)
        mj(d, "sync", "local")
        (hit,) = mj(d, "search", "Placeville")
        mj(d, "pin", hit["id"], "--as", "bulletin")
    signed = d / f"snapshot-{seq}"
    directory(d, "export", "moist", str(seq), signed, "news=bulletin")
    args = [signed, "--address", address]
    plan = directory(d, "plan", *args)

    def submit():
        receipt = directory(
            d,
            "publish",
            *args,
            "--key",
            "directory",
            "--port",
            "7503",
            "--private-lab",
            *(["--update"] if seq == 2 else []),
        )
        need(receipt == dict(plan, status="submitted"), "directory submission")

    result = dict(directory_hash=plan["file_blake3"], directory_sequence=seq)
    try:
        submit()
    except RuntimeError:
        if seq != 2 or b"majakka Node" not in (ROOT / "private-error").read_bytes():
            raise
        # Submission is ambiguous. Never create a third signed revision.
        status, data = fetch_http(7501, address, "directory.json")
        need(status == 200, "directory transport unavailable")
        if data == signed.read_bytes():
            result["recovery"] = "observed"
        else:
            need(data == (d / "snapshot-1").read_bytes(), "unexpected directory")
            submit()
            result.update(recovery="resubmitted", attempts=2)
    return result


def discover(home, port, address, signer):
    previous = None
    if not home.exists():
        mj(home, "init")
        directory(home, "follow", "moist", address, "--fingerprint", signer)
    else:
        previous = directory(home, "resolve", "moist/news")["snapshot"]["revision"]

    def fetch():
        fetched = directory(home, "fetch", "moist", "--port", str(port))
        preview = directory(home, "preview", "--source", "moist")
        if previous is not None:
            need(preview["incoming"]["revision"] > previous, "still seeing previous directory")
        return preview, fetched["file_blake3"]

    (preview, digest), attempts = retry(fetch)
    seq = preview["incoming"]["revision"]
    directory(home, "apply", "--source", "moist", "--expect", preview["token"])
    dest = directory(home, "resolve", "moist/news")
    if seq == 1:
        (hit,) = mj(home, "search", "moist/news")
        mj(home, "pin", hit["id"], "--as", "bridge")
    pin = mj(home, "resolve", "bridge", "--offline") if home.name == "subscriber" else dest
    return dict(
        contract=dest["contract"],
        path=dest["path"],
        directory_sequence=seq,
        directory_hash=digest,
        pin=pin["contract"] + pin["path"],
        attempts=attempts,
    )


def fetch_http(port, contract, path):
    need(re.fullmatch("[1-9A-HJ-NP-Za-km-z]{32,48}", contract), "contract")
    conn = http.client.HTTPConnection(HOST, port, timeout=8)
    try:
        conn.request("GET", f"/v1/contract/web/{contract}/{path}")
        response = conn.getresponse()
        return response.status, response.read(2 << 20)
    finally:
        conn.close()


def read(home, port, contract, publisher):
    home.mkdir(exist_ok=True)
    if not (home / "yhteys.toml").exists():
        (home / "yhteys.toml").write_text(
            f'version=0\ngateway_port={port}\n[[peers]]\nname="journal"\n'
            f'origin={{publisher="{publisher}",publication="placeville"}}\n'
            f'endpoint={{transport="freenet",contract="{contract}"}}\n'
        )
        invoke(home, Y, "feed", "follow", "journal", reader=True)

    def sync():
        invoke(home, Y, "feed", "sync", reader=True)
        invoke(home, Y, "feed", "build", "--offline", reader=True)
        (item,) = json.loads((home / "dist-feed/feed.json").read_bytes())["items"]
        need(
            item["verification"] == "content-verified"
            and item["logical_id"] == "placeville/flood-1",
            "verification",
        )
        active = json.loads((home / ".yhteys/feed.json").read_bytes())["journal"]["active"]
        signed = active["inventory"]
        files = signed["inventory"]["files"]
        digest = files[PATH[1:]]
        data = (home / ".yhteys/blobs" / digest).read_bytes()
        status, wire = fetch_http(port, contract, PATH[1:])
        need(status == 200 and wire == data and sha(data) == digest, "article bytes")
        status, raw = fetch_http(port, contract, "inventory.json")
        need(status == 200 and json.loads(raw) == signed, "inventory")
        if home.name == "warm" and signed["inventory"]["sequence"] == 1:
            archive = ROOT / "rollback"
            archive.mkdir(exist_ok=True)
            (archive / "inventory.json").write_bytes(raw)
            status, manifest = fetch_http(port, contract, "yhteys.json")
            need(
                status == 200 and sha(manifest) == signed["inventory"]["manifest_sha256"],
                "manifest",
            )
            (archive / "yhteys.json").write_bytes(manifest)
        return dict(
            sequence=signed["inventory"]["sequence"],
            article=digest,
            length=len(data),
            inventory=sha(raw),
            publisher=publisher,
            contract=contract,
            path=PATH,
            detour="news/detour.html" in files,
            verified=True,
        )

    record, count = retry(sync)
    return dict(record, attempts=count)


def launch_peer(label, trust, isolated=None, restart=False, bootstrap=1):
    need(bootstrap in (1, 4), "bootstrap")
    from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey

    source = ROOT / (".berth/nodes/node-1" if bootstrap == 1 else "standby")
    key = X25519PrivateKey.from_private_bytes(
        bytes.fromhex((source / "data/secrets/transport_keypair").read_text().strip())
    )
    gateway = f"127.0.0.1:{31000 + bootstrap}," + key.public_key().public_bytes_raw().hex()
    home = ROOT / label
    port = {"standby": 7504, "fresh1": 7505, "fresh2": 7506, "alone": 7506}[label]
    udp = str(port + 23500)
    if restart:
        need((home / "reader/.yhteys/feed.json").is_file(), "no prior reader")
    else:
        home.mkdir()
    args = [
        "freenet",
        "network",
        "--network-address",
        HOST,
        "--public-network-address",
        HOST,
        "--ws-api-address",
        HOST,
        "--skip-load-from-network",
        "--disable-auto-update",
        "--telemetry-enabled=false",
        "--otel-telemetry-enabled=false",
        "--shutdown-drain-secs",
        "1",
        "--transport-quic",
        "off",
        "--network-port",
        udp,
        "--public-network-port",
        udp,
        "--ws-api-port",
        str(port),
        "--is-gateway",
        "--gateway",
        gateway,
    ]
    if isolated:
        args = args[:-2]
    for name in ("config", "data", "log"):
        (home / name).mkdir(exist_ok=restart)
        args.extend([f"--{name}-dir", home / name])
    with sp.Popen(
        args, env=env(home), cwd=home, stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL
    ) as child:
        try:

            def connected():
                need(child.poll() is None, "fresh peer died")
                out = invoke(home, "fdev", "-p", str(port), "network", "diagnostics")
                if isolated:
                    need(re.search(r"Active connections:\s*0", out), "unexpected peer")
                    return
                need(re.search(r"Active connections:\s*[1-9]", out), "no connections")

            _, attempts = retry(connected)
            if label == "standby":
                # EOF also reaps the gateway if the controller dies unexpectedly.
                print(json.dumps(dict(joined=True, attempts=attempts)), flush=True)
                while child.poll() is None:
                    if select.select([sys.stdin], [], [], 1)[0]:
                        return {}
                raise RuntimeError("standby exited")
            if isolated:
                code, _ = fetch_http(port, isolated, PATH[1:])
                need(code in (404, 503), "unexpected response")
                return dict(status=code)
            if restart:
                cached = directory(home / "directory-reader", "resolve", "moist/news")
                return read(home / "reader", port, cached["contract"], trust["publisher"])
            if bootstrap == 4:
                (home / "connected").touch()
            dest = discover(home / "directory-reader", port, trust["address"], trust["signer"])
            need(dest["path"] == PATH, "wrong path")
            if bootstrap == 4:
                (home / "resolved").touch()
            return dict(
                discovery=dest, **read(home / "reader", port, dest["contract"], trust["publisher"])
            )
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(5)
                except sp.TimeoutExpired:
                    child.kill()


def adversarial(contract, publisher, address):
    # Capture delivered bytes again. No access to the build tree from the verifier.
    home = ROOT / "quarantine"
    home.mkdir()

    def pull(path):
        status, data = fetch_http(7501, contract, path)
        need(status == 200, "missing file")
        dest = home / path
        need(dest.resolve().is_relative_to(home), "unsafe asset")
        dest.parent.mkdir(exist_ok=True, parents=True)
        dest.write_bytes(data)
        return data

    files = json.loads(pull("inventory.json"))["inventory"]["files"]
    for name in [*files, "yhteys.json"]:
        pull(name)

    def verify(did, reject=False):
        return invoke(
            home,
            Y,
            "verify-inventory",
            "/profile",
            "--publisher",
            did,
            "--publication",
            "placeville",
            reader=True,
            negative=reject,
        )

    good = json.loads(verify(publisher))
    need(good["sequence"] == 2, "wrong state")
    wrong = invoke(ROOT / "wrong", Y, "identity", "init")
    verify(wrong, True)
    with (home / PATH[1:]).open("ab") as stream:
        stream.write(b"!")
    verify(publisher, True)
    need(read(ROOT / "warm", 7501, contract, publisher)["sequence"] == 2, "activation")
    return dict(
        tamper_rejected=True,
        wrong_signer_rejected=True,
        retained=2,
        deleted_status=fetch_http(7501, contract, "news/detour.html")[0],
    )


def replay(address, contract):
    import http.server
    import threading

    class Server(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            base = f"/v1/contract/web/{address}/"
            body = f"/v1/contract/web/{contract}/"
            if self.path == base + "directory.json":
                payload = (ROOT / "directory/snapshot-1").read_bytes()
            elif self.path in (base, body):
                payload = b"root"
            elif self.path in (body + "inventory.json", body + "yhteys.json"):
                name = self.path[len(body) :]
                served.add(name)
                payload = (ROOT / "rollback" / name).read_bytes()
            else:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

    served = set()
    home = ROOT / "subscriber"
    with http.server.HTTPServer((HOST, 0), Server) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            error = json.loads(
                invoke(
                    home,
                    M,
                    "directory",
                    "fetch",
                    "moist",
                    "--port",
                    str(server.server_port),
                    "--json",
                    reader=True,
                    negative=True,
                )
            )
            need(error["reason"] == "Rollback", "rollback")
            client = shutil.copytree(ROOT / "warm", ROOT / "challenge")
            cfg = client / "yhteys.toml"
            cfg.write_text(
                cfg.read_text().replace("gateway_port=7501", f"gateway_port={server.server_port}")
            )
            invoke(client, Y, "feed", "sync", reader=True, negative=True)
            invoke(client, Y, "feed", "build", "--offline", reader=True)
            (item,) = json.loads((client / "dist-feed/feed.json").read_bytes())["items"]
            need(
                served == {"inventory.json", "yhteys.json"}
                and item["status"] == "stale"
                and item["sequence"] == 2,
                "stale feed",
            )
        finally:
            server.shutdown()
            thread.join()
    need(
        directory(home, "resolve", "moist/news")["snapshot"]["revision"] == 2, "lost trusted target"
    )
    return dict(rollback_rejected=True, feed_retained=True, retained=2)


def handle(req):
    if req["op"] == "tamper":
        return adversarial(req["contract"], req["publisher"], req["address"])
    if req["op"] == "replay":
        return replay(req["address"], req["contract"])
    op = req["op"]
    if op == "introduce":
        return introduce()
    if op == "publish":
        return publish(req["seq"], req.get("early", False))
    if op == "announce":
        return announce(req["seq"], req["contract"], req["address"])
    if op == "discover":
        return discover(ROOT / "subscriber", 7501, req["address"], req["signer"])
    if op == "stale":
        status, data = fetch_http(7501, req["contract"], PATH[1:])
        return dict(status=status, article=sha(data))
    if op == "cached":
        hit = directory(ROOT / "subscriber", "resolve", "moist/news")
        return dict(contract=hit["contract"], path=hit["path"])
    if op == "read":
        return read(ROOT / "warm", 7501, req["contract"], req["publisher"])
    if op == "cold":
        return launch_peer(
            req["label"],
            req["trust"],
            req.get("isolated"),
            req.get("restart", False),
            req.get("bootstrap", 1),
        )
    if op == "negative":
        missing = website(ROOT / "negative", "unknown")
        status, _ = fetch_http(7501, missing, "")
        need(status in (404, 503), "unknown target served")
        return {"status": status}
    if op == "outage":
        for port in (7501, 7502, 7503, 7504):
            with socket.socket() as sock:
                sock.settimeout(2)
                expected = errno.ECONNREFUSED if port <= 7502 else 0
                need(sock.connect_ex((HOST, port)) == expected, "unexpected API status")
        return dict(refused=[7501, 7502], reachable=[7503, 7504], bootstrap=31004)
    if op == "offline":
        with socket.socket() as sock:
            need(sock.connect_ex((HOST, 7502)) != 0, "publisher reachable")
        return {"unreachable": True}
    raise ValueError("unknown operation")


if __name__ == "__main__":
    os.umask(0o077)
    need(
        socket.if_nameindex() == [(1, "lo")] and os.environ.get("BERTH_PROJECT") == "beacon",
        "not isolated",
    )
    Y, M = sys.argv[1:3]
    if sys.argv[3:] == ["standby"]:
        launch_peer("standby", {})
    else:
        print(json.dumps(handle(json.load(sys.stdin))))
