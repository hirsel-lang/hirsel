"""Discover and stage Buck2 mapped_srcs and config projections for Mac Cargo builds."""

import ast
import hashlib
from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
RUST_RULES = ROOT / "tools/buck2/rust_rules.bzl"
CONFIG_PROJECTIONS = Path(".buck2/config-projections.json")
MAPPED_SRCS_ENV = "HIRSEL_MAC_MAPPED_SRCS"
PROJECTIONS_ENV = "HIRSEL_CONFIG_PROJECTIONS"
DATA_DECODE_COMPONENT_REL = "crates/hirsel-core-rt/libhirsel_data_decode_component.a"
DATA_DECODE_COMPONENT_TARGET = "root//:hirsel-data-decode-component[aarch64-apple-darwin]"
DATA_DECODE_COMPONENT_ENV = "HIRSEL_DATA_DECODE_COMPONENT"
RELEASE_ZSTD = "libhirsel_release_zstd.a"
RELEASE_ZSTD_TARGET = "root//:hirsel-release-zstd-component[aarch64-apple-darwin]"
RELEASE_ZSTD_ENV = "HIRSEL_RELEASE_ZSTD_COMPONENT"


def source_commit(checkout):
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=checkout, text=True).strip()


def release_identity(checkout, path):
    if path.name != RELEASE_ZSTD or path.is_symlink() or not _nonempty_file(path):
        raise SystemExit(f"Missing release codec archive: {path}")
    commit = source_commit(checkout)
    with path.open("rb") as archive:
        digest = hashlib.file_digest(archive, "sha256").hexdigest()
    return {"source": commit, "target": RELEASE_ZSTD_TARGET, "sha256": digest}


def checked_release_archive(checkout, path):
    identity = release_identity(checkout, path)
    manifest = path.with_suffix(".json")
    if manifest.is_symlink() or not manifest.is_file() or json.loads(manifest.read_bytes()) != identity:
        raise SystemExit(f"Stale or mismatched release codec archive: {path}")
    return path.resolve(strict=True)


class _Unresolved(Exception):
    pass


class _TableLookup:
    def __init__(self, key_var, table):
        self.key_var = key_var
        self.table = table


def _bind_target(target, value, env):
    if isinstance(target, ast.Name):
        env[target.id] = value
        return
    if isinstance(target, (ast.Tuple, ast.List)):
        items = list(value)
        if len(items) != len(target.elts):
            raise _Unresolved
        for subtarget, item in zip(target.elts, items):
            _bind_target(subtarget, item, env)
        return
    raise _Unresolved


def _iter_generators(generators, env):
    if not generators:
        yield env
        return
    gen, *rest = generators
    iterable = _eval_starlark(gen.iter, env)
    for item in iterable:
        next_env = dict(env)
        _bind_target(gen.target, item, next_env)
        if all(_eval_starlark(cond, next_env) for cond in gen.ifs):
            yield from _iter_generators(rest, next_env)


def _eval_call(node, env):
    if isinstance(node.func, ast.Name) and node.func.id == "select" and len(node.args) == 1:
        branches = _eval_starlark(node.args[0], env)
        if not isinstance(branches, dict):
            raise _Unresolved
        if "DEFAULT" in branches:
            return branches["DEFAULT"]
        merged = {}
        for value in branches.values():
            if isinstance(value, dict):
                merged.update(value)
        return merged
    if isinstance(node.func, ast.Attribute):
        method = node.func.attr
        if method == "get" and isinstance(node.func.value, ast.Name) and node.func.value.id == "attrs":
            if node.args and _eval_starlark(node.args[0], env) == "mapped_srcs":
                return _eval_starlark(node.args[1], env) if len(node.args) > 1 else {}
            raise _Unresolved
        receiver = _eval_starlark(node.func.value, env)
        if isinstance(receiver, dict) and method == "get" and 1 <= len(node.args) <= 2:
            try:
                key = _eval_starlark(node.args[0], env)
            except _Unresolved:
                if isinstance(node.args[0], ast.Name):
                    return _TableLookup(node.args[0].id, receiver)
                raise
            default = _eval_starlark(node.args[1], env) if len(node.args) == 2 else None
            return receiver.get(key, default)
        if isinstance(receiver, str) and method in (
            "removeprefix", "removesuffix", "split", "rsplit", "replace", "join", "format", "strip", "lstrip", "rstrip",
        ):
            args = [_eval_starlark(arg, env) for arg in node.args]
            kwargs = {kw.arg: _eval_starlark(kw.value, env) for kw in node.keywords if kw.arg is not None}
            return getattr(receiver, method)(*args, **kwargs)
    raise _Unresolved


