"""Publication, archive, and minimum-profile proofs for Direct package laws.
--publish-plan [NEW_FIXTURE_DIR], --publish-leased, --publish-driver and --minimum [RECORD]
use the pinned development producer.
"""

from hashlib import sha256
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from package_capture import capture, standard_library
from tools.compiler_cycle.session import isolated_command


# Literal ordinary manifests and a frozen lock. The transport supplies no
# ownership, entry, source ordering, alias resolution or package identities.
FILES = {
    "hirsel.hcfg": b'pkg_v1.Workspace(members: ["lib", "app"])\n',
    "hirsel.lock": b'''// hirsel.lock: written by hirsel; do not edit.
pkg_v1.Lock(
    packages: [
        ("local/app@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "app",
            ),
            edges: ["local/math@1"],
        )),
        ("local/math@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "lib",
            ),
            edges: [],
        )),
    ],
)
''',
    "app/hirsel.hcfg": b'''pkg_v1.Package(
    name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("entry.hirsel", "app.start"), ("other.hirsel", "app.start"), ("main.hirsel", "main")],
    dependencies: [
        ("answer", Path(package: "local/math", major: 1, path: "../lib", authority: [])),
        ("same", Path(package: "local/math", major: 1, path: "../lib", authority: [])),
    ],
    program: Some(Program(module: Some("app.start"), function: Some("run"), grants: Some([]))),
)
''',
    "lib/hirsel.hcfg": b'''pkg_v1.Package(
    name: "local/math", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("lib.hirsel", "math")], dependencies: [],
)
''',
    "app/entry.hirsel": b'pub fn run() -> Result[(), Exit] { Error(Exit(status: value())) }\n',
    "app/other.hirsel": b'''fn value() -> u8 { answer.code(same.make()) }
pub fn other() -> Result[(), Exit] { Error(Exit(status: 39)) }
''',
    "app/main.hirsel": b'pub fn main() -> Result[(), Exit] { Error(Exit(status: 38)) }\n',
    "lib/lib.hirsel": b'''pub type Number { n: u8 }
pub fn make() -> Number { Number(n: 41) }
pub fn code(x: Number) -> u8 { x.n }
''',
}


def archive_units(repo):
    std = repo / "core/std"
    units = [("std." + p.stem.partition("-")[0], p) for p in sorted(std.glob("*.hirsel"))
             if p.stem.partition("-")[0] in {"sha256", "zstd", "zstd_encode", "crc32", "flate"}]
    return [*units, ("content", repo / "compiler/hirsel-read-source/content.hirsel"),
            ("package_archive", repo / "compiler/hirsel-read-source/archive.hirsel")]


def publication_units(repo):
    from tools.compiler_cycle.seed import guest_producer

    return [*guest_producer().units, *archive_units(repo),
            ("publish_driver", repo / "tools/self-hosting/cli_publish_driver.hirsel"),
            ("check", repo / "tools/self-hosting/cli_publish_plan.hirsel")]


def publication_component(cache, name, units, grants, limit, dest, deps=()):
    from registered_shell import standalone
    from tools.compiler_cycle import session as producer
    from tools.compiler_cycle.cache import ComponentSpec

    driver = dest.with_name("compiler")
    built = producer.cached_driver(cache, Path(__file__).resolve().parents[2] / "compiler", driver)

    def layout(seed, resolved, work):
        producer._verified_compiler(driver, built.digest)
        image = standalone(driver, seed["kit"], resolved, list(grants), work / name, limit)
        producer._verified_compiler(driver, built.digest)
        return image.read_bytes()

    spec = ComponentSpec(name, tuple(units), flags=tuple(grants), deps=(*deps, ("compiler", built.digest)))
    cache.build_component(spec, materialize=dest, mode=0o500, builder=layout)
    return dest


def publication_driver_law():
    from tools.compiler_cycle.cache import NativeBuildCache
    from tools.compiler_cycle.seed import package_units

    repo = Path(__file__).resolve().parents[2]
    units = [
        *(("source." + unit, path) for path, unit in package_units(repo / "compiler/hirsel-source")),
        *archive_units(repo),
        ("publish_driver", repo / "tools/self-hosting/cli_publish_driver.hirsel"),
        ("main", repo / "tools/self-hosting/cli_publish_driver_laws.hirsel"),
    ]
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        program = publication_component(cache, "publication-driver", units, (), 8 << 20, Path(tmp) / "driver")
        result = subprocess.run(isolated_command(program), env={}, capture_output=True)
        assert result.returncode == 0 and not result.stdout and not result.stderr, result
        print("checked publication driver closure, opaque history, route trust, single-member path proof and floor/diamond refusals")


