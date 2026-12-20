"""Assemble the offline Fleet witness test without changing either source workspace."""

import argparse
import io
from pathlib import Path
import shutil
import subprocess
import tarfile


HERE = Path(__file__).resolve().parent
CORE = HERE.parents[3] / "core"
IROH = "13a04e9d68a0035e8e04b0ef47cbf86ec788a1ad"
NETWORK = ("libs/paths", "libs/multipath", "libs/nat_traversal", "libs/path_driver", "tests/network_lab")


def stage(iroh, dest):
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
    members = ("witness", "fleet_kernel", "claim_rule", *NETWORK)
    paths = ", ".join(f'"{name}"' for name in members)
    (dest / "hirsel.hcfg").write_text(f"pkg_v1.Workspace(members: [{paths}])\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("iroh", type=Path)
    parser.add_argument("dest", type=Path, help="new directory outside both source trees")
    options = parser.parse_args()
    stage(options.iroh, options.dest)
