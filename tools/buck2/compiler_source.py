"""Workspace inputs and closed-manifest identity producer for compiler sources.

tools/buck2/compiler_source.py owns the canonical compiler source inventory:
the pins and extra directories of compiler_source.toml and the compiler's
crate closure (path dependencies, normal and build), excluding skipped crate
subdirectories, dot-entries, BUCK files and ignored names at any depth.
Buck2 resolves that closed inventory into an explicit sorted manifest of
logical paths and captured artifacts; this module validates and hashes only
that closed list without walking the filesystem.
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import re
import struct
import sys
import tomllib

try:
    from tools.lib import hcfg
except ModuleNotFoundError:
    _repo_root = pathlib.Path(__file__).resolve().parents[2]
    if (_repo_root / "tools/lib").is_dir():
        sys.path.insert(0, str(_repo_root))
        from tools.lib import hcfg
    else:
        hcfg = None

LISTS = "crates/hirsel-build-inputs/src/compiler_source.toml"
# The sources read by hirsel_build_inputs::operator_schema::generate.
OPERATOR_WIRE = [
    "core/programs/platform/operator.hirsel",
    "core/programs/platform/operator-cut-pin.hirsel",
    "core/core/places.hirsel",
    "core/programs/store/restore-plan.hirsel",
    "core/programs/store/restore-cut-output.hirsel",
    "core/programs/store/store-page-inventory.hirsel",
    "core/programs/runner/runner.hirsel",
    "core/programs/runner/runner-participating.hirsel",
    "core/programs/runner/runner-permissions.hirsel",
    "core/programs/runner/runner-startup.hirsel",
    "core/programs/runner/runner-local-status.hirsel",
    "core/programs/runner/runner-execution-history.hirsel",
    "core/programs/runner/runner-front-edge.hirsel",
    "core/programs/runner/runner-front-supervised.hirsel",
    "core/programs/runner/runner-wire-opening.hirsel",
    "core/std/http_origin.hirsel",
    "core/programs/runner/edge-policy-schema.hirsel",
]
PRODUCT = "tools/toolchain-dist/product.hcfg"
TOOLCHAIN_MANIFEST = "core/programs/toolchain-packages.hcfg"
SOURCE_DOMAIN = b"hirsel.compiler-source.v1"
IDENTITY_DOMAIN = b"hirsel.compiler-identity.v1"
DARWIN_TARGET = "aarch64-apple-darwin"
_BYTE_ARRAY = r"\[\s*([0-9,\s]+?)\s*\]"
_COMMON_RE = re.compile(rf"const COMMON_DIGEST: \[u8; 32\] = {_BYTE_ARRAY};")
_DARWIN_BLOCK_RE = re.compile(r"const DARWIN_DIGESTS: &\[\(&str, \[u8; 32\]\)\] = &\[(.*?)\];", re.S)
_DARWIN_ROW_RE = re.compile(rf'\(\s*"([^"]+)"\s*,\s*{_BYTE_ARRAY}\s*\)')


def toolchain_packages(reads, root: pathlib.Path) -> list[str]:
    path = root / TOOLCHAIN_MANIFEST
    reads.bytes(path)
    return hcfg.read(path, "toolchain_v1.Packages")["packages"]


def lists(reads, root: pathlib.Path) -> tuple[list[str], list[str], list[str], list[str]]:
    """compiler_source.toml's pins, extra, skipped and ignored lists."""
    table = tomllib.loads(reads.text(root / LISTS))
    return table["pins"], table["extra"], table["skipped"], table["ignored"]


def closure(root: pathlib.Path, start: str, nodes: dict, packages: dict, members) -> list[str]:
    """The workspace crates `start` compiles from, as repository paths."""
    by_dir = {
        pathlib.Path(packages[m]["manifest_path"]).parent.resolve(): m
        for m in members
    }
    seen, pending = set(), [start]
    while pending:
        member = pending.pop()
        if member in seen:
            continue
        seen.add(member)
        pending.extend(dep["pkg"] for dep in nodes[member]["deps"]
                       if dep["pkg"] in members and any(k["kind"] in (None, "build") for k in dep["dep_kinds"]))
        for dep in packages[member].get("dependencies", ()):
            if dep.get("kind") in (None, "build") and dep.get("path"):
                target = by_dir.get(pathlib.Path(dep["path"]).resolve())
                if target is not None:
                    pending.append(target)
    return sorted(str(pathlib.Path(packages[m]["manifest_path"]).parent.relative_to(root)) for m in seen)