def _pub_constant(name, digest):
    return f'fn {name}() -> Bytes {{ b"{"".join(f"\\x{b:02x}" for b in bytes.fromhex(digest))}" }}\n'.encode()

def _pub_metadata(owner):
    from itertools import accumulate
    return (f"fn unit_names() -> List[String] {{ [{', '.join(f'\"{n}\"' for n, _ in owner)}] }}\n"
            f"fn unit_ends() -> List[u64] {{ [{', '.join(map(str, accumulate(len(s) for _, s in owner)))}] }}\n").encode()

def _pub_bind(work, obj, sources):
    import struct
    from tools.compiler_cycle.errors import Refused
    first, end, size = struct.unpack_from("<3Q", obj)
    targets = (".Lproof_root", ".Lproof_regular", ".Lproof_dir", ".Lproof_dir")
    if not (first and first + 64 * len(targets) == end and end < size < len(obj) - 24) or obj[24 + first:24 + end] != (b"\x0f\x0b" + b"\xcc" * 62) * len(targets):
        raise Refused("invalid publication slot layout")
    (work / "program").write_bytes(obj)
    lines = [f'.incbin "program",24,{first}', *[s for t in targets for s in (f"    jmp {t}", "    .fill 59,1,0xcc")],
             f'.incbin "program",{24 + end},{size - end}', '.section .rodata,"a",@progbits', '.Lpool:', f'.incbin "program",{24 + size}']
    (work / "program.s").write_text("\n".join(lines) + "\n")
    for name, data in sources:
        (work / name).write_bytes(data)
    objs = ("prepared_entry", "checker-files-x86_64", "checker-stat-x86_64")
    for name in objs:
        subprocess.run(["as", "--64", *(["--defsym", "PUBLICATION=1"] if name == "prepared_entry" else []), "-o", name + ".o", name + ".s"], cwd=work, check=True)
    subprocess.run(["ld", "-static", "--gc-sections", "-z", "noexecstack", "-o", "cli", *(n + ".o" for n in objs)], cwd=work, check=True)
    return (work / "cli").read_bytes()


def publication_entry(repo, standard, issuer):
    sys.path.insert(0, str(repo / "compiler/hirsel-compiler"))
    from project_codec import declarations
    helpers = declarations("main", "MAX_REQUEST_BYTES parse_u64 hex_digest", repo / "compiler/hirsel-compiler")
    entry = repo / "tools/self-hosting/cli_publish_main.hirsel"
    return ("main", b"\n".join([*(h.encode() for h in helpers), _pub_constant("standard_pin", sha256(standard).hexdigest()),
                               entry.with_name("cli_publish_registry_laws.hirsel").read_bytes(),
                               issuer.read_bytes(), entry.read_bytes()]))



def publication_standard(repo):
    from tools.compiler_cycle.cache import stage_config_export
    exporter = stage_config_export(repo)
    return capture(standard_library(repo / "core/std", Path(exporter["exporter"])))


