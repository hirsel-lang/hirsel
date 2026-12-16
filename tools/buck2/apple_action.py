"""Run an Apple Cargo check from declared Buck inputs, without network access."""

import json
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile


def vendor(out, pairs):
    output = Path(out)
    output.mkdir()
    for checksum, archive in zip(pairs[::2], pairs[1::2], strict=True):
        archive = Path(archive)
        package = output / archive.name.removesuffix('.crate')
        shutil.copytree(archive, package)
        # Buck verifies the archive against Cargo.lock before extracting it.
        (package / '.cargo-checksum.json').write_text(json.dumps({'files': {}, 'package': checksum}))


_SKIP_ROOT_ENTRIES = frozenset({'buck-out', '.git', 'target'})


def _symlink_tree(src_dir, dst_dir, rel_dir, overrides):
    dst_dir.mkdir(parents=True, exist_ok=True)
    for entry in src_dir.iterdir():
        rel = f'{rel_dir}/{entry.name}' if rel_dir else entry.name
        if rel in overrides:
            continue
        dst = dst_dir / entry.name
        if entry.is_dir() and not entry.is_symlink():
            _symlink_tree(entry, dst, rel, overrides)
        else:
            dst.symlink_to(entry)


def stage_workspace(repo_root, workspace, mapped_srcs):
    repo_root = Path(repo_root).absolute()
    workspace = Path(workspace)
    overrides = {}
    leaf_dirs = set()
    ancestor_dirs = {''}
    for raw_rel, raw_src in mapped_srcs.items():
        rel_path = Path(raw_rel)
        if not raw_rel or rel_path.is_absolute() or '..' in rel_path.parts:
            raise ValueError(f'invalid mapped_srcs path: {raw_rel!r}')
        src = Path(raw_src)
        if not src.is_absolute():
            src = repo_root / src
        src = src.resolve()
        if not src.is_file():
            raise FileNotFoundError(f'missing mapped_srcs input for {raw_rel}: {src}')
        norm_rel = rel_path.as_posix()
        overrides[norm_rel] = src
        parent = rel_path.parent.as_posix()
        if parent == '.':
            parent = ''
        leaf_dirs.add(parent)
        cur = rel_path.parent
        while cur != Path('.'):
            ancestor_dirs.add(cur.as_posix())
            cur = cur.parent

    def populate(rel_dir):
        src_dir = repo_root / rel_dir if rel_dir else repo_root
        dst_dir = workspace / rel_dir if rel_dir else workspace
        dst_dir.mkdir(parents=True, exist_ok=True)
        if not src_dir.is_dir():
            return
        for entry in src_dir.iterdir():
            if not rel_dir and entry.name in _SKIP_ROOT_ENTRIES:
                continue
            rel = f'{rel_dir}/{entry.name}' if rel_dir else entry.name
            if rel in overrides:
                continue
            dst = dst_dir / entry.name
            if rel in leaf_dirs and entry.is_dir() and not entry.is_symlink():
                _symlink_tree(entry, dst, rel, overrides)
            elif rel in ancestor_dirs and entry.is_dir() and not entry.is_symlink():
                populate(rel)
            else:
                dst.symlink_to(entry)

    if '' in leaf_dirs:
        _symlink_tree(repo_root, workspace, '', overrides)
    else:
        populate('')

    for norm_rel, src in overrides.items():
        dest = workspace / norm_rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.symlink_to(src)


def check(out, cargo, sysroot, clang, registry, mapped_srcs_json, target, *args):
    repo_root = Path.cwd().absolute()
    cargo, sysroot, clang, registry, mapped_srcs_json = (
        Path(path).absolute() for path in (cargo, sysroot, clang, registry, mapped_srcs_json)
    )
    mapped_srcs = json.loads(mapped_srcs_json.read_text(encoding='utf-8'))
    triple = target.replace('-', '_')
    with tempfile.TemporaryDirectory(prefix='hirsel-apple-check-') as scratch:
        home = Path(scratch)
        workspace = home / 'workspace'
        stage_workspace(repo_root, workspace, mapped_srcs)
        # Host build scripts and proc macros link on Linux. Target C compilation
        # stays disabled because these checks emit metadata only.
        cc = home / 'cc'
        cc.write_text(f'#!/bin/sh\nexec {shlex.quote(str(clang / "bin/clang"))} -fuse-ld=lld "$@"\n')
        cc.chmod(0o755)
        env = {
            'PATH': f'{home}:/usr/bin:/bin',
            'HOME': scratch,
            'CARGO_HOME': str(home / 'cargo'),
            'CARGO_TARGET_DIR': str(home / 'target'),
            'CARGO_ENCODED_RUSTFLAGS': '\x1f'.join(('-Awarnings', '--sysroot', str(sysroot))),
            'CRATE_CC_NO_DEFAULTS': '1',
            'HIRSEL_METADATA_CHECK': '1',
            'LLVM_SYS_231_PREFIX': str(clang),
            'RUSTC': str(sysroot / 'bin/rustc'),
            f'CC_{triple}': 'true',
            f'CXX_{triple}': 'true',
            f'AR_{triple}': 'true',
        }
        command = [cargo, 'check', '--frozen', '--quiet', '--target', target, '--keep-going',
                   '--config', 'source.crates-io.replace-with="buck-registry"',
                   '--config', f'source.buck-registry.directory={json.dumps(str(registry))}', *args]
        status = subprocess.run(command, cwd=workspace, env=env).returncode
    if status:
        print(f'apple check: compilation failed for {target}', file=sys.stderr)
    else:
        Path(out).write_text(f'{target}\n')
    return status


if __name__ == '__main__':
    mode, *arguments = sys.argv[1:]
    if mode == 'vendor':
        vendor(arguments[0], arguments[1:])
    else:
        sys.exit(check(*arguments))
