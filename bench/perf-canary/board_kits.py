"""Build the inputs of a scheduled suite inside its Buck action."""

from argparse import Namespace
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile


def store_kit(name, kit, work, artifacts, llvm):
    from measurement_artifacts import sha256
    import store_bench
    import store_disk_bench

    kit.mkdir()
    build = work / "store"
    build.mkdir()
    if name == "store-memory":
        store_bench.prepare_inputs(build)
        images = {}
        for profile in store_bench.PROFILES:
            store_bench.build_hirsel(artifacts, build, ".", profile, os.environ, admit=False)
            images[profile] = f"hirsel-{profile}"
    else:
        manifest = store_disk_bench.disk_inputs(build)
        images = {}
        for profile in store_disk_bench.PROFILES:
            binary = store_disk_bench.build_hirsel(
                artifacts["compiler"], artifacts["runtime"], llvm / "bin/hirsel-clang",
                build, manifest, profile, ".", os.environ, launcher=(),
            )
            images[profile] = binary.name
    pins = {"toolchain": artifacts["compiler_sha256"], "runtime": artifacts["runtime_archive_sha256"]}
    for profile, image in images.items():
        shutil.copy2(build / image, kit / image)
        shutil.copy2(build / f"{image}-build.json", kit / f"{image}-build.json")
        pins[profile] = sha256(kit / image)
    return {"images": images, "pins": pins}


def vendor(rust, inputs):
    """Lay out Cargo directory sources from the exact package archives in Buck."""
    from measurement_artifacts import sha256

    crates = rust / "vendor"
    crates.mkdir()
    config = ['[source.crates-io]', 'replace-with = "locked"', '[source.locked]', 'directory = "vendor"']
    packages = tomllib.loads((rust / "Cargo.lock").read_text())["package"]
    for package in packages:
        origin = package.get("source")
        if origin is None:
            continue
        name = package["name"]
        key = f"{name}-{package['version']}"
        checksum = package.get("checksum")
        target = crates / key
        if checksum:
            if origin != "registry+https://github.com/rust-lang/crates.io-index":
                raise ValueError(f"unknown registry for {name}: {origin}")
            shutil.copytree(inputs / "crates" / key, target)
        else:
            url, _, revision = origin.removeprefix("git+").partition("?rev=")
            requested, _, locked = revision.partition("#")
            if requested != locked or not locked:
                raise ValueError(f"unpinned Git crate {name}")
            source = inputs / f"git-{locked}"
            if name == "tokio":
                source /= "tokio"
            shutil.copytree(source, target)
            manifest = target / "Cargo.toml"
            body = manifest.read_text()
            stripped = body.removesuffix("[lints]\nworkspace = true\n")
            if stripped != body:
                manifest.chmod(0o644)
                manifest.write_text(stripped)
            config.extend([f'[source."{url}?rev={locked}"]', f'git = "{url}"',
                           f'rev = "{locked}"', 'replace-with = "locked"'])
        checks = {str(path.relative_to(target)): sha256(path) for path in target.rglob("*") if path.is_file()}
        (target / ".cargo-checksum.json").write_text(json.dumps({"package": checksum, "files": checks}))
    (rust / ".cargo").mkdir()
    (rust / ".cargo/config.toml").write_text("\n".join(config) + "\n")


def checkbox_kit(kit, work, source, artifacts, cargo, inputs):
    sys.path.insert(0, str(source))
    from bench.wire.control import stage_control
    from bench.wire.build import build_wire_load
    from checkbox_perf import prepare
    from measurement_artifacts import sha256

    rust = stage_control(inputs / "wire-control", work / "wire-source")
    kit.mkdir()
    from library_root import library_root

    libraries = library_root(work / "libraries", ("checkbox", "checkbox_rules", "wasm_numbers", "runner", "store", "claim_rule"), {})
    executable, wants = prepare(work / "checkbox", artifacts, libraries=libraries)
    vendor(rust, inputs)
    target = work / "wire-target"
    subprocess.run([cargo, "build", "--offline", "--release", "--locked", "--target-dir", target, "-j2",
                    "--bin", "wire-reference"], cwd=rust, check=True)
    build_wire_load(kit / "wire-load", inputs / "wire-control", work / "wire-load-stage",
                    compiler=artifacts["compiler"], runtime=artifacts["runtime"],
                    libraries=libraries, store=work / "wire-load-store")
    for path in (executable, wants, target / "release/wire-reference"):
        shutil.copy2(path, kit / path.name)
    images = {"hirsel": "checkbox", "rust": "wire-reference"}
    pins = {engine: sha256(kit / image) for engine, image in images.items()}
    pins.update(client=sha256(kit / "wire-load"), sdk=sha256(kit / "wants.bin"))
    return {"images": images, "loader": "wire-load", "wants": "wants.bin", "pins": pins}