def publication_law(destination=None):
    from tools.compiler_cycle.cache import NativeBuildCache

    repo = Path(__file__).resolve().parents[2]
    standard = publication_standard(repo)
    issuer = repo / "tools/self-hosting/cli_publish_plan_laws.hirsel"
    units = [*publication_units(repo), publication_entry(repo, standard, issuer)]
    files = {path: data.replace(b"local/", b"fixture.test/") for path, data in FILES.items()}

    # packages §1 production files in byte order, default MEM-34 values, two aliases of one library.
    def field(data):
        assert len(data) < 128
        return bytes([len(data)]) + data

    def root(data):
        domain = b"hirsel.library-root.v1"
        return sha256(len(domain).to_bytes(8, "little") + domain + len(data).to_bytes(8, "little") + data).digest()

    def header(name):
        return (b"\x07\0\x06\0" + field(b"fixture.test/" + name) + b"\x01\0\0\0\x09charge-v1"
                b"\x80\x80\x80\x08\x80\x80\x80\x20\x80\x20\x80\x80\x80\x10")

    leaf = (header(b"math") + b"\0\x01\x0alib.hirsel\x01\x04math" + field(files["lib/lib.hirsel"]) + b"\0\0")
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        work = Path(tmp)
        launch = proof_fixture(cache, work, "publication-plan", units, publication_component)

        def run(rows, mode="single"):
            raw = capture(rows)
            args = ["--package", "app", sha256(raw).hexdigest()]
            return launch(args + (["--all"] if mode == "all" else []), raw)

        raw = capture(files)
        pin = sha256(raw).hexdigest()
        args = ["--package", "app", pin]
        usage = b"expected --package MEMBER SHA256 [--std N SHA256] [--all]"
        for words, data, why in (
            (["--package", "absent", pin], raw, b"hirsel.hcfg:1: missing selected member"),
            (args + ["--offline"], raw, usage),
            (args[:-1], raw, usage),
            ([], raw, usage),
            (args, raw[:-1], b"capture digest mismatch"),
            (args, raw + raw, b"capture digest mismatch"),
            (args + ["--std", "1", "0" * 64], b"!" + raw, b"std capture digest mismatch"),
            (args + ["--std", "1", sha256(b"!").hexdigest()], b"!" + raw, b"untrusted standard library"),
        ):
            refused = launch(words, data)
            assert (refused.returncode, refused.stdout, refused.stderr) == (2, b"", why + b"\n"), refused

        with_std = args + ["--std", str(len(standard)), sha256(standard).hexdigest()]
        unused = launch(with_std, standard + raw)
        assert (unused.returncode, unused.stdout, unused.stderr) == (2, b"", b"unused frozen std@1\n"), unused

        for mode, edge in (("single", b"\x01" + root(leaf)), ("all", b"\x02" + root(leaf) + b"\0\0")):
            child = field(b"fixture.test/math") + b"\x01" + edge
            head = (header(b"app") + b"\x02\x06answer" + child + b"\x04same" + child
                    + b"\x03\x0centry.hirsel\x02\x03app\x05start" + field(files["app/entry.hirsel"])
                    + b"\x0bmain.hirsel\x01\x04main" + field(files["app/main.hirsel"])
                    + b"\x0cother.hirsel\x02\x03app\x05start" + field(files["app/other.hirsel"]) + b"\0\0")
            result = run(files, mode)
            assert result.returncode == 0 and not result.stderr, result
            data = result.stdout
            assert data[:43] == b"HIRSCLOS\x01\x06" + root(head) + b"\x02", data[:43]
            at = 43
            for digest, expected in sorted(((root(head), head), (root(leaf), leaf))):
                assert data[at:at+33] == b"\x06" + digest
                at += 33
                size = data[at]
                at += 1
                if size >= 128:
                    assert 0 < data[at] < 128
                    size = size - 128 + (data[at] << 7)
                    at += 1
                assert subprocess.check_output(["zstd", "-qd"], input=data[at:at+size]) == expected
                at += size
            assert at == len(data)

        for member, mode in (("app", "single"), ("lib", "all")):
            path = f"{member}/hirsel.hcfg"
            too_old = {**files, path: files[path].replace(b"0.6.0", b"0.5.0")}
            refused = run(too_old, mode)
            expected = (f'{path}: min_hirsel: this Hirsel writes package encoding 7, '
                        'which Hirsel 0.6.0 first reads; declare at least "0.6.0"\n')
            assert (refused.returncode, refused.stdout, refused.stderr) == (2, b"", expected.encode()), refused

        changed = {**files, "lib/lib.hirsel": files["lib/lib.hirsel"].replace(b"n: 41", b"n: 42")}
        refused = run(changed, "all")
        assert refused.returncode == 2 and not refused.stdout and (
            b"publish: lib/hirsel.hcfg: cannot prove min_hirsel 0.6.0 for fixture.test/math@1: "
            b"check under v0.6.0-pre exited 2\ninvalid closure" in refused.stderr), refused
        for rows, why in (
            (changed, b"dependency fixture.test/math@1 1.0.0 has no authenticated release locator at https://fixture.test"),
            (FILES, b"local/app@1"),
            ({**files, "hirsel.lock": b""}, b"frozen member lock mismatch"),
            ({**files, "lib/lib.hirsel": b"pub fn bad() -> bool { 7u8 }"}, b"lib/lib.hirsel"),
        ):
            refused = run(rows)
            assert refused.returncode == 2 and not refused.stdout and why in refused.stderr, refused
        if destination:
            import shutil
            dest = Path(destination)
            dest.mkdir(mode=0o700)
            for image in ("proof", "checker"):
                shutil.copy2(work / image, dest / image)
            (dest / "scratch").mkdir(mode=0o700)
            (dest / "capture").write_bytes(raw)
            print("private proof", dest, *args)
        print("checked publication closure, exact and floor roots, minimum and preflight refusals and a failed dependency check")