def bundle_inputs(reads, root: pathlib.Path):
    """The source inventories the bundled crate reads."""
    reads.bytes(root / PRODUCT)
    directories = set(toolchain_packages(reads, root))
    helpers = hcfg.product(root / PRODUCT)["helpers"]
    directories.update(helper["package"] for helper in helpers.values() if "package" in helper)
    std_manifest = "core/std/hirsel.hcfg"
    reads.bytes(root / std_manifest)
    sources = hcfg.read(root / std_manifest, "pkg_v1.Package")["sources"]
    paths = [
        "core/core/**/*.hirsel",
        std_manifest,
        TOOLCHAIN_MANIFEST,
        "core/programs/runner/frame-schema.bin",
        "core/vendor/**",
    ]
    paths.extend(f"core/programs/{name}/hirsel.hcfg" for name in sorted(directories))
    paths.extend(f"core/std/{file}" for file, _ in sources)
    return paths, ["core/core/tests/**", "core/std/tests/**"], {PRODUCT: "//tools/toolchain-dist:product.hcfg"}


def identity_inputs(reads, root: pathlib.Path, start: str, nodes: dict, packages: dict, members):
    """The closed compiler source inventory, with explicit filegroups at nested Buck boundaries."""
    pins, extra, skipped, ignored = lists(reads, root)
    roots = closure(root, start, nodes, packages, members) + extra
    globs = [path for path in pins if path != PRODUCT] + [f"{r}/**" for r in roots]
    exclude = [f"{r}/{skip}/**" for r in roots for skip in skipped]
    exclude += [f"{r}/**/{name}{tail}" for r in roots for name in ignored for tail in ("", "/**")]
    exclude += [f"{r}/{tail}" for r in roots for tail in ("BUCK", "**/BUCK")]
    files = {PRODUCT: "//tools/toolchain-dist:product.hcfg"}
    groups = {}
    for r in roots:
        for package in reads.glob(root / r, "**/BUCK"):
            directory = str(package.parent.relative_to(root))
            groups[directory] = f"//{directory}:compiler-source"
    return globs, exclude, files, groups


def _ignores(pattern: str, name: str) -> bool:
    return name.endswith(pattern[1:]) if pattern.startswith("*") else name == pattern


def _validate_logical_path(path: str, ignored: list[str]) -> None:
    if not isinstance(path, str) or not path or path.startswith("/") or path.endswith("/") or "\\" in path or "\0" in path:
        raise ValueError(f"invalid compiler source path: {path!r}")
    for part in path.split("/"):
        if not part or part.startswith(".") or part == "BUCK" or any(_ignores(pat, part) for pat in ignored):
            raise ValueError(f"forbidden compiler source path segment in {path!r}")


def _parse_bytes32(raw: str, label: str) -> bytes:
    parts = [token.strip() for token in raw.split(",") if token.strip()]
    if len(parts) != 32:
        raise ValueError(f"{label}: expected 32 bytes, found {len(parts)}")
    values = []
    for token in parts:
        value = int(token, 10)
        if not 0 <= value <= 255:
            raise ValueError(f"{label}: byte out of range: {value}")
        values.append(value)
    return bytes(values)


def parse_bundled_digests(core_sources_path: pathlib.Path) -> tuple[bytes, bytes]:
    """Extract COMMON_DIGEST and the registered Darwin digest from hirsel-bundled's core_sources.rs."""
    text = core_sources_path.read_text(encoding="utf-8")
    common_matches = _COMMON_RE.findall(text)
    if len(common_matches) != 1:
        raise ValueError(f"{core_sources_path}: expected 1 COMMON_DIGEST, found {len(common_matches)}")
    common = _parse_bytes32(common_matches[0], "COMMON_DIGEST")
    darwin_blocks = _DARWIN_BLOCK_RE.findall(text)
    if len(darwin_blocks) != 1:
        raise ValueError(f"{core_sources_path}: expected 1 DARWIN_DIGESTS block, found {len(darwin_blocks)}")
    darwin = {}
    for triple, raw in _DARWIN_ROW_RE.findall(darwin_blocks[0]):
        if triple in darwin:
            raise ValueError(f"{core_sources_path}: duplicate DARWIN_DIGESTS entry for {triple}")
        darwin[triple] = _parse_bytes32(raw, f"DARWIN_DIGESTS[{triple}]")
    if DARWIN_TARGET not in darwin:
        raise ValueError(f"{core_sources_path}: missing DARWIN_DIGESTS entry for {DARWIN_TARGET}")
    return common, darwin[DARWIN_TARGET]


