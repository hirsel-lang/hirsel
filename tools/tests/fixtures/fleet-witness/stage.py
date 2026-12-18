"""Assemble the offline Fleet witness test without changing either source workspace."""

import argparse
import hashlib
import io
from pathlib import Path
import shutil
import subprocess
import tarfile


HERE = Path(__file__).resolve().parent
CORE = HERE.parents[3] / "core"
IROH = "789df6decfc069626b97f374675d1944bd55654d"
QUIC_SHA256 = "cdf7aab1b124e931167b8d9ed07eb6815239cd74a1bcd1847be7d03f234e6201"
NETWORK = ("libs/paths", "libs/multipath", "libs/nat_traversal", "libs/path_driver", "tests/network_lab")


def copy_package(store, packages, root):
    key = Path(root[:2]) / root[2:]
    (packages / key.parent).mkdir(parents=True, exist_ok=True)
    shutil.copyfile(store / key, packages / key)


def stage(iroh, archive, store, dest):
    if hashlib.sha256(archive.read_bytes()).hexdigest() != QUIC_SHA256:
        raise SystemExit("expected the pinned QUIC 1.6.0 archive")
    tree = subprocess.check_output(["git", "-C", iroh, "archive", IROH, "--", *NETWORK])
    dest.mkdir()
    with tarfile.open(fileobj=io.BytesIO(tree)) as files:
        files.extractall(dest, filter="data")
    for package in ("fleet_kernel", "claim_rule"):
        shutil.copytree(CORE / "programs" / package, dest / package)
    fixture = dest / "witness"
    fixture.mkdir()
    for name in ("hirsel.hcfg", "laws.hirsel"):
        shutil.copyfile(HERE / name, fixture / name)
    shutil.copyfile(CORE / "programs/fleet/disruption.hirsel", fixture / "disruption.hirsel")
    shutil.copyfile(archive, fixture / "quic.hpkg")
    members = ("witness", "fleet_kernel", "claim_rule", *NETWORK)
    paths = ", ".join(f'"{name}"' for name in members)
    (dest / "hirsel.hcfg").write_text(f"pkg_v1.Workspace(members: [{paths}])\n")
    # The kernel's test dependency is already vendored by this checkout.
    explore = "94d20e62b29c46c27fa3ced0764823022a5bd24e7380df05666493028bc3f62c"
    packages = dest / "packages"
    copy_package(CORE / "vendor", packages, explore)
    # Offline resolution verifies packages from the store even with an archive locator.
    for root in (
        "4a96189a5ba96097fdd7109d9cfee86c20b796a8ecee585ec795af986bb92ae4",  # quic
        "3892b8b313ed76b5baf34c376a9041c0958f5a094ad3b36b5fb267cd47a324a2",  # bitpack
        "487e37708a435831792249fbb1b836d2884008f931009d8a61659007a004f6dd",  # multipath
        "95c990d3922ec930b6bf64d65637e643009ac709acb30872d2a18e59beb05c80",  # path_keys
    ):
        copy_package(store, packages, root)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("iroh", type=Path)
    parser.add_argument("archive", type=Path)
    parser.add_argument("store", type=Path, help="offline package store containing the archive closure")
    parser.add_argument("dest", type=Path, help="new directory outside both source trees")
    options = parser.parse_args()
    stage(options.iroh, options.archive, options.store, options.dest)
