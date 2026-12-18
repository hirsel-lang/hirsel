"""Exercise the private Linux x86-64 static worker with an offline link command."""

import argparse
import os
import struct
import subprocess
import tempfile
from contextlib import contextmanager
from pathlib import Path

from authority import DENY_SEAL, FAULT, PAIR, readall, require, writeall


class Batch:
    def __init__(self, control, result):
        self.control = control
        self.result = result
        self.serial = 0

    def call(self, header, key, packet, mode, allowed):
        self.serial += 1
        require(len(header) == len(key) == 32 and 0 < len(packet) <= 4096 - 69, "fixture")
        frame = struct.pack("<IB", len(packet), mode) + header + key + packet
        writeall(self.control, frame)
        status, size = struct.unpack("<iI", readall(self.result, 8))
        require(
            size <= 72 + 1048576 and status in allowed and (status == 0) == bool(size),
            (self.serial, status, size, allowed),
        )
        reply = readall(self.result, size)
        print(
            "case",
            self.serial,
            "mode",
            mode,
            "exit",
            status,
            "bytes",
            size,
            "header",
            header.hex(),
            "packet",
            key.hex(),
        )
        return reply


@contextmanager
def linked_worker(
    command,
    length,
    pin,
    *,
    scratch,
    measure=False,
    verify_link=None,
    linker_log=None,
    service_log=None,
):
    """The linker owns stdout until EOF. Only a separate, successful exit admits its bytes."""
    require(len(pin) == 64 and bytes.fromhex(pin).hex() == pin and length > 0, "producer pin")
    with tempfile.TemporaryDirectory(dir=scratch) as root:
        control = Path(root).resolve() / "control"
        os.mkfifo(control)
        control.chmod(0o644)
        with (
            open(control, "r+b", buffering=0) as fifo,
            subprocess.Popen(
                command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=linker_log
            ) as link,
        ):
            service = Path(__file__).with_name("service.sh")
            args = [service, str(length), pin, "measure" if measure else "law"]
            with subprocess.Popen(
                args,
                env=dict(os.environ, CONTROL=str(control)),
                stdin=link.stdout,
                stdout=subprocess.PIPE,
                stderr=service_log,
            ) as job:
                link.stdout.close()
                try:
                    require(link.wait() == 0, "linker failed")
                    if verify_link:
                        verify_link()
                    writeall(fifo.fileno(), b"LINKED01")
                    result = job.stdout.fileno()
                    require(readall(result, 8) == b"PINNED01", "custody")
                    print("pinned readback", pin, length)
                    batch = Batch(fifo.fileno(), result)
                    for mode, status in [(DENY_SEAL, 64), (FAULT, 73), (PAIR, 65)]:
                        batch.call(bytes(32), bytes(32), b"!", mode, (status,))
                    yield batch
                    writeall(fifo.fileno(), bytes(5))
                    require(
                        readall(result, 8) == b"REAPED01"
                        and not os.read(result, 1)
                        and job.wait() == 0,
                        "incomplete cleanup",
                    )
                finally:
                    fifo.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--length", required=True, type=int)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--scratch", required=True, type=Path)
    parser.add_argument("--measure", action="store_true")
    parser.add_argument("link", nargs=argparse.REMAINDER, help="-- LINKER [ARG ...]")
    args = parser.parse_args()
    if len(args.link) < 2 or args.link[0] != "--":
        parser.error("supply the offline link command after --")
    with linked_worker(
        args.link[1:], args.length, args.sha256, scratch=args.scratch, measure=args.measure
    ):
        pass


if __name__ == "__main__":
    main()
