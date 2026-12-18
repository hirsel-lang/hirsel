"""Frozen external Rust peers for the HTTP benchmarks.

Each crate is the original source at REVISION of UPSTREAM, extracted offline to a
directory that keeps repository-relative paths (see README.md). Every pinned file is
checked before any byte is staged, and only the checked bytes reach Cargo. A crate that
depends on an in-tree crate by relative path sees that crate from this checkout, as the
original build did.
"""

import hashlib
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]

UPSTREAM = "https://github.com/hirsel-lang/hirsel.git"
REVISION = "1163d25ed7fd1151459fc48aa21dac0392a6eb7f"
CRATES = {
    "b1": ("bench/micro/http", {
        "Cargo.toml": "ceb920def1d9cde9cde174d82f11ed92c822a34055b861fe315f868f757e22d2",
        "Cargo.lock": "8a2b653bfdd239f7347792fbf00c4cb15469291921f904f970f1787be78495e1",
        "workload.rs": "ed39d21a747d2768b2aee17230be79b2a804f587681d78a70b1e5f946b8f00fc",
        "hyper/Cargo.toml": "87b8db771ead51bf274259c917757e94377a3afc5558b57fdcb7681eedbeedbf",
        "hyper/src/main.rs": "5aaf736044941cbf1f0a3ef8ceced401fd67b4824841a2418b815b4dce6b504c",
        "tokio/Cargo.toml": "d99cda96ac6f7ed654c1ff96f8a3a1ebc2c0ebd8ffd3fbac4d3227ea2bc84e44",
        "tokio/src/main.rs": "a48006f84454e6ed9cd41322926095bc50666833bc66d638b830bb55d2da422c",
    }),
    "axum": ("bench/http/rust", {
        "Cargo.toml": "a99eb218aea0e5502f6beeeec184b0b9b47b44bf6589368ebb83871a4d41f422",
        "Cargo.lock": "1f098a084296ce6f2c97f0d650f933a506c0a5662a20514f4b076b70f8d62929",
        "src/main.rs": "955327b494c2712d70a7b5c6f7e61e9357ac6d251d322b1ac8ac3452a886e006",
    }),
    "objstore": ("bench/objstore", {
        "Cargo.toml": "45cb4057aef56f8acb4559ef3c62a17aecc6a0334317b59b89413bf79bfabc22",
        "Cargo.lock": "eab01298b3fc0d6f8a9ae917a1961e491d304d691249313030429ecdab24f3c0",
        "src/main.rs": "a31242dcdfb23aa87b34f33782a534e262bf3b6e19b894fa952d31129cfc1a05",
        "src/socket.rs": "05de86f4bff01211b7871a13b0de39e3a1af313577302daf5865b65660a7fb37",
        "src/tls.rs": "d22aec2af2a9b3c03c68a8ecee140a208004913e361d2bb04e44a2b885850a0e",
    }),
}
# This checkout's paths that a crate's in-tree path dependencies resolve through: the
# dependency and the workspace root it inherits package fields from.
IN_TREE = {"objstore": ("Cargo.toml", "crates")}


def stage(control, crate, destination):
    """Copy the verified crate from the extraction root CONTROL into a new DESTINATION.

    The crate lands at its repository-relative path under DESTINATION, which is returned.
    """
    base, pins = CRATES[crate]
    sources = {}
    for name, digest in pins.items():
        path = Path(control) / base / name
        sources[name] = path.read_bytes()
        if hashlib.sha256(sources[name]).hexdigest() != digest:
            raise ValueError(f"{path}: expected SHA-256 {digest} at {REVISION}")
    destination = Path(destination)
    destination.mkdir(parents=True)
    root = destination / base
    for name, data in sources.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_bytes(data)
    for path in IN_TREE.get(crate, ()):
        (destination / path).parent.mkdir(parents=True, exist_ok=True)
        (destination / path).symlink_to(ROOT / path, target_is_directory=(ROOT / path).is_dir())
    return root


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[1] not in CRATES:
        sys.exit(f"usage: controls.py {{{','.join(CRATES)}}} CONTROL DESTINATION")
    print(stage(sys.argv[2], sys.argv[1], sys.argv[3]))
