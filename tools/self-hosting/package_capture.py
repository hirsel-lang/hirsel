"""Native capture framing and the frozen toolchain inventory."""

from pathlib import Path
import re
import struct
import sys

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.seed import hdata_list


def capture(files):
    return b"".join(struct.pack("<I", len(field)) + field
                    for path, data in files.items() for field in (path.encode(), data))


STD_KIT_CORE = ('verify_hash', 'verify_field', 'verify_ecdsa', 'p256', 'p384',
                'verify_ed', 'ed25519', 'verify_rsa', 'rsa')


def std_files(root):
    """std@1 as the driver and every installed copy take it: the std package in manifest
    order, the core verifiers its bound driver checks and the std.data decoder."""
    std = root / "core/std"
    manifest = (std / "hirsel.hdata").read_bytes()
    listed = hdata_list(manifest.decode(), "sources")
    if listed is None:
        raise Refused("core/std/hirsel.hdata has no sources list")
    files = {"hirsel.hdata": manifest}
    for path in re.findall(r'\(\s*"([^"]+)",\s*"[^"]+"\s*,?\s*\)', listed):
        files[path] = (std / path).read_bytes()
    files.update((f"core@1/{module}.hirsel", (root / "core/core" / f"{module}.hirsel").read_bytes())
                 for module in STD_KIT_CORE)
    decoder = {"source": "hirsel-source", "guest_eval": "hirsel-guest-eval"}
    glue = (root / "compiler/hirsel-guest-eval/data_image.hirsel").read_text()
    for line in re.findall(r"^// capture: (\S+)$", glue, re.M):
        package, _, file = line.split("/")
        files[f"data@1/{line}"] = (root / "compiler" / decoder[package] / file).read_bytes()
    return files


def std_kit(root):
    return capture(std_files(root))
