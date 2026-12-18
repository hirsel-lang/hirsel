"""Frozen external Rust peers for the network, QUIC, multicore and Frames benchmarks.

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
    "multicore": ("bench/multicore/rust", {
        "Cargo.toml": "12b892e0bef6a02ec5105770a4da08bea8638e640899388b7f7800619df9be92",
        "Cargo.lock": "59873923eb62f3e7b81f725df43b00f92beb6d063ebbf9d808e8b07ff3d38fe6",
        "rust-toolchain.toml": "da74f15d4ea22066934e0bfe22c80c56f370325f9cbec579de66f080046cca1c",
        "src/bin/regimes.rs": "abe574a0e807bc92272e31ca237749102e9963db41b9896c28bcd2eea68dfbbf",
        "src/bin/runtime.rs": "697fde6a6e0e210067eede4d6fedfbcf2ff94f5b11eae1cd6a241ac2175bcc65",
        "src/bin/s0.rs": "90205de12002baf6de11c701f9e66167f7353afbee2d54fede3f2975f2297047",
    }),
    # quinn's sender and receiver for the QUIC cost target, built against quinn by bench/quic/cost.py.
    "quic": ("bench/quic", {
        "cost_quinn.rs": "a3377e734ded573f658a46fe28f79eb1c2d82b59716b2ebdb72ce84d535e56d3",
    }),
    # The Rust client of the nightly Frames ceiling, built against the kernel and Place
    # bindings `hirsel sdk rust-remote` generates for this checkout (core/tools/client_corpus.py).
    "frames": ("core/programs/runner/tests", {
        "client_corpus_rust.rs": "c2ee716014b299c50a063977b9b8eceae8a0adbf2b5e791ccd9f25df2e2fe7af",
        "client_corpus_rust_json.rs": "7359092a6b18d10de06bede04bd8aa25708e3b3b1ca9a93d8e3cf83bf72ae1f4",
        "client_corpus_rust_live.rs": "77662e1f56547f353372d44975a4305ca1d61763c203233abc1118949c13ee99",
        "client_corpus_rust_roles.rs": "16cb049478f08893c0f3759e63547630d647992d6470a8a90546f1c7fe89426b",
        "client_corpus_rust_room.rs": "407665a236316fbc88de9444a5a74449c0f49bb4028c67182c139497c8a11382",
        "client_tap_rust.rs": "268cf37ad0f4ee3496d78462d01b4a04aa226fba287e59cd6d992293933d73be",
    }),
}
# Pinned files outside a crate's directory that its sources include by relative path,
# by repository-relative path. The langarena pair is shared with the langarena peers.
INCLUDED = {"multicore": {
    "core/langarena/rust-matched/matmul.rs": "8a8f464ce600faff28f6eb40c8777859696cf78cc5878ebdbd4d0581aa2d31f1",
    "core/langarena/rust-matched/support.rs": "8ac2bd5d91a1953f47f66b412d48521eb7ca5a8953b84e3a28be2f2788d343ca",
}}
# This checkout's paths that a crate's in-tree path dependencies resolve through: the
# dependency and the workspace root it inherits package fields from.
IN_TREE = {"objstore": ("Cargo.toml", "crates")}


def pins(crate):
    """Every pinned file of CRATE as {repository-relative path: SHA-256}."""
    base, files = CRATES[crate]
    return {f"{base}/{name}": digest for name, digest in files.items()} | INCLUDED.get(crate, {})


def verified(control, crate):
    """Read every pinned file of CRATE from the extraction root CONTROL, checking each."""
    if control is None:
        raise ValueError(f"--rust-control is required to build the {crate} Rust peer")
    sources = {}
    for name, digest in pins(crate).items():
        path = Path(control) / name
        sources[name] = path.read_bytes()
        if hashlib.sha256(sources[name]).hexdigest() != digest:
            raise ValueError(f"{path}: expected SHA-256 {digest} at {REVISION}")
    return sources


def stage(control, crate, destination):
    """Copy the verified crate from the extraction root CONTROL into a new DESTINATION.

    Files land at their repository-relative paths under DESTINATION. Returns the crate root.
    """
    sources = verified(control, crate)
    destination = Path(destination)
    destination.mkdir(parents=True)
    for name, data in sources.items():
        (destination / name).parent.mkdir(parents=True, exist_ok=True)
        (destination / name).write_bytes(data)
    for path in IN_TREE.get(crate, ()):
        (destination / path).parent.mkdir(parents=True, exist_ok=True)
        (destination / path).symlink_to(ROOT / path, target_is_directory=(ROOT / path).is_dir())
    return destination / CRATES[crate][0]


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[1] not in CRATES:
        sys.exit(f"usage: controls.py {{{','.join(CRATES)}}} CONTROL DESTINATION")
    print(stage(sys.argv[2], sys.argv[1], sys.argv[3]))