CORE_STD_ARMS = {"hirsel": "core-std-hirsel", "sota": "core-std-sota"}
CORE_STD_RUNNER = "core-std-bench"
CORE_STD_POLICY = "exec.hcfg"
# The approval the kit's runner takes: its installed policy beside it, naming both arms.
CORE_STD_APPROVAL = f"--hirsel-exec={CORE_STD_POLICY} hirsel,sota"
CORE_STD_METHOD = ("core-std/2: native core-std-bench, median of 5 alternating pairs after one warmup, "
                   "Hirsel/SOTA wall ratio, parity checked at kit build")
DEBUG_SIDECARS = (".build-id", ".hirsel-debug")


def core_std_policy(arms):
    """The installed Exec policy that lets the runner beside `arms`' images launch each arm in its kit."""
    pins = {arm: hashlib.sha256((arms / image).read_bytes()).hexdigest() for arm, image in CORE_STD_ARMS.items()}
    files = "".join(f'        ("{CORE_STD_ARMS[arm]}", "{pin}"),\n' for arm, pin in pins.items())
    profiles = "".join(
        f'        ("{arm}", Profile(image: "{image}", sha256: "{pins[arm]}", argv0: "{image}", args: [[Rest]], '
        f'env: [], dirs: [("kit", ".")], installed: true)),\n'
        for arm, image in CORE_STD_ARMS.items())
    return ('exec_v1.Policy(\n    install: Some(Install(target: "x86_64-unknown-linux-gnu", files: [\n'
            f"{files}    ])),\n    profiles: [\n{profiles}    ],\n)\n")


def core_std_arms(arms, sota, source, identity, cc, work):
    """Build the core-std arms into `arms`: the SOTA image, the Hirsel image with its line tables and
    detached DWARF, and the native runner bound to an installed policy that pins both."""
    from std_native import library_sources
    from library_root import library_root

    arms.mkdir()
    shutil.copy2(sota, arms / CORE_STD_ARMS["sota"])
    out = work / "core-std-hirsel"
    out.mkdir()
    core, std, app = [dict(name=n, version="1") for n in ("core", "std", "corestd")]

    def library(package, signatures):
        return dict(package=package, dependencies=[] if package == core else [core],
                    sources=library_sources(source / "core" / package["name"], signatures))
    sources = [dict(file=str(f), modules=[f.stem], signatures=False)
               for f in sorted((source / "bench/core-std/hirsel").glob("*.hirsel"))]
    manifest = out / "inputs.json"
    manifest.write_text(json.dumps(dict(core=core, packages=[
        library(core, True), library(std, False),
        dict(package=app, dependencies=[core, std], sources=sources)])))
    native = ["--backend", "llvm", "--release", "--runtime", identity["runtime"], "--cc", cc, "--no-debug-bundle"]
    subprocess.run([identity["compiler"], "build", "--inputs", manifest, "--entry", "corestd@1/main/main", *native,
                    "--debug-lines", "on", "--grant", "Stdout", "--grant", "Clock", "--grant", "Random",
                    "--dir", ".", "--set", f"build.root_limit={2 << 30}", "--store", out / "store",
                    "-o", out / CORE_STD_ARMS["hirsel"]], cwd=source, check=True)
    shutil.copy2(out / CORE_STD_ARMS["hirsel"], arms / CORE_STD_ARMS["hirsel"])
    for sidecar in DEBUG_SIDECARS:
        if (out / sidecar).is_dir():
            shutil.copytree(out / sidecar, arms / sidecar)
    (arms / CORE_STD_POLICY).write_text(core_std_policy(arms))
    libraries = library_root(work / "core-std-libraries", ("bench_stats", "core_std_bench"), {})
    subprocess.run([identity["compiler"], "build", libraries / "programs/core_std_bench", "--libraries", libraries,
                    "--source-core", "--store", work / "core-std-bench-store", *native,
                    "--dir", ".", "--grant", "Stdout", "--grant", "Stderr", "--grant", "Tasks",
                    "--grant", f"InstalledExec={CORE_STD_POLICY} hirsel,sota", "-o", arms / CORE_STD_RUNNER],
                   cwd=arms, check=True)


