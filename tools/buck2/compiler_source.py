"""Source inputs of the bundled libraries and toolchain packages."""

from __future__ import annotations

import pathlib
import sys

try:
    from tools.lib import hcfg
except ModuleNotFoundError:
    _repo_root = pathlib.Path(__file__).resolve().parents[2]
    if (_repo_root / "tools/lib").is_dir():
        sys.path.insert(0, str(_repo_root))
        from tools.lib import hcfg
    else:
        hcfg = None

PRODUCT = "tools/toolchain-dist/product.hcfg"
TOOLCHAIN_MANIFEST = "core/programs/toolchain-packages.hcfg"


def toolchain_packages(reads, root: pathlib.Path) -> list[str]:
    path = root / TOOLCHAIN_MANIFEST
    reads.bytes(path)
    return hcfg.read(path, "toolchain_v1.Packages")["packages"]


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
