#!/usr/bin/env python3
from pathlib import Path
import select
import socket
import socketserver
import subprocess
import sys
import threading

root = Path(__file__).parent


class Link(socketserver.BaseRequestHandler):
    def handle(self):
        with socket.create_connection(("127.0.0.1", backend)) as upstream:
            peers = [self.request, upstream]
            try:
                while True:
                    readable, _, _ = select.select(peers, [], [])
                    for source in readable:
                        data = source.recv(65536)
                        if not data:
                            return
                        if (root / "offline").exists():
                            (root / "rejected").touch()
                            return
                        target = upstream if source is self.request else self.request
                        target.sendall(data)
            except ConnectionError:
                return


with subprocess.Popen([root / "bucket"], stdin=sys.stdin.buffer, stdout=subprocess.PIPE) as bucket:
    ready = bucket.stdout.readline().split()
    assert ready[0] == b"READY"
    backend = int(ready[1])
    with socketserver.ThreadingTCPServer(("127.0.0.1", 0), Link) as proxy:
        proxy.daemon_threads = True
        threading.Thread(target=proxy.serve_forever, daemon=True).start()
        port = proxy.server_address[1]
        print(f"READY {port} http://127.0.0.1:{port}", flush=True)
        for line in bucket.stdout:
            sys.stdout.buffer.write(line)
            sys.stdout.buffer.flush()
    sys.exit(bucket.wait())
