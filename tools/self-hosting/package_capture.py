"""Direct capture framing and the frozen toolchain inventory."""

import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from tools.compiler_cycle.errors import Refused


def capture(files):
    return b"".join(struct.pack("<I", len(field)) + field
                    for path, data in files.items() for field in (path.encode(), data))


STD_KIT_CORE = ('verify_hash', 'verify_field', 'verify_ecdsa', 'p256', 'p384',
                'verify_ed', 'ed25519', 'verify_rsa', 'rsa')


def std_kit(root):
    """std@1 as the Direct driver takes it: the std package in manifest order,
    the core verifiers its bound driver checks and the std.data decoder."""
    std = root / "core/std"
    manifest = (std / "hirsel.hcfg").read_bytes()
    listed = re.search(rb"\n    sources: \[\n(.*?)\n    \],\n", manifest, re.S)
    if listed is None:
        raise Refused("core/std/hirsel.hcfg has no sources list")
    files = {"hirsel.hcfg": manifest}
    for path in re.findall(rb'^        \("([^"]+)", "[^"]+"\),$', listed.group(1), re.M):
        files[path.decode()] = (std / path.decode()).read_bytes()
    files.update((f"core@1/{module}.hirsel", (root / "core/core" / f"{module}.hirsel").read_bytes())
                 for module in STD_KIT_CORE)
    decoder = {"source": "hirsel-source", "guest_eval": "hirsel-guest-eval"}
    glue = (root / "compiler/hirsel-guest-eval/data_image.hirsel").read_text()
    for line in re.findall(r"^// capture: (\S+)$", glue, re.M):
        package, _, file = line.split("/")
        files[f"data@1/{line}"] = (root / "compiler" / decoder[package] / file).read_bytes()
    return capture(files)


def compiler_member(command, workspace, member, generated):
    """Capture compiler workspace `member` as the Direct driver `command` plans it,
    taking each path in `generated` from there instead of the workspace."""

    def read(rel):
        if rel in generated:
            return generated[rel]
        path = workspace / rel
        if path.is_symlink() or not path.is_file():
            raise Refused(f"expected a regular workspace file: {path}")
        return path.read_bytes()

    def plan(files):
        raw = capture(files)
        proc = subprocess.run([*command, "capture-paths", "--package", member, hashlib.sha256(raw).hexdigest()],
                              input=raw, capture_output=True)
        if proc.returncode or proc.stderr:
            raise Refused(f"{member} capture-paths refused ({proc.returncode}): {proc.stderr[:300]!r}")
        lines = proc.stdout.decode("utf-8").splitlines()
        if not lines:
            raise Refused(f"{member} capture-paths returned empty output")
        return lines[0], lines[1:]

    files = {"hirsel.hcfg": read("hirsel.hcfg")}
    for expected in (("manifests",), ("sources", "sources std@1")):
        head, listed = plan(files)
        if head not in expected:
            raise Refused(f"{member} capture-paths returned unexpected header: {head!r}")
        for rel in listed:
            files[rel] = read(rel)
    return files


MAX_CAPTURE_BYTES = 128 << 20


def workspace_member(command, workspace, member, store):
    """Capture workspace `member` for a standalone build in the driver's two planning rounds
    (manifests, then sources), taking `@store/<root>` keys from `store/<2>/<62>`. Returns the
    capture and, when the plan asks for it, the std@1 kit."""
    files = {}

    def regular(path):
        if path.is_symlink() or not path.is_file():
            raise Refused(f"expected a regular file: {path}")
        return path.read_bytes()

    def plan(sources):
        raw = capture(files)
        if len(raw) > MAX_CAPTURE_BYTES:
            raise Refused(f"{member} capture exceeds {MAX_CAPTURE_BYTES} bytes")
        cmd = [*command, "capture-paths", "--package", member, hashlib.sha256(raw).hexdigest(), "--production",
               *(("--sources",) if sources else ())]
        proc = subprocess.run(cmd, input=raw, capture_output=True)
        if proc.returncode or proc.stderr:
            raise Refused(f"{member} capture-paths refused ({proc.returncode}): {proc.stderr[-300:]!r}")
        head, *paths = proc.stdout.decode("utf-8").splitlines() or [""]
        return head, paths

    files["hirsel.hcfg"] = regular(workspace / "hirsel.hcfg")
    head = ""
    for sources, expected in ((False, ("manifests",)), (True, ("sources", "sources std@1"))):
        head, paths = plan(sources)
        if head not in expected:
            raise Refused(f"{member} capture-paths returned unexpected header {head!r}")
        if not sources and not paths and (workspace / "hirsel.lock").exists():
            files["hirsel.lock"] = regular(workspace / "hirsel.lock")
        for rel in paths:
            if rel.startswith(("@archive/", "@toolchain/")):
                raise Refused(f"{member} plans `{rel}`; verification captures only workspace and store inputs")
            if re.fullmatch(r"@store/[0-9a-f]{64}", rel):
                key = rel[len("@store/"):]
                files[rel] = regular(store / key[:2] / key[2:])  # the compiler binds it by identity
            elif rel.startswith("@") or ".." in rel.split("/") or rel.startswith("/"):
                raise Refused(f"{member} plans a path outside its workspace: {rel}")
            else:
                files[rel] = regular(workspace / rel)
    std = std_kit(ROOT) if head == "sources std@1" else b""
    return capture(files), std


def sources_sha256(member, std, capture):
    """`package_sources_digest` of a package standalone request with evidence."""
    encoded = member.encode("utf-8")
    return hashlib.sha256(struct.pack("<I", len(encoded)) + encoded
                          + hashlib.sha256(std).digest() + hashlib.sha256(capture).digest()).hexdigest()


def standard_library(root, exporter, digest=None):
    """Capture the full explicitly supplied std package in manifest order."""
    files = {}
    remaining = 128 << 20  # Direct still checks the total request including its shell.

    def component(name):
        if not name or name in (".", "..") or "/" in name or "\x00" in name:
            raise Refused(f"expected a direct workspace component: {name!r}")
        return name

    def read(directory, path, name):
        nonlocal remaining
        if path in files:
            raise Refused(f"repeated workspace input: {path}")
        flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
        with os.fdopen(os.open(component(name), flags, dir_fd=directory), "rb") as stream:
            if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
                raise Refused(f"expected a regular file: {path}")
            remaining -= 8 + len(path.encode())
            if remaining < 0 or os.fstat(stream.fileno()).st_size > remaining:
                raise Refused("workspace exceeds Direct request limit")
            files[path] = stream.read(remaining + 1)
            remaining -= len(files[path])
            if remaining < 0:
                raise Refused("workspace exceeds Direct request limit")
        return files[path]

    directory_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    base = os.open(root, directory_flags)
    try:
        with tempfile.TemporaryDirectory():
            from tools.compiler_cycle.session import isolated_command
            reader = isolated_command(Path(exporter))
            manifest = read(base, "hirsel.hcfg", "hirsel.hcfg")
            result = subprocess.run([*reader, "pkg_v1.Package", "/dev/stdin"], input=manifest, capture_output=True)
            if result.returncode or result.stderr:
                raise Refused(f"std projection refused: {result.stderr[:300]!r}")
            row = json.loads(result.stdout)
            if row["root"] != "pkg_v1.Package" or row["version"] != 1:
                raise Refused("unexpected std projection")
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
