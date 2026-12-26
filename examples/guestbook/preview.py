"""Placeville local preview. Runs in the lab, accepting an inherited listener."""
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import re
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import BoundedSemaphore, Lock

HOST, KEY, RECORD = sys.argv[1:]
STATIC = {"/": ("index.html", "text/html"), "/app.js": ("app.js", "text/javascript"),
          "/style.css": ("style.css", "text/css")}
WRITE = Lock()
SLOTS = BoundedSemaphore(8)


def asset(path):
    name, mime = STATIC[path]
    record = json.loads(Path(RECORD).read_bytes())
    build = record["build"]
    if record["key"] != KEY or not re.fullmatch("[0-9a-f]{64}", build["revision"]):
        raise ValueError
    data = (Path(".berth/builds") / build["revision"] / name).read_bytes()
    if sha256(data).hexdigest() != build["files"][name]:
        raise ValueError
    return data, mime


def client(*args):
    subprocess.run(["fdev", "network", "execute", *args, "--timeout", "6"],
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL, timeout=9, check=True)


def entries(entry=None):
    with TemporaryDirectory() as folder:
        state = str(Path(folder) / "state")
        if entry:
            delta = Path(folder) / "delta"
            delta.write_bytes(json.dumps([entry], ensure_ascii=False, separators=(",", ":")).encode())
            try:
                client("update", KEY, str(delta))
            except subprocess.SubprocessError:
                pass  # A lost acknowledgement is ambiguous. Confirm the exact entry below.
        client("get", KEY, "-o", state)
        data = Path(state).read_bytes()
        if entry and entry not in json.loads(data):
            raise RuntimeError
        return data, "application/json"


class App(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def respond(self, status, data=b"", mime="text/plain"):
        self.send_response(status)
        self.send_header("Content-Type", mime + "; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Content-Security-Policy", "default-src 'none'; img-src data:; script-src 'self'; "
                         "style-src 'self'; connect-src 'self'; base-uri 'none'; "
                         "frame-ancestors 'none'; form-action 'none'")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def valid(self):
        return (self.headers.get_all("Host") == [HOST] and
                self.headers.get_all("Origin", ["http://" + HOST]) == ["http://" + HOST] and
                self.headers.get("Sec-Fetch-Site", "none") in ("none", "same-origin"))

    def do_GET(self):
        if not self.valid():
            return self.respond(403)
        if self.path not in STATIC and self.path != "/entries":
            return self.respond(404)
        try:
            data = entries() if self.path == "/entries" else asset(self.path)
        except (OSError, ValueError, KeyError, subprocess.SubprocessError):
            return self.respond(503)
        self.respond(200, *data)

    def do_POST(self):
        if (not self.valid() or self.headers.get("Origin") != "http://" + HOST or
                self.headers.get_all("Content-Type") != ["application/json"] or
                self.path != "/entries" or "Transfer-Encoding" in self.headers):
            return self.respond(403)
        try:
            size = int(self.headers.get("Content-Length", "0"))
            if not 1 <= size <= 2048:
                return self.respond(413)
            item = json.loads(self.rfile.read(size))
            entry = {k: item[k] for k in ("id", "name", "message")}
            if not re.fullmatch("[0-9a-f]{32}", entry["id"]):
                return self.respond(400)
            for field, limit in (("name", 48), ("message", 280)):
                text = entry[field]
                if (not isinstance(text, str) or not text.strip() or len(text.encode()) > limit
                        or re.search(r"[\x00-\x1f\x7f-\x9f]", text)):
                    return self.respond(400)
        except (ValueError, TypeError, KeyError):
            return self.respond(400)
        if not WRITE.acquire(timeout=2):
            return self.respond(503)
        try:
            data = entries(entry)
        except (OSError, RuntimeError, ValueError, subprocess.SubprocessError):
            return self.respond(503)
        finally:
            WRITE.release()
        self.respond(200, *data)


class Server(ThreadingHTTPServer):
    def process_request(self, request, address):
        if not SLOTS.acquire(blocking=False):
            return self.shutdown_request(request)
        request.settimeout(5)
        super().process_request(request, address)

    def process_request_thread(self, *args):
        try:
            super().process_request_thread(*args)
        finally:
            SLOTS.release()


with Server(("127.0.0.1", 0), App, bind_and_activate=False) as server:
    server.socket.close()
    server.socket = socket.socket(fileno=0)
    server.serve_forever()