def proof_fixture(cache, work, name, units, build):
    from cli_dev_loop import component

    repo = Path(__file__).resolve().parents[2]
    sources = repo / "tools/self-hosting"
    anchor = work / "scratch"
    anchor.mkdir(mode=0o700)
    names = "XDG_CONFIG_HOME,HIRSEL_NO_RESIDENT,HIRSEL_TOOLCHAIN,HIRSEL_COMPILER_SELECTED_BY"
    from tools.compiler_cycle.seed import package_units
    reader = [("source." + unit, path) for path, unit in package_units(repo / "compiler/hirsel-source")]
    reader.extend(archive_units(repo))
    child = component(cache, "minimum-child", [*reader, ("main", sources / "cli_publish_child.hirsel")],
                      ("--dir", ".", "--grant", f"Env={names}"), 8 << 20, work / "checker")
    pin = sha256(child.read_bytes()).hexdigest().upper()
    profile = f"minimum-{'ab'*32}:{pin}:hirsel:=check,=proof.hpkg,=--store,=compiler,=--offline:{names}:work"
    common = [("std.hex", repo / "core/std/hex.hirsel"), ("minimum", sources / "cli_publish_minimum.hirsel")]
    program = build(cache, name, [*common, *units], ("--dir", ".", "--grant", "Exec=" + profile),
                    16 << 20, work / "proof", deps=(("checker", pin.lower()),))

    def launch(args, data, wrong=False):
        image = program if wrong else child
        run = subprocess.run([*isolated_command(program)[:-2], "--dev", "/dev", "--proc", "/proc",
                              "--ro-bind", "/usr/bin/dash", "/setup", "--ro-bind", image, "/checker",
                              "--bind", anchor, "/work", "--", "/setup", "-c",
                              'cd /work && exec 3</checker 4</work && exec /candidate "$@"', "proof", *args],
                             env={}, input=data, capture_output=True)
        assert not list(anchor.iterdir())
        return run
    return launch


def publication_sources(repo, units):
    from tools.compiler_cycle.cache import _read_regular_nofollow
    from tools.compiler_cycle.errors import Refused
    from tools.compiler_cycle.seed import package_units

    owner = [(name, _read_regular_nofollow(src) if isinstance(src, Path) else src) for name, src in units]
    library = [unit for unit in owner if unit[0] == "std.json"]
    if not library:
        return owner
    expected = [_read_regular_nofollow(path) for path, module in package_units(repo / "core/std")
                if module == "json"]
    if [src for _, src in library] != expected:
        raise Refused("publication std.json differs from its manifest inventory")
    return [unit for unit in owner if unit[0] != "std.json"] + library