def core_std_kit(kit, arms, source):
    """Lay out the core-std kit from its built arms: corpora, gate fill and cases, parity-checked by its runner."""
    from perf_board import wire
    sys.path.insert(0, str(source / "bench/core-std"))
    import corpora
    import unicode_bench

    kit.mkdir()
    for image in (*CORE_STD_ARMS.values(), CORE_STD_RUNNER, CORE_STD_POLICY):
        shutil.copyfile(arms / image, kit / image)
        (kit / image).chmod(0o444 if image == CORE_STD_POLICY else 0o555)
    for sidecar in DEBUG_SIDECARS:
        if (arms / sidecar).is_dir():
            shutil.copytree(arms / sidecar, kit / sidecar)
    shutil.copyfile(source / "bench/core-std/cases.json", kit / "cases.json")
    corpora.write(kit)
    unicode_bench.write(kit)
    subprocess.run([kit / CORE_STD_ARMS["sota"], "zstd-frame", "text.bin", "text.zst"], cwd=kit, check=True,
                   capture_output=True)
    (kit / "fill").write_bytes(bytes(4096))
    check = subprocess.run([kit / CORE_STD_RUNNER, CORE_STD_APPROVAL, "check", "."], cwd=kit,
                           capture_output=True, text=True)
    bad = unicode_bench.check(kit, unicode_bench.regression())
    if check.returncode or bad:
        raise RuntimeError(f"core-std parity failed:\n{check.stdout}{check.stderr}{bad}")
    files = [p for p in sorted(kit.iterdir()) if p.is_file()] + sorted(kit.glob("paired/*/mixed.txt"))
    (kit / "kit.json").write_bytes(wire.canonical(dict(
        suite="core-std", peers={}, identities=CORE_STD_METHOD,
        files={str(p.relative_to(kit)): hashlib.sha256(p.read_bytes()).hexdigest() for p in files})))


def build_kit(name, inputs, kit, work):
    source = work / "source"
    shutil.copytree(inputs / "source", source)
    for directory in ("bench/awfy", "core/tools", "tools", "tools/tests"):
        sys.path.insert(0, str(source / directory))
    from measurement_artifacts import SHIPPING, sha256
    from scratch_xdg import scratch_xdg

    llvm = source / "tools/buck2/toolchains/llvm-files"
    rust = inputs / "rustc"
    rustc = rust / "bin/rustc"
    cargo = inputs / "cargo/bin/cargo"
    clang = llvm / "bin"
    peer = inputs / "peer-tools"
    os.environ.update(
        PATH=f"{rust / 'bin'}:{peer / 'bin'}:{clang}:{inputs / 'node/bin'}:{os.defpath}",
        LD_LIBRARY_PATH=f"{llvm / 'engine'}:{llvm / 'lib'}",
        HIRSEL_CONFIG_EXPORTER=str(source / "config-exporter"),
        HIRSEL_JOBS="2", HIRSEL_MEMORY_LIMIT="2G",
        XDG_DATA_HOME=str(work / "data"),
        HOME=str(work), TMPDIR=str(work), CARGO_HOME=str(work / "cargo"),
        HIRSEL_PERF_CARGO=str(cargo), RUSTC=str(rustc),
        RUSTFLAGS="-C linker=cc",
        SOURCE_DATE_EPOCH="946684800", LC_ALL="C",
        **scratch_xdg(work / "cache", work / "state"),
    )
    compiler = (inputs / "native-tools/hirsel").resolve(strict=True)
    runtime = inputs / "runtime/x86_64-unknown-linux-gnu/libhirsel_core_rt.a"
    identity = dict(compiler=str(compiler), runtime=str(runtime), compiler_build_profile="release",
                    runtime_archive_profile=SHIPPING, compiler_sha256=sha256(compiler),
                    runtime_archive_sha256=sha256(runtime), diagnostic=False, target="x86_64-unknown-linux-gnu")
    if name.startswith("store-"):
        data = store_kit(name, kit, work, identity, llvm)
    elif name == "checkbox":
        data = checkbox_kit(kit, work, source, identity, cargo, inputs)
    elif name == "core-std":
        core_std_kit(kit, inputs / "arms", source)
        return
    elif name == "core-std-arms":
        sys.path.insert(0, str(source))
        from bench.http import controls

        project = controls.stage(inputs / "core-std-control", "core-std", work / "core-std-ctrl")
        vendor(project, inputs)
        target = work / "core-std-target"
        subprocess.run([cargo, "build", "--offline", "--release", "--locked", "--target-dir", target, "-j2"],
                       cwd=project, check=True)
        core_std_arms(kit, target / "release" / CORE_STD_ARMS["sota"], source, identity, clang / "hirsel-clang", work)
        return
    elif name == "frames":
        from pair_frames import prepare

        prepare(source, identity, rustc, inputs / "frames-control", kit)
        return
    else:
        from perf_suites import prepare

        suite, _, shard = name.partition("-")
        artifacts = work / "shipping.json"
        artifacts.write_text(json.dumps(identity))
        tools = {"ld": clang / "ld.lld", "rustc": rustc, "cargo": cargo,
                 "clang": clang / "clang", "clang++": clang / "clang++", "cmake": inputs / "cmake/bin/cmake"}
        tools = {key: sha256(path) for key, path in tools.items() if path.is_file()}
        prepare(Namespace(
            suite=suite, shard=shard or None, artifacts=artifacts, kit=kit, work=work, jobs=2,
            sources={peer: inputs / peer for peer in ("awfy", "resid", "langarena", "goose-source")},
            goose=inputs / "goose/goose", tools=tools, strip=inputs / "strip",
            probe_bundle=inputs / "probe-bundle", packages=None,
            sdk_node_dist=inputs / "node", sdk_tarballs=[inputs / key for key in ("typescript", "node-types", "undici-types")],
            rust_toolchain=rust, cargo=cargo, peer_tools=peer, vendor=lambda project: vendor(project, inputs),
            structures_control=inputs / "structures-control" if (inputs / "structures-control").is_dir() else None,
            awfy_control=inputs / "awfy-control" if (inputs / "awfy-control").is_dir() else None,
        ))
        return
    (kit / "sr-inputs.json").write_text(json.dumps(data))


