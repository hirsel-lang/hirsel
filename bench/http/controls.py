"""Frozen external Rust peers for the HTTP benchmarks.

Each crate is the original source at REVISION of UPSTREAM, extracted offline to a
directory that keeps repository-relative paths (see README.md). Every pinned file is
checked before any byte is staged, and only the checked bytes reach Cargo.
"""

import hashlib
from pathlib import Path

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
}


def stage(control, crate, destination):
    """Copy the verified crate from the extraction root CONTROL into a new DESTINATION."""
    base, pins = CRATES[crate]
    sources = {}
    for name, digest in pins.items():
        path = Path(control) / base / name
        sources[name] = path.read_bytes()
        if hashlib.sha256(sources[name]).hexdigest() != digest:
            raise ValueError(f"{path}: expected SHA-256 {digest} at {REVISION}")
    destination = Path(destination)
    destination.mkdir(parents=True)
    for name, data in sources.items():
        (destination / name).parent.mkdir(parents=True, exist_ok=True)
        (destination / name).write_bytes(data)
    return destination
