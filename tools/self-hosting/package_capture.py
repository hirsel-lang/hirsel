"""Native capture framing and the frozen toolchain inventory."""

import hashlib
from pathlib import Path
import re
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from tools.compiler_cycle.errors import Refused


def capture(files):
    return b"".join(struct.pack("<I", len(field)) + field
                    for path, data in files.items() for field in (path.encode(), data))


STD_KIT_CORE = ('verify_hash', 'verify_field', 'verify_ecdsa', 'p256', 'p384',
                'verify_ed', 'ed25519', 'verify_rsa', 'rsa')


def std_files(root):
    """std@1 as the driver and every installed copy take it: the std package in manifest
    order, the core verifiers its bound driver checks and the std.data decoder."""
    std = root / "core/std"
    manifest = (std / "hirsel.hdata").read_bytes()
    listed = re.search(rb"\n    sources: \[\n(.*?)\n    \],\n", manifest, re.S)
    if listed is None:
        raise Refused("core/std/hirsel.hdata has no sources list")
    files = {"hirsel.hdata": manifest}
    for path in re.findall(rb'^        \("([^"]+)", "[^"]+"\),$', listed.group(1), re.M):
        files[path.decode()] = (std / path.decode()).read_bytes()
    files.update((f"core@1/{module}.hirsel", (root / "core/core" / f"{module}.hirsel").read_bytes())
                 for module in STD_KIT_CORE)
    decoder = {"source": "hirsel-source", "guest_eval": "hirsel-guest-eval"}
    glue = (root / "compiler/hirsel-guest-eval/data_image.hirsel").read_text()
    for line in re.findall(r"^// capture: (\S+)$", glue, re.M):
        package, _, file = line.split("/")
        files[f"data@1/{line}"] = (root / "compiler" / decoder[package] / file).read_bytes()
    return files


def std_kit(root):
    return capture(std_files(root))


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

    files["hirsel.hdata"] = regular(workspace / "hirsel.hdata")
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
