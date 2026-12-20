"""Capture and verify the source and provider inventories for a guest executable."""

from pathlib import Path
import argparse
import hashlib
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
import guest_worker
from tools.compiler_cycle.errors import Refused
from tools.lib.hashutil import sha256_file


def inventory(rows):
    return "".join(f"{hashlib.sha256(data).hexdigest()}  {module}  {path.as_posix()}\n"
                   for path, module, data in rows).encode()


def stage(target, root, manifest, providers):
    guest_worker.stage_reference(root, target=target)
    sources = [(Path(name), "workspace", (root / name).read_bytes())
               for name in ("hirsel.hcfg", "hirsel.lock")]
    for member in ("hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-compiler"):
        sources.extend((Path(member) / path, module, data)
                       for path, module, data in guest_worker.package_inputs(root / member))
    manifest.write_bytes(inventory(sources))
    records = [(path, "core", path.read_bytes()) for path in sorted(Path("core/core").rglob("*.hirsel"))]
    records.extend((Path("core/std") / path, module, data)
                   for path, module, data in guest_worker.package_inputs(Path("core/std")))
    providers.write_bytes(inventory(records))


def verify(target, reader, worker, manifest, providers, captured, output):
    paths = (worker, manifest, providers)
    if any(not path.is_file() or not path.stat().st_size for path in paths):
        raise Refused("empty guest input")
    hashes = [sha256_file(path) for path in paths]
    if captured.read_text().splitlines() != [target, *hashes]:
        raise Refused("guest inputs differ from the build")
    header = subprocess.check_output([reader, "--file-headers", worker], text=True)
    system, arch = guest_worker.WORKER_TARGETS[target]
    if system == "Linux":
        machine = "EM_X86_64" if arch == "X86_64" else "EM_AARCH64"
        match = (f"Machine: {machine} " in header and "Class: 64-bit " in header
                 and "DataEncoding: LittleEndian " in header
                 and re.search(r"Type: (Executable|SharedObject) ", header)
                 and re.search(r"Entry: 0x[1-9A-Fa-f]", header))
    else:
        match = "Format: Mach-O arm64" in header and "FileType: Executable " in header
    if not match or not worker.stat().st_mode & 0o111:
        raise Refused("guest executable differs from its target")
    output.write_text("\n".join([target, *hashes]) + "\n")


def pin(target, worker, manifest, providers, output):
    """The launch binding: the evaluate argv, the executable and both inventories."""
    def part(data):
        return len(data).to_bytes(8, "little") + data
    executable = hashlib.sha256(part(b"hirsel.worker.v1") + part(worker.read_bytes())).digest()
    fields = (b"hirsel.closed-guest-install.v1", b"__evaluate-guest", executable,
              manifest.read_bytes(), providers.read_bytes())
    output.write_bytes(hashlib.sha256(b"".join(part(field) for field in fields)).digest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)
    for action, fields in [(stage, ("root", "manifest", "providers")),
                           (verify, ("reader", "worker", "manifest", "providers", "captured", "output")),
                           (pin, ("worker", "manifest", "providers", "output"))]:
        command = commands.add_parser(action.__name__)
        command.set_defaults(action=action)
        command.add_argument("target", choices=guest_worker.WORKER_TARGETS)
        for field in fields:
            command.add_argument(field, type=Path)
    args = vars(parser.parse_args())
    args.pop("action")(**args)
