"""Static private Linux entry exercised by the compiler-cycle laws."""

import array
import atexit
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import tempfile

from tools.compiler_cycle import session


ROOT = Path(__file__).resolve().parents[2]
_LAWS = {
    "HIRSEL_CHECKER_ENTRY": (["tools/self-hosting/checker-x86_64.s", "tools/tests/checker-probe-x86_64.s"],
                             ["-nostdlib", "-static", "-I{include}"]),
    "HIRSEL_CHECKER_FILES": (["tools/self-hosting/checker-files-x86_64.s", "tools/tests/checker-files.c"],
                             ["-Wall", "-Werror", "-O2"]),
    "HIRSEL_GENERATION_PLATFORM": (["tools/self-hosting/checker-files-x86_64.s", "tools/self-hosting/generation-x86_64.s",
                                    "tools/tests/generation-platform.c"], ["-Wall", "-Werror", "-O2"]),
}
_built: dict[str, Path] = {}


def law_image(variable: str) -> Path:
    """The Buck-built probe named by `variable`, or the same probe linked here from its checked-in sources."""
    if supplied := os.environ.get(variable):
        return Path(supplied).resolve(strict=True)
    if variable not in _built:
        work = Path(tempfile.mkdtemp(prefix="checker-law-"))
        atexit.register(shutil.rmtree, work, ignore_errors=True)
        (work / "receive_right.inc").write_bytes(
            (ROOT / "crates/hirsel-core-layout/src/stack/receive_right.inc").read_bytes())
        sources, flags = _LAWS[variable]
        clang = os.path.join(os.environ.get("LLD_DIR", "/usr/lib/llvm-21/bin"), "clang")
        subprocess.run([clang, "-fuse-ld=lld", *(flag.format(include=work) for flag in flags), "-Wl,-z,noexecstack",
                        *(str(ROOT / source) for source in [*sources, "tools/self-hosting/checker-stat-x86_64.s"]),
                        "-o", str(work / "probe")], check=True)
        _built[variable] = work / "probe"
    return _built[variable]


def entry() -> Path:
    return law_image("HIRSEL_CHECKER_ENTRY")


def refusals(test):
    with tempfile.TemporaryDirectory() as tmp:
        area = Path(tmp)
        image = entry()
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
