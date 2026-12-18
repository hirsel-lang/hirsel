"""Verify and stage the frozen comparison workspace, without fetching dependencies."""

import argparse
import hashlib
from pathlib import Path


REVISION = '1163d25ed7fd1151459fc48aa21dac0392a6eb7f'
PINS = Path(__file__).with_name('workspace.tsv')
PIN_SHA256 = 'ffd0b597c4b12b6e7bfd4a8127ab95c70877be3614f73ff457b9e701f1d21816'


def stage(source, destination):
    pins = PINS.read_bytes()
    if hashlib.sha256(pins).hexdigest() != PIN_SHA256:
        raise SystemExit(f'{PINS}: unexpected workspace inventory')
    files = {}
    for row in pins.decode().splitlines():
        name, blob, sha256 = row.split('\t')
        path = source / name
        try:
            data = path.read_bytes()
        except OSError as error:
            raise SystemExit(f'cannot read frozen input {path}: {error}') from error
        identity = hashlib.sha1(f'blob {len(data)}\0'.encode() + data, usedforsecurity=False)
        if hashlib.sha256(data).hexdigest() != sha256 or identity.hexdigest() != blob:
            raise SystemExit(f'{path}: expected {REVISION} blob {blob}, SHA-256 {sha256}')
        files[name] = data

    # A fresh workspace excludes unlisted build scripts and Cargo configuration.
    destination.mkdir()
    for name, data in files.items():
        path = destination / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return dict(revision=REVISION, workspace_sha256=PIN_SHA256)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--rust-src', type=Path, required=True, help='external core directory with twins and JSON inputs')
    parser.add_argument('--out', type=Path, required=True, help='new workspace directory')
    args = parser.parse_args()
    print(stage(args.rust_src, args.out))