def _eval_starlark(node, env):
    if isinstance(node, ast.Constant):
        return node.value
    if isinstance(node, ast.Name):
        if node.id in env:
            return env[node.id]
        raise _Unresolved
    if isinstance(node, ast.List):
        return [_eval_starlark(elt, env) for elt in node.elts]
    if isinstance(node, ast.Tuple):
        return tuple(_eval_starlark(elt, env) for elt in node.elts)
    if isinstance(node, ast.Dict):
        result = {}
        for key, value in zip(node.keys, node.values):
            if key is None:
                result.update(_eval_starlark(value, env))
            else:
                result[_eval_starlark(key, env)] = _eval_starlark(value, env)
        return result
    if isinstance(node, ast.BinOp):
        left = _eval_starlark(node.left, env)
        right = _eval_starlark(node.right, env)
        if isinstance(node.op, ast.Add):
            return left + right
        if isinstance(node.op, ast.BitOr) and isinstance(left, dict) and isinstance(right, dict):
            return left | right
        raise _Unresolved
    if isinstance(node, ast.Subscript):
        value = _eval_starlark(node.value, env)
        if isinstance(node.slice, ast.Slice):
            lower = None if node.slice.lower is None else _eval_starlark(node.slice.lower, env)
            upper = None if node.slice.upper is None else _eval_starlark(node.slice.upper, env)
            step = None if node.slice.step is None else _eval_starlark(node.slice.step, env)
            return value[slice(lower, upper, step)]
        return value[_eval_starlark(node.slice, env)]
    if isinstance(node, ast.ListComp):
        return [_eval_starlark(node.elt, gen_env) for gen_env in _iter_generators(node.generators, env)]
    if isinstance(node, ast.DictComp):
        return {
            _eval_starlark(node.key, gen_env): _eval_starlark(node.value, gen_env)
            for gen_env in _iter_generators(node.generators, env)
        }
    if isinstance(node, ast.Call):
        return _eval_call(node, env)
    raise _Unresolved


def _canonical_target(target):
    return f"root{target}" if target.startswith("//") else target


def _is_repo_source_target(target, dest):
    stripped = target.removeprefix("root")
    if not stripped.startswith("//") or "[" in stripped or ":" not in stripped:
        return False
    package, name = stripped[2:].split(":", 1)
    source_path = f"{package}/{name}" if package else name
    return source_path == dest


def _record_mapping(mapping, out, *, generated_only):
    if not isinstance(mapping, dict):
        return
    for raw_target, raw_dest in mapping.items():
        if not isinstance(raw_target, str) or not isinstance(raw_dest, str):
            continue
        dest = Path(raw_dest)
        if not raw_dest or dest.is_absolute() or ".." in dest.parts:
            raise SystemExit(f"Invalid mapped_srcs destination path: {raw_dest!r}")
        target = _canonical_target(raw_target)
        if generated_only and _is_repo_source_target(target, raw_dest):
            continue
        previous = out.get(raw_dest)
        if previous is not None and previous != target:
            raise SystemExit(
                f"Conflicting Buck2 mapped_srcs targets for {raw_dest}: {previous} vs {target}"
            )
        out[raw_dest] = target


def _is_mapped_srcs_subscript(node):
    return (
        isinstance(node, ast.Subscript)
        and isinstance(node.slice, ast.Constant)
        and node.slice.value == "mapped_srcs"
    )