def publication_library_law(repo, cache, work, owner):
    from cli_dev_loop import component
    from tools.compiler_cycle import development
    from tools.compiler_cycle.errors import Refused
    from tools.compiler_cycle.seed import guest_producer, package_units

    sys.path.insert(0, str(repo / "tools/tests"))
    import minimum_profile

    library = [("std.json", path.read_bytes()) for path, module in package_units(repo / "core/std")
               if module == "json"]
    program = publication_sources(repo, owner)
    assert publication_sources(repo, owner[:1] + library + owner[1:]) == program + library, "std.json before main"
    changed = [("std.json", library[0][1] + b"\n"), *library[1:]]
    for invalid in [library[:-1], library[::-1], changed]:
        try:
            stage_proof(cache, work, owner[:1] + invalid + owner[1:])
        except Refused as e:
            assert str(e) == "publication std.json differs from its manifest inventory", e
        else:
            raise AssertionError("unverified std.json entered publication library")
        assert not (work / "builder").exists() and not (work / "proof").exists()

    proof = minimum_profile.proof_units(repo)
    other = proof[-1][1].replace(b"pub fn main(", b"fn original(") + (
        b"\npub fn main(d: Dir, e: Exec) -> Result[(), Exit] waits { "
        b"let _ = host.open_regular(d, result.unwrap(host.component(b\"root.pub\"))) "
        b"Ok(()) }\n")
    try:
        stage_proof(cache, work, [*proof[:-1], ("main", other)], publication=True)
    except Refused as e:
        assert str(e) == "scratch view requires the verified publication entry", e
    else:
        raise AssertionError("scratch view reached an unrelated entry")
    assert not (work / "builder").exists() and not (work / "proof").exists()

    graph = publication_sources(repo, proof)
    kit = development.open_development(work)["kit"]
    raw, entry = publication_builder(graph, kit)
    law = Path(__file__).with_name("cli_publish_staging_laws.hirsel").read_bytes()
    units = [*guest_producer().units, ("main", entry + law)]
    checker = component(cache, "publication-staging", units, (), 16 << 20, work / "staging")
    result = subprocess.run(isolated_command(checker), env={}, input=raw, capture_output=True)
    assert (result.returncode, result.stdout, result.stderr) == (0, b"std.json library checked\n", b""), result
    print("checked publication library ownership, source offsets and compact document types")


def publication_builder(owner, kit, *, publication=False):
    shell, descriptor = kit
    raw = shell + b"".join(source for _, source in owner)
    signatures = "[true, true]" if publication else "[true]"
    entry = (_pub_metadata(owner) + f"fn unit_signatures() -> List[bool] {{ {signatures} }}\n".encode()
             + _pub_constant("source_pin", sha256(raw).hexdigest())
             + _pub_constant("descriptor_pin", descriptor)
             + f"fn shell_size() -> u64 {{ {len(shell)} }}\n".encode()
             + Path(__file__).with_name("cli_publish_builder.hirsel").read_bytes())
    return raw, entry


def stage_proof(cache, work, units, *, publication=False):
    from cli_dev_loop import component
    from tools.compiler_cycle import development, seed
    from tools.compiler_cycle.cache import ComponentSpec
    from tools.compiler_cycle.errors import Refused
    from tools.lib.atomic import atomic_write_bytes

    repo = Path(__file__).resolve().parents[2]
    sources = repo / "tools/self-hosting"

    def verified_graph():
        owner = publication_sources(repo, units)
        if publication:
            import minimum_profile
            if owner != publication_sources(repo, minimum_profile.proof_units(repo)):
                raise Refused("scratch view requires the verified publication entry")
            contract = (sources / "proof_view_contract.hirsel").read_bytes()
            if sha256(contract).hexdigest() != "e9f6eedf985e2af9cec492e919d475bc27b283441fa7fae3f2f5ab03748d68d8":
                raise Refused("private proof view ABI changed")
            owner.insert(1, ("proof_view", contract))
        return owner

    owner = verified_graph()
    compiler = seed.read_sources(repo / "compiler")
    _, entry = publication_builder(owner, development.open_development(work)["kit"], publication=publication)
    build_units = [(name, data) for name, data in compiler[1] if name != "main"]
    assembly = []
    deps = []
    if publication:
        build_units.extend(("native", sources / name) for name in ("prepared_link.hirsel", "prepared_publication.hirsel"))
        assembly = [(n, sources / n) for n in ("prepared_entry.s", "prepared_proof.s", "dir-view-x86_64.s",
                                               "checker-stat-x86_64.s", "checker-files-x86_64.s")]
        deps.append(("linker", sha256(Path(__file__).read_bytes()).hexdigest()))
    emitter = "cli_publish_prepared.hirsel" if publication else "cli_publish_layout.hirsel"
    grants = (sources / "cli_publish_grants.hirsel").read_bytes()
    build_units.append(("main", entry + grants + (sources / emitter).read_bytes()))
    builder = component(cache, "publication-builder", build_units, (), 16 << 20, work / "builder")
    digest = sha256(builder.read_bytes()).hexdigest()

    def layout(producer, resolved, tmp):
        if sha256(builder.read_bytes()).hexdigest() != digest:
            raise Refused("publication builder changed")
        data = producer["kit"][0] + b"".join(src for _, src in resolved[:len(owner)])
        run = subprocess.run(isolated_command(builder), input=data, capture_output=True, env={})
        if run.returncode or run.stderr:
            raise Refused(f"publication layout refused ({run.returncode}): {run.stderr[:500]!r}")
        image = _pub_bind(tmp, run.stdout, resolved[len(owner):]) if publication else run.stdout
        if not image.startswith(b"\x7fELF") or len(image) > 16 << 20:
            raise Refused("invalid publication image")
        return image

    spec = ComponentSpec("publication-leased", (*owner, *assembly), deps=(("builder", digest), *deps))
    result = cache.build_component(spec, builder=layout)
    if compiler != seed.read_sources(repo / "compiler") or owner != verified_graph():
        raise Refused("publication sources changed during build or reuse")
    proof = work / "proof"
    if proof.is_symlink():
        raise Refused(f"refusing to materialize over symlink: {proof}")
    atomic_write_bytes(proof, result.data, mode=0o500)
    print("leased proof", result.digest, len(result.data), flush=True)


