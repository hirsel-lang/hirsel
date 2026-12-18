"""Static private Linux entry exercised by the compiler-cycle laws."""

import array
import os
from pathlib import Path
import socket
import struct
import subprocess
import tempfile

from tools.compiler_cycle import session


def link(directory: Path) -> Path:
    leaves = Path(__file__).resolve().parents[1] / "self-hosting"
    objects = []
    for source in (leaves / "checker-x86_64.s", leaves / "checker-stat-x86_64.s",
                   Path(__file__).with_name("checker-probe-x86_64.s")):
        obj = directory / (source.stem + ".o")
        subprocess.run(["as", "--64", "-o", obj, source], check=True)
        objects.append(obj)
    image = directory / "entry"
    subprocess.run(["ld", "-static", "-z", "noexecstack", "-o", image, *objects], check=True)
    return image


def refusals(test):
    with tempfile.TemporaryDirectory() as tmp:
        area = Path(tmp)
        image = link(area)
        root = area / "root"
        root.mkdir(mode=0o700)
        st = root.stat()
        expected = struct.pack("<QQ", st.st_dev, st.st_ino)

        def attempt(*, marker=b"D", count=1, identity=expected, late=False, credentials=False,
                    path=root, packet=False, unlink=False):
            parent, child = socket.socketpair(type=socket.SOCK_SEQPACKET if packet else socket.SOCK_STREAM)
            with parent, child:
                parent.settimeout(5)
                if credentials:
                    child.setsockopt(socket.SOL_SOCKET, socket.SO_PASSCRED, 1)
                with subprocess.Popen(session.isolated_command(image), stdin=child,
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
                    child.close()
                    try:
                        test.assertEqual(parent.recv(1), b"R")
                        fd = os.open(path, os.O_RDONLY | os.O_CLOEXEC)
                        try:
                            rights = [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array("i", [fd] * count))]
                            if unlink:
                                path.rmdir()
                            if marker or packet:
                                parent.sendmsg([marker], rights if count else [])
                            if marker == b"D" and count == 1 and not credentials:
                                if late:
                                    parent.sendall(expected)
                                    test.assertEqual(parent.recv(1), b"A")
                                    parent.sendmsg([b"session v1\nrequest check 0\n"], rights)
                                elif identity is None:
                                    parent.sendmsg([expected], rights)
                                else:
                                    parent.sendall(identity)
                        finally:
                            os.close(fd)
                        parent.shutdown(socket.SHUT_WR)
                        output, error = proc.communicate(timeout=5)
                        test.assertEqual((proc.returncode, output, error), (103, b"", b""))
                    finally:
                        if proc.poll() is None:
                            proc.kill()

        for vector in (dict(marker=b""), dict(marker=b"", packet=True), dict(marker=b"?"),
                       dict(marker=b"DD", packet=True),
                       dict(count=0), dict(count=2), dict(count=8), dict(credentials=True),
                       dict(identity=expected[:-1]), dict(identity=None), dict(late=True),
                       dict(identity=struct.pack("<QQ", st.st_dev ^ 1, st.st_ino)),
                       dict(identity=struct.pack("<QQ", st.st_dev, st.st_ino ^ 1))):
            with test.subTest(vector=vector):
                attempt(**vector)
        other = area / "other"
        other.mkdir(mode=0o700)
        attempt(path=other)
        attempt(path=other, identity=struct.pack("<QQ", other.stat().st_dev, other.stat().st_ino), unlink=True)
        file = area / "file"
        file.touch(mode=0o700)
        attempt(path=file, identity=struct.pack("<QQ", file.stat().st_dev, file.stat().st_ino))
        root.chmod(0o755)
        attempt()
