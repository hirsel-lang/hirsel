"""Private Direct workspace transport. Only the compiler selects the production closure."""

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


def workspace(root, binding, digest):
    """Freeze manifests and production files from the verified P9 inventory.

    The projection supplies only paths to capture. Bindings, modules, test
    separation, entry and grants come from the captured documents in Direct.
    This subset admits direct member directories and direct source files.
    """
    return _files(root, binding, digest, False)


def standard_library(root, binding, digest):
    """Capture the full explicitly supplied std package in manifest order."""
    return _files(root, binding, digest, True)


def _files(root, binding, digest, standard):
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

    with tempfile.TemporaryDirectory() as tmp:
        reader = bootstrap.projection_command(Path(tmp), binding, digest)

        def project(kind, data):
            root_type = f"pkg_v1.{kind}"
            result = subprocess.run([*reader, root_type, "/dev/stdin"], input=data, capture_output=True)
            if result.returncode or result.stderr:
                raise bootstrap.Refused(f"{root_type} projection refused: {result.stderr[:300]!r}")
            row = json.loads(result.stdout)
            if row["root"] != root_type or row["version"] != 1:
                raise bootstrap.Refused(f"unexpected projection for {root_type}")
            return row["value"]

        directory_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
        base = os.open(root, directory_flags)
        try:
            if standard:
                package = project("Package", read(base, "hirsel.hcfg", "hirsel.hcfg"))
                for path, _ in package["sources"]:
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
                return files
            manifest = project("Workspace", read(base, "hirsel.hcfg", "hirsel.hcfg"))
            project("Lock", read(base, "hirsel.lock", "hirsel.lock"))
            for name in manifest["members"]:
                directory = os.open(component(name), directory_flags, dir_fd=base)
                try:
                    package = project("Package", read(directory, f"{name}/hirsel.hcfg", "hirsel.hcfg"))
                    for path, _ in package["sources"]:
                        read(directory, f"{name}/{path}", path)
                finally:
                    os.close(directory)
        finally:
            os.close(base)
    return files