def leased_law():
    from tools.compiler_cycle.cache import NativeBuildCache

    repo = Path(__file__).resolve().parents[2]
    sources = repo / "tools/self-hosting"
    standard = publication_standard(repo)
    files = {path: data.replace(b"local/", b"fixture.test/") for path, data in FILES.items()}
    raw = capture(files)
    args = ["--package", "app", sha256(raw).hexdigest()]
    # The same ordinary exec.spawn used by --publish-plan must not arm a LEASED profile.
    owner = [("worker", sources / "minimum_contract.hirsel"), ("std.hex", repo / "core/std/hex.hirsel"),
             ("minimum", sources / "cli_publish_minimum.hirsel"), *publication_units(repo),
             publication_entry(repo, standard, sources / "cli_publish_plan_laws.hirsel")]
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        work = Path(tmp)
        staging = work / "library"
        staging.mkdir()
        publication_library_law(repo, cache, staging, owner)
        stage_proof(cache, work, owner)
        anchor = work / "scratch"
        anchor.mkdir(mode=0o700)
        program = work / "proof"
        r = subprocess.run([*isolated_command(program)[:-2], "--dev", "/dev", "--proc", "/proc",
                            "--ro-bind", "/usr/bin/dash", "/setup", "--bind", anchor, "/work",
                            "--", "/setup", "-c", 'cd /work && exec 3</work && exec /candidate "$@"', "proof", *args],
                           env={}, input=raw, capture_output=True)
        assert (r.returncode, r.stdout, r.stderr) == (2, b"",
            b"publish: app/hirsel.hcfg: cannot prove min_hirsel 0.6.0 for fixture.test/app@1: run tagged check: denied\n"), r
        assert not list(anchor.iterdir())
        print("leased publication denied ordinary spawn and removed the staged proof")


def minimum_law(record=None):
    import base64
    import json
    from cli_dev_loop import component

    tag = "v0.5.0-pre"
    if record is not None:
        envelope = Path(record).read_bytes()
        assert sha256(envelope).hexdigest() == "552d1c9a51325c5df64d5ff7d177bee5b5fcadd41702c597d61656400c19550c"
        tag = json.loads(base64.b64decode(json.loads(envelope)["payload"], validate=True))["tag"]
        print("pinned record", tag, flush=True)
    core = tag.removeprefix("v").split("-", 1)[0].split(".")
    from tools.compiler_cycle.cache import NativeBuildCache

    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        law = Path(__file__).with_name("cli_publish_minimum_laws.hirsel")
        launch = proof_fixture(cache, Path(tmp), "minimum-law", [("main", law)], component)
        for wrong, expected in ((True, (103, b"")), (False, (0, b"checked\n"))):
            run = launch(core, b"", wrong)
            assert (run.returncode, run.stdout) == expected and not run.stderr, run
        print("minimum check passed, exact offline arguments and closure, refused image, record and child error")


if __name__ == "__main__":
    handlers = {"--publish-plan": publication_law, "--publish-leased": leased_law, "--publish-driver": publication_driver_law, "--minimum": minimum_law}
    if not sys.argv[1:2] or sys.argv[1] not in handlers:
        sys.exit(f"usage: package_shell_laws.py ({' | '.join(handlers)}) [args...]")
    handlers[sys.argv[1]](*sys.argv[2:])
