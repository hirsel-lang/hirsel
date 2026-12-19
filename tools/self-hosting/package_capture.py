"""Direct capture framing and the frozen toolchain inventory."""

import hashlib
import json
import os
from pathlib import Path
import stat
import struct
import subprocess
import tempfile

import bootstrap


def capture(files):
    return b"".join(struct.pack("<I", len(field)) + field
                    for path, data in files.items() for field in (path.encode(), data))


def compiler_member(command, workspace, member, generated):
    """Capture compiler workspace `member` as the Direct driver `command` plans it,
    taking each path in `generated` from there instead of the workspace."""

    def read(rel):
        if rel in generated:
            return generated[rel]
        path = workspace / rel
        if path.is_symlink() or not path.is_file():
            raise bootstrap.Refused(f"expected a regular workspace file: {path}")
        return path.read_bytes()

    def plan(files):
        raw = capture(files)
        proc = subprocess.run([*command, "capture-paths", "--package", member, hashlib.sha256(raw).hexdigest()],
                              input=raw, capture_output=True)
        if proc.returncode or proc.stderr:
            raise bootstrap.Refused(f"{member} capture-paths refused ({proc.returncode}): {proc.stderr[:300]!r}")
        lines = proc.stdout.decode("utf-8").splitlines()
        if not lines:
            raise bootstrap.Refused(f"{member} capture-paths returned empty output")
        return lines[0], lines[1:]

    files = {"hirsel.hcfg": read("hirsel.hcfg")}
    for expected in (("manifests",), ("sources", "sources std@1")):
        head, listed = plan(files)
        if head not in expected:
            raise bootstrap.Refused(f"{member} capture-paths returned unexpected header: {head!r}")
        for rel in listed:
            files[rel] = read(rel)
    return files


def standard_library(root, exporter, digest=None):
    """Capture the full explicitly supplied std package in manifest order."""
    files = {}
    remaining = 16 << 20  # Direct still checks the total request including its shell.

    def component(name):
        if not name or name in (".", "..") or "/" in name or "\x00" in name:
            raise bootstrap.Refused(f"expected a direct workspace component: {name!r}")
        return name

    def read(directory, path, name):
        nonlocal remaining
        if path in files:
            raise bootstrap.Refused(f"repeated workspace input: {path}")
        flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
        with os.fdopen(os.open(component(name), flags, dir_fd=directory), "rb") as stream:
            if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
                raise bootstrap.Refused(f"expected a regular file: {path}")
            remaining -= 8 + len(path.encode())
            if remaining < 0 or os.fstat(stream.fileno()).st_size > remaining:
                raise bootstrap.Refused("workspace exceeds Direct request limit")
            files[path] = stream.read(remaining + 1)
            remaining -= len(files[path])
            if remaining < 0:
                raise bootstrap.Refused("workspace exceeds Direct request limit")
        return files[path]

    directory_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    base = os.open(root, directory_flags)
    try:
        with tempfile.TemporaryDirectory() as tmp:
            if digest is None:
                from tools.compiler_cycle.session import isolated_command
                reader = isolated_command(Path(exporter))
            else:
                reader = bootstrap.projection_command(Path(tmp), Path(exporter), digest)
            manifest = read(base, "hirsel.hcfg", "hirsel.hcfg")
            result = subprocess.run([*reader, "pkg_v1.Package", "/dev/stdin"], input=manifest, capture_output=True)
            if result.returncode or result.stderr:
                raise bootstrap.Refused(f"std projection refused: {result.stderr[:300]!r}")
            row = json.loads(result.stdout)
            if row["root"] != "pkg_v1.Package" or row["version"] != 1:
                raise bootstrap.Refused("unexpected std projection")
        for path, _ in row["value"]["sources"]:
            *parents, leaf = path.split("/")
            directory = os.dup(base)
            try:
                for part in parents:
                    child = os.open(component(part), directory_flags, dir_fd=directory)
                    os.close(directory)
                    directory = child
                read(directory, path, leaf)
            finally:
                os.close(directory)
    finally:
        os.close(base)
    return files