def _scan_calls(node, env, out, *, generated_only):
    for child in ast.walk(node):
        if not isinstance(child, ast.Call):
            continue
        if (
            isinstance(child.func, ast.Attribute)
            and child.func.attr == "update"
            and _is_mapped_srcs_subscript(child.func.value)
            and len(child.args) == 1
        ):
            try:
                _record_mapping(_eval_starlark(child.args[0], env), out, generated_only=generated_only)
            except _Unresolved:
                pass
        for kw in child.keywords:
            if kw.arg == "mapped_srcs":
                try:
                    _record_mapping(_eval_starlark(kw.value, env), out, generated_only=generated_only)
                except _Unresolved:
                    pass


def _collect_mapped_srcs(stmts, env, out, *, generated_only):
    local = dict(env)
    for stmt in stmts:
        if isinstance(stmt, ast.Assign) and len(stmt.targets) == 1:
            target = stmt.targets[0]
            if _is_mapped_srcs_subscript(target):
                try:
                    _record_mapping(_eval_starlark(stmt.value, local), out, generated_only=generated_only)
                except _Unresolved:
                    pass
                continue
            if isinstance(target, ast.Name):
                try:
                    local[target.id] = _eval_starlark(stmt.value, local)
                except _Unresolved:
                    local.pop(target.id, None)
            _scan_calls(stmt.value, local, out, generated_only=generated_only)
        elif isinstance(stmt, ast.If):
            lookup = local.get(stmt.test.id) if isinstance(stmt.test, ast.Name) else None
            if isinstance(lookup, _TableLookup):
                for key, value in lookup.table.items():
                    branch = dict(local)
                    branch[lookup.key_var] = key
                    branch[stmt.test.id] = value
                    _collect_mapped_srcs(stmt.body, branch, out, generated_only=generated_only)
            else:
                _collect_mapped_srcs(stmt.body, local, out, generated_only=generated_only)
            if stmt.orelse:
                _collect_mapped_srcs(stmt.orelse, local, out, generated_only=generated_only)
        elif isinstance(stmt, ast.For):
            try:
                iterable = _eval_starlark(stmt.iter, local)
            except _Unresolved:
                _collect_mapped_srcs(stmt.body, local, out, generated_only=generated_only)
            else:
                for item in iterable:
                    branch = dict(local)
                    try:
                        _bind_target(stmt.target, item, branch)
                    except _Unresolved:
                        break
                    _collect_mapped_srcs(stmt.body, branch, out, generated_only=generated_only)
        elif isinstance(stmt, ast.FunctionDef):
            _collect_mapped_srcs(stmt.body, local, out, generated_only=generated_only)
        else:
            _scan_calls(stmt, local, out, generated_only=generated_only)


def discover_mapped_srcs(rules_path=RUST_RULES, *, generated_only=True):
    """Derive workspace-relative destination -> canonical Buck2 target from rust_rules.bzl."""
    path = Path(rules_path)
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    found = {}
    _collect_mapped_srcs(tree.body, {}, found, generated_only=generated_only)
    return dict(sorted(found.items()))


def _nonempty_file(path):
    return path.is_file() and path.stat().st_size > 0


def _find_decode_component_in_dir(directory):
    for rel in (
        DATA_DECODE_COMPONENT_REL,
        "aarch64-apple-darwin/libhirsel_data_decode_component.a",
        "libhirsel_data_decode_component.a",
    ):
        candidate = directory / rel
        if _nonempty_file(candidate):
            return candidate
    return None


def _resolve_decode_component_override(override):
    path = Path(override)
    if path.is_dir():
        found = _find_decode_component_in_dir(path)
        if found is not None:
            return found
    elif _nonempty_file(path):
        return path
    raise SystemExit(f"Missing decode component at {DATA_DECODE_COMPONENT_ENV}={path}")


