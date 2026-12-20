#!/usr/bin/env python3
"""Export the driver's Mach-O law images on Linux and verify and run them on Mac.

For staged Darwin inputs set HIRSEL_BIN, HIRSEL_CORE_RT_ARCHIVE, HIRSEL_LINK_KIT
and, unless using --images-only, HIRSEL_CORE_RT_SCRIPTED_ARCHIVE. Set
HIRSEL_LLVM_BIN when llvm-objdump is outside PATH.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

CONTAINED = "contained_simd_and_trap"
ARCHIVE = "libhirsel_core_rt.a"
RUNTIME = "root//:hirsel-core-rt-archives[aarch64-apple-darwin]"
PARTS = {"contained": {CONTAINED: 1}}


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def images(root, counts):
    result = []
    for law, count in counts.items():
        paths = sorted((root / law).glob("*.macho"))
        if len(paths) != count:
            raise SystemExit(f"{law}: expected {count} images, found {len(paths)}")
        for path in paths:
            with path.open("rb") as stream:
                header = stream.read(32)
            if len(header) != 32:
                raise SystemExit(f"{path}: incomplete Mach-O header")
            magic, cpu, _, kind = struct.unpack_from("<IiiI", header)
            if (magic, cpu, kind) != (0xFEEDFACF, 0x0100000C, 2):
                raise SystemExit(f"{path}: expected an arm64 Mach-O executable")
            result.append(path)
    return result


def export_contained(root, compiler, runtime, kit, objdump):
    """Build the pinned SIMD fixture from its recipe and inspect the linked AOT code."""
    target = "aarch64-apple-darwin"
    libraries = Path("core").resolve()
    image = root / CONTAINED / "simd.0.macho"
    image.parent.mkdir()
    with tempfile.TemporaryDirectory(prefix="hirsel-contained-") as directory:
        work = Path(directory)
        pkg = work / "wasm_laws"
        members = ["wasm_laws", "checkbox_rules", "wasm_numbers"]
        for name in members:
            shutil.copytree(libraries / "programs" / name, work / name)
        (work / "hirsel.hcfg").write_text(f"pkg_v1.Workspace(members: {json.dumps(members)})\n")
        prefix = work / "prefix"
        subprocess.run([compiler, "core-product", "--install", prefix, "--runtime", runtime,
                        "--target", target, "--link-kit", kit], check=True)
        args = ["--store", work / "store", "--package-store", work / "packages",
                "--code-store", work / "code"]
        recipe = subprocess.check_output(
            [prefix / "hirsel", "build", pkg, "--emit", "recipe", "--target", target,
             "--libraries", libraries, "--grant", "Foreign=hirsel.ai/wasm_laws@1/laws/Box",
             *args], cwd=work, text=True).strip()
        shutil.rmtree(pkg)
        subprocess.run([prefix / "hirsel", "build", "--recipe", recipe, "-o", image,
                        *args], cwd=work, check=True)
    symbols = subprocess.check_output([objdump, "--macho", "--syms", image],
                                      text=True)
    rows = [line.split() for line in symbols.splitlines()
            if line.endswith(" _hirsel.contained.artifact.0")]
    if len(rows) != 1 or "__TEXT,__text" not in rows[0] or int(rows[0][0], 16) % 65536:
        raise ValueError(f"{image}: expected one 64 KiB-aligned __TEXT,__text artifact: {rows}")


def manifest(root, part, images_only):
    paths = images(root, PARTS[part])
    if part == "contained" and not images_only:
        paths.append(root / ARCHIVE)
    return {path.relative_to(root).as_posix(): sha256(path) for path in paths}


def export_inputs(images_only):
    names = ["HIRSEL_BIN", "HIRSEL_CORE_RT_ARCHIVE", "HIRSEL_LINK_KIT"]
    if not images_only:
        names.append("HIRSEL_CORE_RT_SCRIPTED_ARCHIVE")
    if any(os.environ.get(name) for name in names):
        if missing := [name for name in names if not os.environ.get(name)]:
            raise SystemExit(f"missing Darwin inputs: {', '.join(missing)}")
        inputs = [Path(os.environ[name]).resolve(strict=True) for name in names]
        objdump = Path(directory) / "llvm-objdump" if (directory := os.environ.get("HIRSEL_LLVM_BIN")) else "llvm-objdump"
    else:
        import mac_native

        targets = [mac_native.MAC_COMPILER, RUNTIME, mac_native.LINK_KIT]
        if not images_only:
            targets.append("root//:core-scripted-runtime-archives[aarch64-apple-darwin]")
        built = mac_native.buck_outputs(*targets)
        inputs = [(mac_native.ROOT / built[target]).resolve(strict=True) for target in targets]
        objdump = mac_native.PINNED_LLVM_PREFIX / "bin/llvm-objdump"
    compiler, runtime, kit, *archives = inputs
    return compiler, runtime, kit, objdump, None if images_only else archives[0]


def export(root, part, images_only=False):
    compiler, runtime, kit, objdump, archive = export_inputs(images_only)
    root.mkdir(parents=True)
    export_contained(root, compiler, runtime, kit, objdump)
    if archive is not None:
        shutil.copyfile(archive, root / ARCHIVE)
    rows = manifest(root, part, images_only)
    (root / f"sha256-{part}.json").write_text(json.dumps(rows, indent=2, sort_keys=True) + "\n")


def verify(root, images_only=False):
    count = 0
    for part in PARTS:
        actual = manifest(root, part, images_only)
        expected = json.loads((root / f"sha256-{part}.json").read_text())
        if actual != expected:
            mismatch = sorted(name for name in actual.keys() | expected.keys()
                              if actual.get(name) != expected.get(name))
            raise SystemExit(f"Linux artifact digest mismatch ({part}): {mismatch}")
        count += len(actual)
    if images_only:
        print(f"Verified {count} Linux image digests")
    else:
        print(f"Verified {count - 1} Linux image digests and the native C fixture archive")


def run(root):
    failed = set()
    for source in images(root, {CONTAINED: 1}):
        law = source.parent.name
        name, status = source.stem.rsplit(".", 1)
        with tempfile.TemporaryDirectory(prefix="hirsel-mac-law-") as scratch:
            work = Path(scratch)
            image = work / name
            shutil.copyfile(source, image)
            image.chmod(0o755)
            try:
                subprocess.run(["/usr/bin/codesign", "--verify", "--strict", image], check=True)
                if law == CONTAINED:
                    subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", "--options",
                                    "runtime", image], check=True)
                    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", image], check=True)
                actual = subprocess.run([image], cwd=work, timeout=300).returncode
                if actual != int(status):
                    raise ValueError(f"expected exit {status}, saw {actual}")
            except (subprocess.SubprocessError, ValueError, OSError) as error:
                failed.add(law)
                print(f"{law}/{name}: {error}", flush=True)
            else:
                print(f"{law}/{name}: exit {actual}", flush=True)
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"failures={json.dumps(sorted(failed))}", file=output)
    return bool(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("export", "verify", "run"))
    parser.add_argument("root", type=Path)
    parser.add_argument("--part", choices=PARTS)
    parser.add_argument("--images-only", action="store_true", help="omit the release C fixture archive")
    args = parser.parse_args()
    if (args.command == "export") != bool(args.part):
        parser.error("--part is required for export only")
    if args.images_only and args.command == "run":
        parser.error("--images-only applies to export and verify")
    root = args.root.resolve()
    match args.command:
        case "export":
            export(root, args.part, args.images_only)
        case "verify":
            verify(root, args.images_only)
        case "run":
            return run(root)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
