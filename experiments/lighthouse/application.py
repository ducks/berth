"""Everyware client and a read-only single-resource adapter for Berth forward."""

import hashlib
import http.client
import http.server
import json
import os
import re
import socket
import sys


def get(port):
    client = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
    try:
        client.request("GET", resource)
        response = client.getresponse()
        if response.status != 200:
            raise RuntimeError("missing article")
        return response.read(65536)
    finally:
        client.close()


class Article(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path not in ("/", resource):
            self.send_error(404)
            return
        data = b"ready" if self.path == "/" else get(7501)
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    destination = sys.argv[2]
    if not re.fullmatch("[1-9A-HJ-NP-Za-km-z]{32,44}/news/flood[.]html", destination):
        raise ValueError("invalid destination")
    resource = "/v1/contract/web/" + destination
    if (
        sys.argv[1] == "serve"
        and os.environ.get("BERTH_PROJECT") == "beacon"
        and socket.if_nameindex() == [(1, "lo")]
    ):
        with http.server.HTTPServer(("127.0.0.1", 8123), Article) as server:
            server.timeout = 1
            print("ready", flush=True)
            while True:
                import select

                if select.select([sys.stdin], [], [], 0)[0]:
                    break
                server.handle_request()
    elif sys.argv[1] == "read" and os.environ["EVERYWARE_URL"] == "http://127.0.0.1:8511/":
        body = get(8511)
        print(
            json.dumps(
                dict(
                    received=destination, article=hashlib.sha256(body).hexdigest(), length=len(body)
                )
            )
        )
    else:
        raise SystemExit(2)