def stage_built_mapped_srcs(destination, mapped_srcs, built_outputs, *, root=ROOT):
    """Copy Buck2-built mapped_srcs into destination at their workspace-relative paths."""
    missing = []
    sources = {}
    for rel_path, target in sorted(mapped_srcs.items()):
        output = built_outputs.get(target)
        source = (root / output) if output else None
        if source is None or not _nonempty_file(source):
            missing.append(f"  - {rel_path} ({target})")
        else:
            sources[rel_path] = source
    if missing:
        raise SystemExit(
            f"Missing {len(missing)} Buck2-built mapped_srcs output(s):\n" + "\n".join(missing)
        )
    destination.mkdir(parents=True, exist_ok=True)
    for rel_path, source in sources.items():
        dest = destination / rel_path
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, dest)


def _ensure_config_projections(checkout, source_dir, env, created):
    if override := env.get(PROJECTIONS_ENV):
        path = Path(override)
        if not _nonempty_file(path):
            raise SystemExit(f"Missing config projections at {PROJECTIONS_ENV}={path}")
        return
    dest = checkout / CONFIG_PROJECTIONS
    if _nonempty_file(dest):
        return
    if source_dir is not None and _nonempty_file(source_dir / CONFIG_PROJECTIONS):
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source_dir / CONFIG_PROJECTIONS, dest)
        created.append(dest)
        return
    exporter = checkout / "tools/buck2/bootstrap_config_exporter.py"
    if exporter.is_file():
        subprocess.run([sys.executable, str(exporter), "--projections"], cwd=checkout, env=env, check=True)
        if _nonempty_file(dest):
            created.append(dest)
            return
    raise SystemExit(
        f"Missing config projections at {dest}; run "
        "`python3 tools/buck2/bootstrap_config_exporter.py --projections` or stage "
        f"{CONFIG_PROJECTIONS} under {MAPPED_SRCS_ENV}."
    )


def _default_buck_outputs(checkout, targets):
    return json.loads(subprocess.check_output(
        [checkout / ".buck2/bin/buck2", "build", "-j4", "--show-json-output", *targets],
        cwd=checkout, text=True,
    ))


