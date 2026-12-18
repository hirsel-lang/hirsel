"""Build compiler/hirsel-compiler for source-shell via the verified Hirsel development producer."""

import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle import development, producer, session
from tools.compiler_cycle.build_cache import NativeBuildCache

COMPILER_ROOT_LIMIT = 256 << 20
COMPILER_IMAGE_LIMIT = 20 << 20
_LOCK_ROW = re.compile(
    r'        \("([^"]+)", LockRow\(\n'
    r'            kind: Member\(\n'
    r'                version: "[^"]+",\n'
    r'                dir: "([^"]+)",\n'
    r'            \),\n'
    r'            edges: \[([^\]]*)\],\n'
    r'        \)\),\n',
)


def _capture(files):
    return b"".join(struct.pack("<I", len(field)) + field
                    for path, data in files.items() for field in (path.encode(), data))


def _compiler_lock_subset(workspace):
    lock_text = (workspace / "hirsel.lock").read_text(encoding="utf-8")
    rows = {}
    order = []
    target_id = None
    for match in _LOCK_ROW.finditer(lock_text):
        pkg_id, member_dir, raw_edges = match.groups()
        edges = re.findall(r'"([^"]+)"', raw_edges)
        rows[pkg_id] = (member_dir, edges, match.group(0))
        order.append(pkg_id)
        if member_dir == "hirsel-compiler":
            target_id = pkg_id
    if target_id is None:
        raise SystemExit("compiler/hirsel.lock missing member hirsel-compiler")
    needed = set()
    stack = [target_id]
    while stack:
        pkg_id = stack.pop()
        if pkg_id in needed:
            continue
        if pkg_id not in rows:
            raise SystemExit(f"compiler/hirsel.lock missing workspace member dependency {pkg_id}")
        needed.add(pkg_id)
        stack.extend(rows[pkg_id][1])
    selected = [pkg_id for pkg_id in order if pkg_id in needed]
    member_dirs = [rows[pkg_id][0] for pkg_id in selected]
    ws_hcfg = f'pkg_v1.Workspace(members: [{", ".join(json.dumps(d) for d in member_dirs)}])\n'.encode()
    ws_lock = (
        "// hirsel.lock: written by hirsel; do not edit.\n"
        "pkg_v1.Lock(\n"
        "    packages: [\n"
        + "".join(rows[pkg_id][2] for pkg_id in selected)
        + "    ],\n"
        ")\n"
    ).encode()
    return ws_hcfg, ws_lock


def build_compiler(work, *, root_limit=COMPILER_ROOT_LIMIT):
    """Build compiler/hirsel-compiler with the verified Hirsel development producer."""
    workspace = Path("compiler").resolve()
    dev_work = work / "dev-producer"
    dev_work.mkdir()
    dev_driver = dev_work / "dev-driver"
    with NativeBuildCache.open() as cache:
        producer.cached_driver(cache, workspace, dev_driver)
    loaded = development.open_development(dev_work)
    shell, descriptor = loaded["kit"]

    ws_hcfg, ws_lock = _compiler_lock_subset(workspace)
    files = {"hirsel.hcfg": ws_hcfg}

    def plan_round():
        raw = _capture(files)
        result = subprocess.run(
            [*session.isolated_command(dev_driver), "capture-paths", "--package", "hirsel-compiler",
             hashlib.sha256(raw).hexdigest()],
            input=raw, capture_output=True, env={},
        )
        if result.returncode or result.stderr:
            raise SystemExit(f"capture-paths failed ({result.returncode}): {result.stderr.decode(errors='replace')}")
        lines = result.stdout.decode().splitlines()
        if not lines:
            raise SystemExit("empty capture-paths reply for hirsel-compiler")
        return lines[0], lines[1:]

    head, paths = plan_round()
    if head != "manifests":
        raise SystemExit(f"unexpected manifest capture plan: {head!r}")
    for rel in paths:
        files[rel] = ws_lock if rel == "hirsel.lock" else (workspace / rel).read_bytes()
    head, paths = plan_round()
    if head != "sources":
        raise SystemExit(f"unexpected source capture plan: {head!r}")
    for rel in paths:
        files[rel] = (workspace / rel).read_bytes()

    manifest = files["hirsel-compiler/hirsel.hcfg"]
    if b"build:" in manifest or b"\n    program:" not in manifest:
        raise SystemExit("unexpected compiler/hirsel-compiler/hirsel.hcfg layout for root_limit binding")
    files["hirsel-compiler/hirsel.hcfg"] = manifest.replace(
        b"\n    program:",
        f"\n    build: Some(Build(root_limit: Some({root_limit}))),\n    program:".encode(),
        1,
    )
    raw = _capture(files)
    result = subprocess.run(
        [*session.isolated_command(dev_driver), "standalone", "--package", "hirsel-compiler",
         hashlib.sha256(raw).hexdigest(), "--shell", str(len(shell)), "--descriptor", descriptor],
        input=shell + raw, capture_output=True, env={},
    )
    if result.returncode or result.stderr or not result.stdout:
        raise SystemExit(f"Hirsel compiler build failed ({result.returncode}): {result.stderr.decode(errors='replace')}")
    if not result.stdout.startswith(b"\x7fELF") or len(result.stdout) > COMPILER_IMAGE_LIMIT:
        raise SystemExit(
            f"Hirsel compiler image invalid or exceeds {COMPILER_IMAGE_LIMIT}-byte budget ({len(result.stdout)})"
        )
    compiler = work / "compiler"
    partial = work / "compiler.partial"
    fd = os.open(partial, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o500)
    with os.fdopen(fd, "wb") as out:
        out.write(result.stdout)
    os.rename(partial, compiler)
    development.check_image(loaded["kit"], compiler, "source-shell compiler")
    return compiler