def hash_manifest(manifest_path: pathlib.Path, lists_path: pathlib.Path) -> bytes:
    """Hash the Buck-supplied closed, sorted manifest without walking the filesystem."""
    table = tomllib.loads(lists_path.read_text(encoding="utf-8"))
    pins = table["pins"]
    ignored = table["ignored"]
    entries = json.loads(manifest_path.read_text(encoding="utf-8"))
    if not isinstance(entries, list) or not entries:
        raise ValueError("compiler source manifest must be a non-empty list")
    digest = hashlib.sha256(SOURCE_DOMAIN)
    previous = None
    seen = set()
    for row in entries:
        if not isinstance(row, list) or len(row) != 2 or not all(isinstance(v, str) and v for v in row):
            raise ValueError(f"malformed compiler source manifest entry: {row!r}")
        logical, actual = row
        _validate_logical_path(logical, ignored)
        if previous is not None and logical <= previous:
            raise ValueError(f"compiler source manifest not strictly sorted/unique at {logical!r} after {previous!r}")
        previous = logical
        seen.add(logical)
        actual_path = pathlib.Path(actual)
        if not actual_path.is_file():
            raise ValueError(f"compiler source input missing or not a file: {logical} -> {actual}")
        data = actual_path.read_bytes()
        logical_bytes = logical.encode("utf-8")
        digest.update(struct.pack("<Q", len(logical_bytes)))
        digest.update(logical_bytes)
        digest.update(struct.pack("<Q", len(data)))
        digest.update(data)
    missing_pins = sorted(set(pins) - seen)
    if missing_pins:
        raise ValueError(f"compiler source manifest missing pinned inputs: {', '.join(missing_pins)}")
    return digest.digest()


def write_identity(
    manifest_path: pathlib.Path,
    lists_path: pathlib.Path,
    operator_wire_dir: pathlib.Path,
    bundled_dir: pathlib.Path,
    checker_out: pathlib.Path,
    darwin_out: pathlib.Path,
) -> None:
    source = hash_manifest(manifest_path, lists_path)
    operator_wire_path = operator_wire_dir / "operator_wire.rs"
    if not operator_wire_path.is_file():
        raise ValueError(f"missing operator_wire.rs: {operator_wire_path}")
    operator_wire = operator_wire_path.read_bytes()
    if not operator_wire:
        raise ValueError(f"empty operator_wire.rs: {operator_wire_path}")
    op_digest = hashlib.sha256(operator_wire).digest()
    common_bundle, darwin_bundle = parse_bundled_digests(bundled_dir / "core_sources.rs")
    checker_out.write_bytes(hashlib.sha256(IDENTITY_DOMAIN + source + op_digest + common_bundle).digest())
    darwin_out.write_bytes(hashlib.sha256(IDENTITY_DOMAIN + source + op_digest + darwin_bundle).digest())


def write_x86_closure(evidence_path: pathlib.Path, out_path: pathlib.Path) -> None:
    if not evidence_path.is_file():
        raise ValueError(f"missing foreign x86 closure evidence: {evidence_path}")
    text = evidence_path.read_text(encoding="utf-8")
    if len(text) != 64 or not all(ch in "0123456789abcdefABCDEF" for ch in text):
        raise ValueError(f"malformed foreign x86 closure digest ({len(text)} chars): {evidence_path}")
    out_path.write_bytes(bytes.fromhex(text))


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) == 7 and args[0] == "--identity":
        write_identity(*(pathlib.Path(p) for p in args[1:]))
        return 0
    if len(args) == 3 and args[0] == "--x86-closure":
        write_x86_closure(pathlib.Path(args[1]), pathlib.Path(args[2]))
        return 0
    raise SystemExit("usage: compiler_source.py --identity <manifest> <lists> <op_wire_dir> <bundled_dir> <checker_out> <darwin_out> | --x86-closure <evidence> <out>")


if __name__ == "__main__":
    raise SystemExit(main())
