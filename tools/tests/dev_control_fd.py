"""Run on the target host with a pinned Direct client and synthetic inputs.
Usage: python3 -B tools/tests/dev_control_fd.py CLIENT SHA256
"""
import fcntl
import hashlib
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "self-hosting"))
import cli_dev_control_laws as laws


def exercise(image, work):
    project = work / "project"
    project.mkdir(mode=0o700)
    alias = work / "alias"
    alias.symlink_to(project, target_is_directory=True)
    state = project / ".hirsel-dev"
    state.mkdir(mode=0o700)
    runtime = work / "runtime"
    runtime.mkdir(mode=0o700)
    st = project.stat()
    canonical = os.fsencode(project.resolve())
    leaf = laws.expected_socket_name(canonical, st.st_dev, st.st_ino)

    def invoke(args, *, where=project, held=True):
        return subprocess.run([image, *args], cwd=where, env={}, pass_fds=(8,) if held else (),
                              input=b"", capture_output=True, timeout=15)

    def link(**kwargs):
        return invoke(["--json", "dev link open"], **kwargs)

    fd = os.open(runtime, os.O_RDONLY | os.O_DIRECTORY)
    if fd != 8:
        copy = fcntl.fcntl(fd, fcntl.F_DUPFD, 8)
        os.close(fd)
        if copy != 8:
            os.close(copy)
            raise RuntimeError("fd 8 already in use")
        os.set_inheritable(8, False)
    try:
        with laws.UnixServer(runtime / leaf, lambda req, idx: b'{"address":"127.0.0.1:11"}') as server:
            for cwd in (project, alias):
                result = laws.assert_envelope_ok(link(where=cwd), "dev link open", "Link")
                assert result["target"]["directory"] == os.fsdecode(canonical)
            for mode in (0o701, 0o750, 0o777):
                state.chmod(mode)
                laws.assert_envelope_err(link(), "dev link open", 1, "denied", "negative")
            state.rmdir()
            state.symlink_to(runtime, target_is_directory=True)
            assert link().returncode == 1
            state.unlink()
            state.write_bytes(b"file")
            assert link().returncode == 1
            state.unlink()
            assert link(held=False).returncode == 103
            assert server.requests() == [(b"link open", True)] * 2
        for wrong in (laws.expected_socket_name(canonical, st.st_dev, st.st_ino + 1),
                      laws.expected_socket_name(canonical, st.st_dev + 1, st.st_ino),
                      laws.expected_socket_name(canonical + b"x", st.st_dev, st.st_ino)):
            with laws.UnixServer(runtime / wrong, lambda req, idx: b'{"address":"127.0.0.1:11"}') as server:
                laws.assert_envelope_err(link(), "dev link open", 75, "unavailable", "blocked")
                assert not server.requests()
        print("fd 8, canonical alias, owner-only mode, kind, wrong device/inode/path, missing fd passed", flush=True)
        laws.check_six_commands(invoke, runtime, leaf, "inherited", include_stop_timeout=False)
    finally:
        os.close(8)


if __name__ == "__main__":
    image = Path(sys.argv[1]).resolve(strict=True)
    if hashlib.sha256(image.read_bytes()).hexdigest() != sys.argv[2]:
        sys.exit("client image changed")
    print(platform.system(), platform.machine(), platform.mac_ver()[0] or platform.release(), sys.argv[2])
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        exercise(image, Path(tmp).resolve())