def peer_tools(inputs, output):
    sys.path.insert(0, str(inputs))
    from deb_unpack import unpack_deb

    output.mkdir()
    sysroot = output / "sysroot"
    sysroot.mkdir()
    for package in sorted(inputs.glob("*.deb")):
        unpack_deb(package, sysroot, rooted_links=True)
    # Ubuntu's linker scripts use the merged-/usr aliases created by the base image.
    for directory in ("lib", "lib64"):
        (sysroot / directory).symlink_to(f"usr/{directory}", target_is_directory=True)
    # The gcc-13 dev packages link sanitizer, OpenMP and shared libstdc++ runtimes
    # (and share docs) from packages the sysroot does not carry. No peer links
    # them, and the board snapshots kits by following every link, so the sysroot
    # holds only links that resolve inside it.
    for path in sorted(sysroot.rglob("*")):
        if path.is_symlink() and not path.exists():
            path.unlink()
    shutil.copytree(inputs / "llvm", output / "llvm")
    bin_dir = output / "bin"
    bin_dir.mkdir()
    commands = {"cc": ("clang", ""), "c++": ("clang++", "-static-libstdc++")}
    for name, (clang, flags) in commands.items():
        wrapper = bin_dir / name
        wrapper.write_text(f'''#!/bin/sh
set -eu
root="$(cd "${{0%/*}}/.." && pwd)"
exec "$root/llvm/bin/{clang}" -Qunused-arguments --sysroot="$root/sysroot" \
    --gcc-install-dir="$root/sysroot/usr/lib/gcc/x86_64-linux-gnu/13" \
    --ld-path="$root/llvm/bin/ld.lld" {flags} "$@"
''')
        wrapper.chmod(0o755)


def unpack(archive, output, prefix):
    if archive.suffix == ".zip":
        output.mkdir()
        with zipfile.ZipFile(archive) as package:
            target = output / prefix
            target.write_bytes(package.read(prefix))
            target.chmod(0o755)
        return
    with tempfile.TemporaryDirectory(dir=output.parent) as temp, tarfile.open(archive) as package:
        package.extractall(temp, filter="data")
        shutil.move(Path(temp) / prefix, output)


if __name__ == "__main__":
    if sys.argv[1] == "unpack":
        archive, destination, prefix = sys.argv[2:]
        unpack(Path(archive), Path(destination), prefix)
    elif sys.argv[1] == "peer-tools":
        provided, destination = sys.argv[2:]
        peer_tools(Path(provided).absolute(), Path(destination).absolute())
    else:
        name, provided, destination = sys.argv[1:]
        kit = Path(destination).absolute()
        with tempfile.TemporaryDirectory(dir=kit.parent) as work:
            build_kit(name, Path(provided).absolute(), kit, Path(work))
