#!/usr/bin/env python3
import socket, struct
from pathlib import Path

control = socket.socket(fileno=4)
front = socket.socket(fileno=7)
control.sendall(Path("opened").read_bytes())
front.sendall(struct.pack("<III", 8, 23, 0))  # Routes([])
while True:
    header = front.recv(4, socket.MSG_WAITALL)
    if not header:
        break
    frame = front.recv(struct.unpack("<I", header)[0], socket.MSG_WAITALL)
    if frame[:4] == bytes(4):  # Open
        session, = struct.unpack_from("<Q", frame, 4)
        response = b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\n\r\n" + struct.pack("<Q", session)
        reply = struct.pack("<IIQQI", 3, 1, session, len(response), len(response)) + response
        front.sendall(struct.pack("<I", len(reply)) + reply)
        # Read through the request head so a disconnected client releases its slot.
        credit = struct.pack("<IQQ", 1, session, 4096)
        front.sendall(struct.pack("<I", len(credit)) + credit)
