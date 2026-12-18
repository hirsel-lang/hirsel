"""Check both private arm64 members, run the held-handle guest law and, with
--client PATH --sha256 HEX, run the real six-command client in the Linux VM.
Set HIRSEL_ARM_VM and HIRSEL_AARCH64_SYSROOT to the arm-std-vm and LP64 sysroot.
"""
import argparse
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/self-hosting"))
import live_metadata_arm as arm
from core.tools import aarch64_guest
from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.session import isolated_command


def darwin(work):
    data = arm.MEMBERS.read_bytes()
    if data != arm.generate().encode():
        raise ValueError("metadata generator output differs")
    law = (HERE / "live_metadata_object.hirsel").read_bytes()
    units = (("archive_object", arm.MEMBERS.with_name("archive_object.hirsel")), ("main", data + law))
    writer = work / "writer"
    with NativeBuildCache.open() as cache:
        cache.build_component(ComponentSpec("test.arm.live.metadata", units), materialize=writer)
    result = subprocess.run(isolated_command(writer), capture_output=True, env={}, check=True)
    obj = result.stdout
    assert not result.stderr
    magic, cpu, _, kind, count = struct.unpack_from("<5I", obj)
    assert (magic, cpu, kind) == (0xfeedfacf, 0x0100000c, 1)
    pos = 32
    versions = []
    for _ in range(count):
        cmd, size = struct.unpack_from("<II", obj, pos)
        if cmd == 50:
            versions.append(struct.unpack_from("<III", obj, pos + 8))
        pos += size
    assert versions == [(1, 0x1a0000, 0x1a0000)]
    path = work / "metadata.o"
    path.write_bytes(obj)
    symbols = subprocess.check_output(["llvm-nm", "-u", path], text=True).split()
    assert sorted(symbols) == sorted({"_" + name for name in arm.DARWIN})
    print("Mach-O arm64 metadata, macOS 26.0, imports", *symbols, hashlib.sha256(obj).hexdigest(), flush=True)


def guest(work, client, digest):
    root = Path(os.environ["HIRSEL_AARCH64_SYSROOT"]).resolve(strict=True)
    exe = work / "fixture"
    cc = ["aarch64-linux-gnu-gcc", "-static", "-O2", "-Wall", "-Wextra", "-Werror", "-o", exe]
    if client is None:
        subprocess.run([*cc, HERE / "live_metadata_arm.c", arm.ASSEMBLY], check=True)
    else:
        data = client.read_bytes()
        if hashlib.sha256(data).hexdigest() != digest or data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\xb7\0":
            raise ValueError("expected the pinned arm64 ELF client")
        client = work / "client"
        client.write_bytes(data)
        client.chmod(0o555)
        path_hash = hashlib.sha256(b"/work/project").hexdigest()[:16]
        subprocess.run([*cc, f'-DPATH_HASH="{path_hash}"', HERE / "dev_control_guest.c"], check=True)
        print("Linux arm64 client", digest, flush=True)
    if "HIRSEL_LAUNCH_COMPILER" in os.environ or "HIRSEL_OUTCOME_FD" in os.environ:
        raise ValueError("unexpected launcher or outcome grant")
    return aarch64_guest.run(root, exe, exe, client=client)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client", type=Path)
    parser.add_argument("--sha256")
    args = parser.parse_args()
    if bool(args.client) != bool(args.sha256):
        parser.error("--client and --sha256 are required together")
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        if not args.client:
            darwin(work)
        sys.exit(guest(work, args.client, args.sha256))
