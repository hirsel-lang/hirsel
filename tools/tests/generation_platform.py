"""Exercise the private startup operations inside an isolated installation."""

import os
from pathlib import Path
import subprocess
import tempfile

from tools.compiler_cycle import session


def reads_only_the_running_image(test):
    image = Path(os.environ["HIRSEL_GENERATION_PLATFORM"]).resolve(strict=True).read_bytes()
    marker = b"HIRSEL-REL-TAG\0\x01"
    test.assertEqual(image.count(marker), 1)
    at = image.index(marker) + len(marker)
    test.assertEqual(image[at:at + 128], bytes(128))
    managed = "/devroot/toolchains/v1/x86_64-unknown-linux-gnu/hash/hirsel"
    for path, prefix, denied, slot in (
        ("/hirsel", "", "/devroot", bytes(128)),
        ("/bin/hirsel", "/", "/devroot", bytes(128)),
        ("/devroot/hirsel (deleted)", "", "/", b"1.2.3".ljust(128, b"\0")),
        ("/devroot/unlink", "", "/", b"1\0bad".ljust(128, b"\0")),
        ("/devroot/bin/hirsel", "/devroot", "/", b"!" * 128),
        ("/devroot/libexec/hirsel/pack_host", "/devroot", "/devroot/libexec", bytes(128)),
        ("/devroot/bin2/hirsel", "", "/devroot", bytes(128)),
        ("/devroot/libexec/other/child", "", "/devroot", bytes(128)),
        (managed, "/devroot", "/devroot/toolchains", bytes(128)),
        (managed.replace("x86_64", "aarch64"), "", "/devroot", bytes(128)),
        (managed.replace("toolchains", "other"), "", "/devroot", bytes(128)),
        (managed + "2", "", "/devroot", bytes(128)),
    ):
        with test.subTest(path=path), tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / path.removeprefix("/devroot/").lstrip("/")
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(image[:at] + slot + image[at + 128:])
            target.chmod(0o500)
            command = [*session._isolation(), "--proc", "/proc", "--bind", tmp, "/devroot"]
            if not path.startswith("/devroot/"):
                command.extend(["--ro-bind", target, path])
            command.extend(["--symlink", path, "/alias", "--", "/alias", "facts", path, prefix, denied])
            test.assertEqual(subprocess.check_output(command, env={}, timeout=10), slot)


def inherits_only_the_held_lease(test):
    image = Path(os.environ["HIRSEL_GENERATION_PLATFORM"]).resolve(strict=True)
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        (home / "lease").touch(mode=0o644)
        (home / "receipt").touch(mode=0o644)
        (home / "link").symlink_to("lease")
        os.mkfifo(home / "fifo")
        executable = "/manager/toolchains/v1.0.0/x86_64-unknown-linux-gnu/archive/hirsel"
        command = [*session._isolation(), "--proc", "/proc", "--bind", home, "/manager",
                   "--ro-bind", image, executable, "--symlink", executable, "/alias",
                   "--", "/alias"]
        subprocess.run(command, env={}, check=True, timeout=10)