@contextmanager
def staged_cargo_fixtures(checkout=ROOT, *, mapped_srcs_dir=None, rules_path=None, buck_builder=None, env=None):
    """Ensure Buck2 mapped_srcs and config projections are staged for Cargo, cleaning up what we stage."""
    checkout = Path(checkout)
    active_env = os.environ if env is None else env
    rules = Path(rules_path) if rules_path is not None else checkout / "tools/buck2/rust_rules.bzl"
    required = discover_mapped_srcs(rules)
    if not required:
        raise SystemExit(f"No Buck2 mapped_srcs discovered in {rules}")
    raw_dir = mapped_srcs_dir if mapped_srcs_dir is not None else active_env.get(MAPPED_SRCS_ENV)
    source_dir = Path(raw_dir) if raw_dir else None
    created = []
    decode_override = active_env.get(DATA_DECODE_COMPONENT_ENV)
    saved_decode_env = None
    mutated_decode_env = False
    created_release_env = False
    try:
        _ensure_config_projections(checkout, source_dir, active_env, created)
        if decode_override:
            _resolve_decode_component_override(decode_override)
        if source_dir is not None:
            missing = [
                f"  - {rel_path} ({target})"
                for rel_path, target in required.items()
                if not _nonempty_file(source_dir / rel_path)
            ]
            if missing:
                raise SystemExit(
                    f"Missing {len(missing)} required Buck2 mapped_srcs file(s) in {source_dir}:\n"
                    + "\n".join(missing)
                )
            for rel_path in required:
                dest = checkout / rel_path
                existed = dest.exists()
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source_dir / rel_path, dest)
                if not existed:
                    created.append(dest)
            if not decode_override:
                decode_dest = checkout / DATA_DECODE_COMPONENT_REL
                decode_source = _find_decode_component_in_dir(source_dir)
                if decode_source is not None:
                    existed = decode_dest.exists()
                    decode_dest.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(decode_source, decode_dest)
                    if not existed:
                        created.append(decode_dest)
                elif not _nonempty_file(decode_dest):
                    raise SystemExit(
                        f"Missing required {DATA_DECODE_COMPONENT_REL} ({DATA_DECODE_COMPONENT_TARGET}) "
                        f"in {source_dir}; produce it via `python3 tools/ci/mac_native.py export-mapped-srcs <dir>` "
                        f"or set {DATA_DECODE_COMPONENT_ENV}."
                    )
                if env is not None:
                    saved_decode_env = env.get(DATA_DECODE_COMPONENT_ENV)
                    env[DATA_DECODE_COMPONENT_ENV] = str(decode_dest.resolve())
                    mutated_decode_env = True
        else:
            missing = {
                rel_path: target
                for rel_path, target in required.items()
                if not _nonempty_file(checkout / rel_path)
            }
            if not decode_override and not _nonempty_file(checkout / DATA_DECODE_COMPONENT_REL):
                missing[DATA_DECODE_COMPONENT_REL] = DATA_DECODE_COMPONENT_TARGET
            if missing:
                has_buck = buck_builder is not None or (checkout / ".buck2/bin/buck2").is_file()
                if not has_buck:
                    details = "\n".join(f"  - {rel_path} ({target})" for rel_path, target in missing.items())
                    raise SystemExit(
                        f"Missing {len(missing)} required Buck2 mapped_srcs file(s) in {checkout}:\n"
                        f"{details}\nProvide them via --mapped-srcs / {MAPPED_SRCS_ENV} "
                        "(produced by `python3 tools/ci/mac_native.py export-mapped-srcs <dir>`)."
                    )
                targets = tuple(dict.fromkeys(missing.values()))
                built = buck_builder(*targets) if buck_builder is not None else _default_buck_outputs(checkout, targets)
                missing_built = []
                sources = {}
                for rel_path, target in missing.items():
                    output = built.get(target)
                    source = (checkout / output) if output else None
                    if source is None or not _nonempty_file(source):
                        missing_built.append(f"  - {rel_path} ({target})")
                    else:
                        sources[rel_path] = source
                if missing_built:
                    raise SystemExit(
                        f"Missing {len(missing_built)} Buck2-built mapped_srcs output(s):\n"
                        + "\n".join(missing_built)
                    )
                for rel_path, source in sources.items():
                    dest = checkout / rel_path
                    existed = dest.exists()
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(source, dest)
                    if not existed:
                        created.append(dest)
            if not decode_override and env is not None:
                saved_decode_env = env.get(DATA_DECODE_COMPONENT_ENV)
                env[DATA_DECODE_COMPONENT_ENV] = str((checkout / DATA_DECODE_COMPONENT_REL).resolve())
                mutated_decode_env = True
        if RELEASE_ZSTD_ENV in active_env:
            checked_release_archive(checkout, Path(active_env[RELEASE_ZSTD_ENV]))
        elif source_dir is not None:
            archive = source_dir / RELEASE_ZSTD
            if not archive.exists():
                archive = source_dir.parent / RELEASE_ZSTD
            active_env[RELEASE_ZSTD_ENV] = str(checked_release_archive(checkout, archive))
            created_release_env = True
        else:
            built = buck_builder(RELEASE_ZSTD_TARGET) if buck_builder else _default_buck_outputs(checkout, [RELEASE_ZSTD_TARGET])
            archive = checkout / built[RELEASE_ZSTD_TARGET]
            if not _nonempty_file(archive):
                raise SystemExit(f"Missing release codec archive: {archive}")
            active_env[RELEASE_ZSTD_ENV] = str(archive.resolve())
            created_release_env = True
        yield required
    finally:
        if created_release_env:
            active_env.pop(RELEASE_ZSTD_ENV, None)
        if mutated_decode_env and env is not None:
            if saved_decode_env is None:
                env.pop(DATA_DECODE_COMPONENT_ENV, None)
            else:
                env[DATA_DECODE_COMPONENT_ENV] = saved_decode_env
        for path in reversed(created):
            path.unlink(missing_ok=True)
