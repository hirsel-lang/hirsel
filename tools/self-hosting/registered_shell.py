"""Build and check Direct programs on the registered Linux shells."""
import ctypes
import fcntl
import hashlib
import io
import json
import mmap
import os
from pathlib import Path
import resource
import signal
import stat
import struct
import subprocess

import bootstrap

WORKER_LIMIT = 4 << 20


def words(*values):
    return struct.pack(f"<{len(values)}Q", *values)


def registered_shell(work, arch="x86_64"):
    tool = [os.environ["HIRSEL_DIRECT_KIT"], f"{arch}-unknown-linux-gnu"]
    origins = [hashlib.sha256(side).hexdigest() for side in (b"producer", b"target")]
    files = [os.environ["HIRSEL_KIT_" + name] for name in
             ("KERNEL", "PROVIDER", "SUPERVISOR", "LOADER", "PROVIDER_" + arch.upper())]
    inputs = [*origins, *files, os.environ["HIRSEL_TARGET_SHELL_" + arch.upper()]]
    edge = subprocess.check_output([*tool, "pin", *inputs]).strip()
    root = work / ("kit" if arch == "x86_64" else f"kit-{arch}")
    subprocess.run([*tool, "compose", root, edge, *inputs], check=True)
    shell = subprocess.check_output([*tool, "shell", root, edge])
    row, = json.loads((root / "hirsel-core-toolchain.json").read_text())["native_kits"]
    # Target input 10 is the registered shell descriptor the layout must reproduce.
    return shell, bytes(dict(row["target"]["inputs"])[10]).hex()


def standalone(compiler, kit, units, grants, dest, limit=WORKER_LIMIT):
    shell, descriptor = kit
    result = subprocess.run(
        [compiler, "standalone", "--shell", str(len(shell)), "--descriptor", descriptor, *grants,
         *(f"{name}:{len(text)}" for name, text in units)],
        input=shell + b"".join(text for _, text in units), capture_output=True)
    if result.returncode or result.stderr or not result.stdout:
        raise SystemExit(f"standalone layout of {dest.name} failed: {result.returncode} {result.stderr!r}")
    if len(result.stdout) > limit:
        raise SystemExit(f"{dest.name} exceeds its {limit}-byte output budget")
    partial = dest.with_name(dest.name + ".partial")
    fd = os.open(partial, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o700)
    with os.fdopen(fd, "wb") as out:
        out.write(result.stdout)
    os.rename(partial, dest)
    return dest


def unit_file(name, file):
    if name == "core.sha3":
        return Path("core/core/sha3.hirsel")
    if name.startswith("std."):
        return Path(f"core/std/{file}.hirsel")
    return Path(f"compiler/hirsel-{file}.hirsel")


SOURCE_UNITS = [
    ("source.lex", "source/lex"), ("source.number", "source/number"), ("source.hcfg", "source/hcfg"), ("source.hcfg", "source/keys"), ("source.syntax", "source/syntax"),
    ("source.syntax", "source/syntax_items"), ("source.syntax", "source/syntax_copy"),
]


def with_source(compiler, kit, worker, main, dest, *, root, layout):
    units = [(name, (root / unit_file(name, file)).read_bytes()) for name, file in [*SOURCE_UNITS, *worker]]
    return layout(compiler, kit, [*units, ("main", main)], [], dest, WORKER_LIMIT)


def expect(result, code, stdout, stderr=b""):
    if (result.returncode, result.stdout, result.stderr) != (code, stdout, stderr):
        raise SystemExit(f"expected {code} {stdout[:80]!r} {stderr!r}, got {result}")


def check_source_map(compiler, kit, work):
    units = [("lex", Path("compiler/hirsel-source/lex.hirsel").read_bytes()),
             ("main", Path("tools/target-shell/identifiers.hirsel").read_bytes())]
    program = standalone(compiler, kit, units, [], work / "identifiers")

    def observe(args, code, stdout):
        expect(subprocess.run([program, *args], capture_output=True), code, stdout)

    observe(["fn greet(first: String) { greet(first) }"], 0, b"greet=2\nfirst=2\nString=1\n")
    names = "".join(f"name_{i} " for i in range(129))
    observe([names * 2], 0, "".join(f"name_{i}=2\n" for i in range(129)).encode())
    observe(['"bad'], 65, b"")
    observe([], 64, b"")


def check_capabilities(compiler, kit, work):
    program = standalone(
        compiler, kit, [("main", Path("tools/target-shell/capabilities.hirsel").read_bytes())],
        ["--dir", "root", "--grant", "Env=BUILD_*,INVALID", "--grant", "ReadOnlyDir=root"],
        work / "capabilities")
    cwd = work / "capabilities-cwd"
    root = cwd / "root"
    child = root / "child"
    child.mkdir(parents=True)
    for directory in (root, child):
        (directory / "protected").write_bytes(b"unchanged")
    os.symlink("../protected", child / "link")
    os.symlink("..", child / "middle")
    for directory in ("from", "taken"):
        (child / directory).mkdir()
    (child / "from/marker").write_bytes(b"")
    (child / "file").write_bytes(b"")
    os.symlink("taken", child / "aim")
    os.symlink("taken", child / "unlinked")
    deep = child.joinpath("tree", *(f"d{i}" for i in range(20)))
    deep.mkdir(parents=True)
    (deep / "leaf").write_bytes(b"")
    for i in range(200):
        (child / f"tree/d0/n{i:03}").write_bytes(b"")
    os.symlink("../file", child / "tree/flink")
    os.symlink("../taken", child / "tree/dlink")
    listed = child / "listed"
    (listed / "d").mkdir(parents=True)
    for name in ("f", "n" * 250, *(f"e{i:03}" for i in range(300))):
        (listed / name).write_bytes(b"")
    os.symlink("f", listed / "l")
    os.mkfifo(listed / "p")
    env = {b"PRIVATE": b"excluded", b"INVALID": b"\xff", b"BUILD_OTHER": b"other",
           b"BUILD_INPUT": b"from snapshot\n"}

    def run(arg):
        with subprocess.Popen([program, arg], cwd=cwd, env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as process:
            stdout, stderr = process.communicate()
        return subprocess.CompletedProcess(process.pid, process.returncode, stdout, stderr)

    result = run("observed")
    expect(result, 0, b"from snapshot\n")
    if (child / "observed").read_bytes() != result.stdout or (cwd / "observed").exists():
        raise SystemExit("capability write escaped its granted directory")
    for directory in (root, child):
        if (directory / "protected").read_bytes() != b"unchanged":
            raise SystemExit("read-only grant allowed a write")
    if not (child / "moved/marker").exists() or (child / "from").exists() or (child / "again").exists():
        raise SystemExit("directory rename moved the wrong entry")
    if not ((child / "aim").is_symlink() and (child / "taken").is_dir() and (child / "file").is_file()):
        raise SystemExit("a refused directory rename changed its operands")
    made = child / "made"
    if (made.lstat().st_mode & 0o7777, (child / "other").exists()) != (0o700, False):
        raise SystemExit("directory creation made the wrong entries")
    if (child / "tree").exists() or (child / "made/inner").exists() or not (child / "made").is_dir():
        raise SystemExit("tree removal removed the wrong entries")
    gone = ("staged", "kept", "over", "made/over", "spare", "full", "unlinked", "other", "opened",
            "named")
    if ((child / "renamed").read_bytes() != b"staged" or any(os.path.lexists(child / n) for n in gone)
            or not (child / "taken").is_dir()):
        raise SystemExit("file rename or removal changed the wrong entries")
    if (child / "positioned").read_bytes() != b"abXYef\0\0z":
        raise SystemExit("positioned writes changed the wrong bytes")
    temps = sorted(child / n for n in os.listdir(child) if n.startswith(("tmp-", "h")) or n == "a")
    pid = f"tmp-h{result.args:x}x"
    if (len(temps) != 2 or not all(t.name.startswith(pid) and t.name[len(pid):].isalnum()
                                   and t.lstat().st_mode & 0o7777 == 0o700 for t in temps)
            or sorted(os.listdir(t) for t in temps) != [[], ["in"]]):
        raise SystemExit(f"temporary directories are wrong: {[t.name for t in temps]}")
    def records(path):
        raw, out = path.read_bytes(), []
        while raw:
            size = int.from_bytes(raw[1:3], "little")
            out.append((raw[0], raw[3:3 + size].decode()))
            raw = raw[3 + size:]
        return sorted(out)

    def kinds(directory, names):
        order = (stat.S_IFREG, stat.S_IFDIR, stat.S_IFLNK)
        return sorted((order.index(stat.S_IFMT(m)) if stat.S_IFMT(m) in order else 3, n)
                      for n in names for m in [(directory / n).lstat().st_mode])

    shown = kinds(listed, os.listdir(listed))
    top = kinds(child, set(os.listdir(child)) - {"listing", "relisting", "top", "observed"})
    if (records(child / "listing"), records(child / "relisting"), records(child / "top")) != (shown, shown, top):
        raise SystemExit("directory listing records are wrong")
    root.rename(cwd / "moved")
    refused = run("never")
    if refused.returncode != 103 or refused.stdout or (cwd / "moved/child/never").exists():
        raise SystemExit(f"moved grant root was not refused: {refused}")


def task_program(driver, work, name, source, grants="", policy=None, *, function="main"):
    package = work / name
    package.mkdir()
    if policy is not None:
        (package / "profiles.hcfg").write_text(policy)
    entry = "" if function == "main" else f'function: Some("{function}"), '
    (package / "hirsel.hcfg").write_text(f"""pkg_v1.Package(
    name: "local/{name}", version: "1.0.0", min_hirsel: "0.6.0",
    charge: ChargeV1, sources: [("main.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("main"), {entry}grants: Some([{grants}]))),
)
""")
    (package / "main.hirsel").write_bytes(source)
    program = package / "program"
    subprocess.run([driver, "build", package, "--backend", "cranelift", "-o", program],
                   cwd=package, env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
    return program


def check_uncaught(driver, compiler, kit, work):
    differences = []

    def compare(name, source, prefix, authority="", units=(), grants=(), plain=None):
        reference = task_program(driver, work, name, source, authority)
        oracle = subprocess.run([reference], cwd=work, capture_output=True)
        if oracle.returncode != 101 or oracle.stdout or not oracle.stderr.startswith(prefix):
            raise SystemExit(f"unexpected Cranelift failure for {name}: {oracle}")
        logical = f"local/{name}@1/main.hirsel"
        direct = standalone(compiler, kit, [*units, (logical, source)], grants, work / (name + "-shell"))
        images = [direct]
        if not grants:
            raw_source = source if plain is None else plain
            result = subprocess.run([compiler, "native", f"{logical}:{len(raw_source)}"],
                                    input=raw_source, capture_output=True)
            expect(result, 0, result.stdout)
            raw = work / (name + "-raw")
            raw.write_bytes(result.stdout)
            raw.chmod(0o700)
            images.append(raw)
        for image in images:
            actual = subprocess.run([image], cwd=work, capture_output=True)
            if (actual.returncode, actual.stdout, actual.stderr) != (
                    oracle.returncode, oracle.stdout, oracle.stderr):
                differences.append(f"{image.name}: expected {oracle.returncode} {oracle.stdout!r} "
                                   f"{oracle.stderr!r}, got {actual}")

    compare("index_cleanup", b"""resource type Note { err: Stderr } drop(n) {
    let _ = stderr.write(n.err, "cleanup\\n")
}
fn read(xs: Bytes, i: u64) -> u8 { xs[i] }
pub fn main(err: Stderr) -> Result[(), Exit] waits {
    let Ok(note) = Note(err: err) else { fail("note") }
    let _ = read([1u8], 1)
    Ok(())
}
""", b"cleanup\nBounds at ", "Stderr")
    quotient = b"fn quotient(x: i64) -> i64 { 42 / x }\n"
    compare("divide", quotient + b"""
pub fn main() -> Result[(), Exit] {
    let _ = quotient(0)
    Ok(())
}
""", b"Division at ", plain=quotient + b"fn main() -> i64 { quotient(0) }\n")
    compare("handled", quotient + b"""fn add(x: u8) -> u8 { x + 1 }
pub fn main() -> Result[(), Exit] {
    let Ok(Error(_)) = isolate(fn() -> i64 { quotient(0) }) else { fail("not caught") }
    let _ = add(255)
    Ok(())
}
""", b"Overflow at ")
    contract = Path("core/std/tests/dir.hirsel").read_bytes()
    start = contract.index(b"fn create_temp_small_name(")
    end = contract.index(b"\n}", start) + 2
    source = contract[start:end].replace(b"dir.create_temp(", b"std.dir.create_temp(") + b"""
pub fn main(d: Dir) -> Result[(), Exit] waits {
    assert(create_temp_small_name(d))
    Ok(())
}
"""
    units = [(f"std.{name}", Path(f"core/std/{name}.hirsel").read_bytes())
             for name in ("path_pattern", "path", "file", "dir")]
    grant = work / "grant"
    grant.mkdir()
    compare("temp_bounds", source, b"Bounds at @toolchain/std@1/dir.hirsel:", 'Dir("grant")', units, ["--dir", "grant"])
    if any(grant.iterdir()):
        raise SystemExit("Bounds failure changed the granted directory")
    if differences:
        raise SystemExit("\n".join(differences))


def check_entry_targets(driver, compiler, x86, arm, work, arm_runner):
    def paired(name, source, authority, grants, cases, wrapper=b""):
        reference = task_program(driver, work, name, source + wrapper, authority,
                                 function="run" if wrapper else "main")
        units = [(f"local/{name}@1/main.hirsel", source)]
        native = standalone(compiler, x86, units, grants, work / (name + "-x86"))
        other = standalone(compiler, arm, units, grants, work / (name + "-arm"))
        for args, data, status, out, err in cases:
            def observe(command):
                return subprocess.run([*command, *args], input=data, cwd=work, capture_output=True)

            oracle = observe([reference])
            expect(oracle, status, out, err)
            for command in ([native], [*arm_runner, other]):
                expect(observe(command), oracle.returncode, oracle.stdout, oracle.stderr)

    # PROG-3 requires a Result entry. Keep the scalar body intact in the reference package.
    paired("plain", b"fn main() -> i64 { 0 }\n", "", [], [([], b"", 0, b"", b"")], b"""
pub fn run() -> Result[(), Exit] {
    if main() == 0 { Ok(()) } else { Error(Exit(status: 1)) }
}
""")
    paired("empty_lists", Path(__file__).with_name("empty_lists.hirsel").read_bytes(), "", [], [([], b"", 0, b"", b"")])
    paired("entry_site", b"""fn quotient(x: i64) -> i64 { 42 / x }
pub fn main() -> Result[(), Exit] {
    let _ = quotient(0)
    Ok(())
}
""", "", [], [([], b"", 101, b"", b"Division at local/entry_site@1/main.hirsel:1:30\n")])
    paired("stdio", b"""pub fn main(argv: Args, input: Stdin, out: Stdout, err: Stderr) -> Result[(), Exit] waits {
    let Some(tag) = args.get(argv, 0) else { return Error(Exit(status: 64)) }
    stderr.write(err, tag) ?=> |_| Exit(status: 73)
    let mut buf: Bytes = list.with_capacity(17)
    loop {
        list.clear(mut buf)
        let n = stdin.read(input, mut buf, Never) ?=> |_| Exit(status: 74)
        if n == 0 { break }
        stdout.write_bytes(out, buf) ?=> |_| Exit(status: 75)
    }
    Ok(())
}
""", "Stdin, Stdout, Stderr", [], [
        (["echo"], bytes(range(256)), 0, bytes(range(256)), b"echo"),
        ([], b"", 64, b"", b""),
    ])
    root = work / "readonly"
    root.mkdir()
    (root / "value").write_bytes(b"registered\n")
    (work / "outside").write_bytes(b"private\n")
    (root / "escape").symlink_to("../outside")
    paired("read_dir", b"""pub fn main(d: Dir, out: Stdout) -> Result[(), Exit] waits {
    let Error(Denied) = host.open(d, "value", Write) else { return Error(Exit(status: 65)) }
    let Error(Denied) = host.open(d, "escape", Read) else { return Error(Exit(status: 66)) }
    let Ok(meta) = host.stat(d, "value") else { return Error(Exit(status: 71)) }
    let File = meta.kind else { return Error(Exit(status: 74)) }
    assert(meta.size == 11)
    let Ok(take f) = host.open(d, "value", Read) else { return Error(Exit(status: 67)) }
    let mut file = take f
    let Error(refused) = host.write(mut file, b"wrong") else { return Error(Exit(status: 72)) }
    let Denied = refused.error else { return Error(Exit(status: 73)) }
    assert(refused.written == 0)
    let mut buf: Bytes = list.with_capacity(32)
    let Ok(11) = host.read(mut file, mut buf) else { return Error(Exit(status: 68)) }
    host.close(take file) ?=> |_| Exit(status: 69)
    stdout.write_bytes(out, buf) ?=> |_| Exit(status: 70)
    Ok(())
}
""", 'ReadOnlyDir("readonly"), Stdout', ["--grant", "ReadOnlyDir=readonly"],
           [([], b"", 0, b"registered\n", b"")])
    if (root / "value").read_bytes() != b"registered\n" or (work / "outside").read_bytes() != b"private\n":
        raise SystemExit("read-only access changed a file")

    shell, pin = arm
    source = b"fn main(c: Clock) -> Result[(), Exit] { Ok(()) }\n"
    refused = subprocess.run([compiler, "standalone", "--shell", str(len(shell)), "--descriptor", pin,
                              "--grant", "Clock", f"main:{len(source)}"], input=shell + source, capture_output=True)
    expect(refused, 70, b"", b"unsupported AArch64 entry capability\n")


def check_task_targets(driver, compiler, work, arm_runner):
    """Run the same Cranelift laws against both registered Linux shell images."""
    x86, arm = registered_shell(work), registered_shell(work, "aarch64")
    check_entry_targets(driver, compiler, x86, arm, work, arm_runner)
    check_task_graphs(driver, compiler, x86, work, arm=arm, arm_runner=arm_runner)


def check_task_session(compiler, units, x86, arm, x86_image, arm_image):
    """A refused foreign pin preserves the prior link. Switching target rebuilds every member."""
    requests = bytearray(b"session v1\n")
    expected = []
    for (shell, pin), foreign, image in ((x86, arm[1], x86_image), (arm, x86[1], arm_image),
                                          (x86, arm[1], x86_image)):
        payload = shell + b"".join(text for _, text in units)
        names = " ".join(f"{name}:{len(text)}" for name, text in units)
        for descriptor, reuse in ((pin, False), (foreign, None), (pin, True)):
            header = (f"request standalone {len(payload)} --shell {len(shell)} "
                      f"--descriptor {descriptor} --grant Tasks {names}\n")
            requests.extend(header.encode())
            requests.extend(payload)
            expected.append((image, reuse))
    result = subprocess.run([compiler], input=requests, capture_output=True)
    expect(result, 0, result.stdout)
    stream = io.BytesIO(result.stdout)
    for image, reuse in expected:
        verb, status, meta_size, body_size = stream.readline().split()
        meta = json.loads(stream.read(int(meta_size)))
        body = stream.read(int(body_size))
        if verb != b"response":
            raise SystemExit("invalid task session response")
        if reuse is None:
            if status != b"70" or body != b"standalone layout refused: shell descriptor differs from pin\n":
                raise SystemExit(f"foreign target pin passed or gave the wrong refusal: {meta}")
            continue
        if status != b"0" or body != image.read_bytes():
            raise SystemExit(f"resident and fresh task images differ for {image.name}: {meta}")
        counts = meta["compile"]
        if (counts["reused" if reuse else "compiled"] < 2 or counts["compiled" if reuse else "reused"]
                or meta["relink"] != ("repaired" if reuse else "full")):
            raise SystemExit(f"wrong reuse for {image.name}: {meta}")
    if stream.read():
        raise SystemExit("extra task session response")


def std_sources(driver):
    manifest = json.loads((driver.parent / "hirsel-core-toolchain.json").read_text())
    return driver.parent / manifest["products"]["std"] / "sources/std"


def paired_program(driver, compiler, kit, work, name, source, authority="", stderr=b"", units=()):
    reference = task_program(driver, work, name, source, authority)
    oracle = subprocess.run([reference], capture_output=True)
    expect(oracle, 42, b"", stderr)
    image = standalone(compiler, kit, [*units, ("main", source)], [], work / (name + "-direct"))
    expect(subprocess.run([image], capture_output=True), oracle.returncode, oracle.stdout, oracle.stderr)


def check_zstd(compiler, kit, std, work):
    """Run a complete checksummed frame and its one-bit corruption in Direct."""
    units = []
    for path in sorted(std.glob("*.hirsel")):
        module = path.stem.partition("-")[0]
        if module in ("crc32", "flate", "zstd", "zstd_encode"):
            units.append(("std." + module, path.read_bytes()))
    units.append(("main", rb"""pub fn main() -> i64 {
    let frame = b"\x28\xb5\x2f\xfd\x24\x05\x29\x00\x00hello\xa3\x6d\x9f\x88"
    let mut d = std.zstd.decoder(5, 5, None())
    let mut out: Bytes = list.with_capacity(5)
    let Ok(step) = std.zstd.decode_step(mut d, mut out, frame, 0, list.len(frame)) else {
        fail("decode")
    }
    assert(step.stop == Done && step.consumed == 18 && step.produced == 5)
    assert(out == b"hello")
    let bad_sum = b"\x28\xb5\x2f\xfd\x24\x05\x29\x00\x00hello\xa3\x6d\x9f\x89"
    let mut bad = std.zstd.decoder(5, 5, None())
    let mut sink: Bytes = list.with_capacity(5)
    let Error(Checksum()) = std.zstd.decode_step(mut bad, mut sink, bad_sum, 0, list.len(bad_sum)) else {
        fail("expected checksum error")
    }
    42
}
"""))
    # The registered Linux shell plus decoder occupies 4,716,744 bytes. Allow 64 KiB of growth.
    program = standalone(compiler, kit, units, [], work / "zstd-direct", limit=4_716_744 + 64 * 1024)
    expect(subprocess.run([program], capture_output=True), 42, b"")


def check_task_graphs(driver, compiler, kit, work, *, arm=None, arm_runner=()):
    """Check the whole module and compare live, isolated Tasks roots."""
    library = (std_sources(driver) / "exec.hirsel").read_bytes()

    def direct(mode, source):
        return subprocess.run([compiler, mode, f"std.exec:{len(library)}", f"main:{len(source)}"],
                              input=library + source, capture_output=True)

    body = b"""fn add(take n: u64) -> u64 { n + 1 }
fn observe(take n: u64) -> u64 {
    while n == 0 { task.check_cancel() }
    n
}
fn broken(take n: u64) -> u64 { fail("child") }
fn exercise(t: Tasks) waits {
    let Ok(()) = (bound bytes 295 {
        let Error((cap, n)) = task.try_spawn(t, bytes 0, 41u64, add) else { fail("admitted") }
        assert(cap.requested == 296 && cap.available == 295 && n == 41)
    }) else { fail("limit") }
    let Ok(()) = (bound bytes 296 {
        let h = task.spawn(t, bytes 0, 41u64, add)
        let Ok(42) = task.join(take h) else { fail("join") }
    }) else { fail("charge") }
    let observer = task.spawn(t, bytes 64, 0u64, observe)
    let Error(take h) = task.try_join(take observer) else { fail("early") }
    let mut pending = take h
    task.cancel(mut pending)
    let Error(Cancelled(_)) = task.join(take pending) else { fail("cancel") }
    let bad = task.spawn(t, bytes 64, 0u64, broken)
    let Error(Failed(_)) = task.join(take bad) else { fail("failure") }
}
"""
    dormant = body + b"pub fn main() -> Result[(), Exit] { Error(Exit(status: 42)) }\n"
    active = body + b"pub fn main(t: Tasks) -> Result[(), Exit] waits { exercise(t)\n    Ok(()) }\n"

    unused = task_program(driver, work, "unused_tasks", dormant)
    oracle = subprocess.run([unused], capture_output=True)
    expect(oracle, 42, b"")
    image = direct("native", dormant)
    expect(image, 0, image.stdout)
    program = work / "unused-direct"
    program.write_bytes(image.stdout)
    program.chmod(0o700)
    expect(subprocess.run([program], capture_output=True), oracle.returncode, oracle.stdout, oracle.stderr)

    # An unused body still has to pass ownership checking on both backends.
    invalid = dormant.replace(b"try_spawn(t, bytes 0,", b"try_spawn(t, 0,")
    (unused.parent / "main.hirsel").write_bytes(invalid)
    refused = subprocess.run([driver, "build", unused.parent, "--backend", "cranelift", "-o", work / "invalid"],
                             cwd=unused.parent, env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), capture_output=True)
    if refused.returncode != 1 or b"OWN-7 this parameter needs a `bytes` argument" not in refused.stderr:
        raise SystemExit(f"Cranelift accepted or misdiagnosed an unmarked reservation: {refused}")
    expect(direct("native", invalid), 65, b"", b"main:9:49: argument and parameter differ in `bytes` mark\n")

    def paired(name, source, status=0, failure=b""):
        reference = task_program(driver, work, name, source, "Tasks")
        oracle = subprocess.run([reference], capture_output=True)
        expect(oracle, status, b"", failure)
        logical = f"local/{name}@1/main.hirsel"
        units = [("std.exec", library), (logical, source)]
        image = standalone(compiler, kit, units, ["--grant", "Tasks"], work / (name + "-direct"))
        observed = subprocess.run([image], capture_output=True)
        expect(observed, oracle.returncode, oracle.stdout, oracle.stderr)
        if arm is not None:
            other = standalone(compiler, arm, units, ["--grant", "Tasks"], work / (name + "-aarch64"))
            expect(subprocess.run([*arm_runner, other], capture_output=True),
                   observed.returncode, observed.stdout, observed.stderr)
            if name == "live_tasks":
                check_task_session(compiler, units, kit, arm, image, other)

    paired("live_tasks", active)
    expect(direct("check", active), 0, b"accepted: 11 functions\n")
    expect(direct("native", active), 70, b"", b"unsupported entry capability\n")

    def refuse(source, grants, reason, descriptor=None):
        for shell, pin in ([kit] if arm is None else [kit, arm]):
            result = subprocess.run([compiler, "standalone", "--shell", str(len(shell)),
                                     "--descriptor", descriptor or pin, *grants, f"main:{len(source)}"],
                                    input=shell + source, capture_output=True)
            expect(result, 70, b"", reason + b"\n")

    grant = ["--grant", "Tasks"]
    for grants in ([], ["--grant", "Clock"], grant * 2):
        refuse(active, grants, b"entry capability requires a matching grant")
    refuse(active, grant, b"standalone layout refused: shell descriptor differs from pin", "0" * 64)
    refuse(b"""fn identity(take s: String) -> String { take s }
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let h = task.spawn(t, bytes 64, "owned", identity)
    let _ = task.join(take h)
    Ok(())
}
""", grant, b"task payload requires a cleanup recipe")
    obj = subprocess.run([compiler, "native-object", *grant, f"main:{len(active)}"],
                         input=active, capture_output=True)
    expect(obj, 70, b"", b"Tasks requires a verified target shell\n")
    refuse(b"""pub fn main(t: Tasks) -> Result[(), Exit] waits {
    while true limit 1 { task.check_cancel() }
    Ok(())
}
""", grant, b"explicit loop limit outside the isolated Tasks runtime")
    mixed = active.replace(b"main(t: Tasks)", b"main(t: Tasks, c: Clock)")
    refuse(mixed, [*grant, "--grant", "Clock"], b"unsupported entry capability")
    check_task_turns(paired, direct)
    check_task_cleanup(paired)
    check_task_output(driver, work, direct)


def check_task_turns(paired, direct):
    # Fresh countdown per child. Entry, spawn, n backedges and try_join
    # reach 65,535 / 65,536 / 65,537 charged steps (MEM-30).
    turns = b"""fn ready(take x: u64) -> u64 { x }
fn turn(take input: (Tasks, u64)) -> bool waits {
    let (t, count) = input
    let peer = task.spawn(t, bytes 0, 7u64, ready)
    for _ in 0u64 .. count {}
    match task.try_join(take peer) {
        Ok(Ok(7)) => true,
        Error(take h) => {
            let Ok(7) = task.join(take h) else { fail("late") }
            false
        }
        _ => fail("peer"),
    }
}

pub fn main(t: Tasks) -> Result[(), Exit] waits {
    for n in 65532u64 .. 65535u64 {
        let h = task.spawn(t, bytes 1024, (t, n), turn)
        let Ok(ran) = task.join(take h) else { fail("turn") }
        assert(ran == (n >= 65533))
    }
    Ok(())
}
"""
    paired("turns", turns)
    expect(direct("check", turns), 0, b"accepted: 9 functions\n")
    expect(direct("native", turns), 70, b"", b"unsupported entry capability\n")

    # std/tests/task.hirsel's cancel_join_steps boundary, on a fresh handle.
    steps = b"""fn plain(take n: u64) -> u64 { n }
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    for budget in 1u64 .. 3u64 {
        let h = task.spawn(t, bytes 64, 1u64, plain)
        let spent = bound steps budget {
            let mut pending = take h
            task.cancel(mut pending)
            let _ = task.join(take pending)
        }
        match spent {
            Ok(()) => assert(budget == 2),
            Error(OutOfTime(steps: 1, ..)) => assert(budget == 1),
            _ => fail("steps"),
        }
    }
    Ok(())
}
"""
    paired("charged_steps", steps)
    expect(direct("native", steps), 70, b"", b"unsupported entry capability\n")
    paired("shared_steps", b"""fn plus(take n: u64) -> u64 { n + 1 }
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    for budget in 2u64 .. 4u64 {
        let spent = bound steps budget {
            let h = task.spawn(t, bytes 0, 41u64, plus)
            task.join(take h)
        }
        match spent {
            Ok(Ok(42)) => assert(budget == 3),
            Ok(Error(Failed(_))) => assert(budget == 2),
            _ => fail("shared"),
        }
    }
    let Ok(Error(OutOfTime(steps: 1, ..))) = (bound steps 1 {
        bound steps <= 2 { for _ in 0u64 .. 2 {} }
    }) else { fail("clamp") }
    let Ok(Error(OutOfTime(steps: 3, ..))) = (bound steps 2 {
        bound steps 3 { fail("entered") }
    }) else { fail("nested") }
    Ok(())
}
""")


def check_task_cleanup(paired):
    # The first parent uses all 592 bytes. A missed refund prevents the
    # next admission. A full turn lets the parent park in join before cancel.
    paired("task_cleanup", b"""fn wait(take n: u64) -> u64 {
    while n == 0 { task.check_cancel() }
    n
}
fn joining(take t: Tasks) -> u64 waits {
    let h = task.spawn(t, bytes 0, 0u64, wait)
    let Ok(n) = task.join(take h) else { fail("unexpected child completion") }
    n
}
fn triple(take x: (u64, u64, u64)) -> (u64, u64, u64) {
    (x.2, x.0, x.1)
}
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let Ok(()) = (bound bytes 592 {
        for _ in 0u64 .. 3 {
            let mut parent = task.spawn(t, bytes 296, t, joining)
            for _ in 0u64 .. 65536 {}
            task.cancel(mut parent)
            let Error(Cancelled(_)) = task.join(take parent) else { fail("parent") }
        }
        let abandoned = task.spawn(t, bytes 296, t, joining)
        drop(take abandoned)
        let h = task.spawn(t, bytes 280, (1u64, 2u64, 3u64), triple)
        let Ok((3, 1, 2)) = task.join(take h) else { fail("wide result") }
    }) else { fail("refund") }
    Error(Exit(status: 37))
}
""", 37)
    paired("task_literal", b"""pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let h = task.spawn(t, bytes 0, 7u64, fn(take n: u64) -> u64 { n + 4 })
    let Ok(11) = task.join(take h) else { fail("literal") }
    Ok(())
}
""")
    paired("task_layout", b"""fn done(take n: ()) -> () { n }
fn next(take n: u8) -> u8 { n + 1 }
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let Error((cap, n)) = task.try_spawn(t, bytes 18446744073709551615u64, 41u8, next) else { fail("overflow") }
    assert(cap.requested == 18446744073709551615u64 && n == 41)
    let Ok(()) = (bound bytes 289 {
        let h = task.spawn(t, bytes 0, 41u8, next)
        let Ok(42) = task.join(take h) else { fail("byte") }
        let h2 = task.spawn(t, bytes 1, (), done)
        let Ok(()) = task.join(take h2) else { fail("unit") }
    }) else { fail("limit") }
    Ok(())
}
""")
    paired("task_overflow", b"""fn plus(n: u8) -> u8 { n + 1 }
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    task.check_cancel()
    let _ = plus(255u8)
    Ok(())
}
""", 101, b"Overflow at local/task_overflow@1/main.hirsel:1:24\n")
    paired("task_assert", b"""pub fn main(t: Tasks) -> Result[(), Exit] waits {
    assert(false)
    Ok(())
}
""", 101, b'Fail("assert") at local/task_assert@1/main.hirsel:2:5\n')
    paired("task_capacity", b"""fn go(take n: u64) -> u64 { n }
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let Ok(()) = (bound bytes 295 {
        let h = task.spawn(t, bytes 0, 0u64, go)
        let _ = task.join(take h)
    }) else { fail("limit") }
    Ok(())
}
""", 101, b"Capacity(requested: 296, available: 295) at local/task_capacity@1/main.hirsel:4:17\n")


def check_task_output(driver, work, direct):
    # Alternate full bursts on both pipes after stdin EOF. Each stream alone
    # exceeds the default pipe capacity even when the other is being drained.
    read, write = os.pipe()
    try:
        blocks = fcntl.fcntl(write, fcntl.F_GETPIPE_SZ) // 4096 + 2
    finally:
        os.close(read)
        os.close(write)
    child = b"""pub fn main(i: Stdin, out: Stdout, err: Stderr) -> Result[(), Exit] waits {
    let mut eof: Bytes = list.with_capacity(1)
    let Ok(0) = stdin.read(i, mut eof, Never) else { return Error(Exit(status: 1)) }
    let mut a: Bytes = list.with_capacity(4096)
    let mut b: Bytes = list.with_capacity(4096)
    list.fill(mut a, 4096, b'o')
    list.fill(mut b, 4096, b'e')
    for _ in 0u64 .. BLOCKS {
        result.unwrap(stderr.write_bytes(err, b))
        result.unwrap(stdout.write_bytes(out, a))
    }
    Error(Exit(status: 23))
}
""".replace(b"BLOCKS", str(blocks).encode())
    writer = task_program(driver, work, "pipe_writer", child, "Stdin, Stdout, Stderr")
    pin = hashlib.sha256(writer.read_bytes()).hexdigest()
    anchor = work / "pipe_cwd"
    anchor.mkdir()
    policy = f"""exec_v1.Policy(profiles: [("writer", Profile(
    image: {json.dumps(str(writer))}, sha256: "{pin}", argv0: "writer", args: [[]],
    env: [], dirs: [("work", {json.dumps(str(anchor))})]))])
"""
    capture = b"""fn launch() -> Launch {
    Launch(program: "writer", args: [], env: [], dir: "work", path: "",
           io: Streams(stdin: Piped, stdout: Piped, stderr: Piped))
}

fn verify(t: Tasks, e: Exec, n: u64, m: u64) waits {
    let l = launch()
    let Ok(take output) = std.exec.output(t, e, l, bytes n, bytes m, Never) else { fail("drain") }
    let Exited(23) = output.termination else { fail("child") }
    assert(list.len(output.stdout.data) == n && list.len(output.stderr.data) == m)
    assert(output.stdout.truncated == (n < SIZE) && output.stderr.truncated == (m < SIZE))
    for byte in output.stdout.data { assert(byte == b'o') }
    for byte in output.stderr.data { assert(byte == b'e') }
}

pub fn main(t: Tasks, e: Exec, c: Clock) -> Result[(), Exit] waits {
    verify(t, e, SIZE, SIZE)
    verify(t, e, 9, 0)
    verify(t, e, SIZE - 1, SIZE)
    let l = launch()
    let Error(Process(TimedOut)) = std.exec.output(t, e, l, bytes 9, bytes 0, At(c, 0)) else {
        fail("deadline")
    }
    Ok(())
}
""".replace(b"SIZE", f"{blocks * 4096}u64".encode())
    grants = 'Tasks, Exec(policy: "profiles.hcfg", profiles: ["writer"]), Clock'
    reader = task_program(driver, work, "pipe_reader", capture, grants, policy)
    result = subprocess.run([reader, "--hirsel-exec=profiles.hcfg writer"], cwd=reader.parent, capture_output=True)
    approval = f"exec: writer: image {writer}, sha256 {pin}, interpreter none, policy ".encode()
    if not result.stderr.startswith(approval) or len(result.stderr.splitlines()) != 1:
        raise SystemExit(f"unexpected writer approval: {result}")
    expect(result, 0, b"", result.stderr)
    expect(direct("check", capture), 0, b"accepted: 9 functions\n")
    expect(direct("native", capture), 70, b"", b"unsupported entry capability\n")


def check_process(compiler, kit, work):
    driver = Path(os.environ["HIRSEL_PREPARED_INSTALL"]).resolve() / "hirsel"
    check_zstd(compiler, kit, std_sources(driver), work)
    check_task_graphs(driver, compiler, kit, work)
    tool = standalone(compiler, kit, [("main", Path("tools/target-shell/child.hirsel").read_bytes())],
                      ["--dir", ".", "--grant", "Env=INPUT,FIXED"], work / "tool")
    pin = hashlib.sha256(tool.read_bytes()).hexdigest().upper()
    grant = (f"Exec=tool:{pin}:tool:?:INPUT,FIXED=assigned:work;"
             f"second:{pin}:alternate:=env:INPUT,FIXED=assigned:work")
    program = standalone(
        compiler, kit, [("main", Path("tools/target-shell/process.hirsel").read_bytes())],
        ["--grant", "Process", "--grant", grant, "--grant", "Clock", "--dir", "."], work / "process")
    cwd = work / "process-cwd"
    anchor = work / "process-anchor"
    runs = anchor / "runs"
    (anchor / "nested").mkdir(parents=True)
    cwd.mkdir()

    def launch(image):
        # Keep both descriptors above the launch slots, then place image and
        # directory in slots 3-6 of the child only.
        held = []
        for path, flags in ((image, os.O_RDONLY), (anchor, os.O_RDONLY | os.O_DIRECTORY)):
            fd = os.open(path, flags | os.O_CLOEXEC)
            held.append(fcntl.fcntl(fd, fcntl.F_DUPFD_CLOEXEC, 16))
            os.close(fd)

        def slots():
            for fd, slot in zip(held * 2, (3, 4, 5, 6)):
                os.dup2(fd, slot)
            resource.setrlimit(resource.RLIMIT_NOFILE, (32, 32))

        try:
            return subprocess.Popen([program], cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                    close_fds=False, preexec_fn=slots)
        finally:
            for fd in held:
                os.close(fd)

    wrong = launch(program)
    stdout, _ = wrong.communicate()
    if wrong.returncode != 103 or stdout or runs.exists():
        raise SystemExit(f"process ran an unpinned image: {wrong.returncode} {stdout!r}")
    parent = launch(tool)
    observed = parent.stdout.read(5)
    if observed != b"hello":
        raise SystemExit(f"process child did not answer: {observed!r} {parent.communicate()}")
    if (runs.read_bytes(), (anchor / "nested/runs").read_bytes()) != (b"argument", b"env"):
        raise SystemExit("process children saw the wrong argument or environment")
    if (cwd / "runs").exists() or (cwd / "held").read_bytes() != b"":
        raise SystemExit("process children wrote outside their directory grant")
    if parent.poll() is not None:
        raise SystemExit("process parent exited before its stop signal")
    parent.send_signal(signal.SIGTERM)
    stdout, stderr = parent.communicate()
    if (parent.returncode, stdout, stderr) != (23, b"", b""):
        raise SystemExit(f"process parent did not stop cleanly: {parent.returncode} {stdout!r} {stderr!r}")


def linked_move_bytes(compiler, kit, work):
    # Use the linked member so the law can pass overlapping ranges that source loans forbid.
    units = [(unit, path.read_bytes()) for path, unit in bootstrap.package_units(
        Path("compiler/hirsel-compiler")) if unit != "main"]
    units.append(("main", Path("compiler/hirsel-compiler/tests/move_bytes_fixture.hirsel").read_bytes()))
    probe = standalone(compiler, kit, units, [], work / "move-bytes-member", 16 << 20)
    return subprocess.check_output([probe])


def check_move_bytes(body):
    if not body:
        raise SystemExit("linked move_bytes member was empty")

    class MoveResult(ctypes.Structure):
        _fields_ = [("value", ctypes.c_uint64), ("status", ctypes.c_uint64)]

    signature = ctypes.CFUNCTYPE(MoveResult, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint64)
    with mmap.mmap(-1, len(body), prot=mmap.PROT_READ | mmap.PROT_WRITE | mmap.PROT_EXEC) as code:
        code.write(body)
        move = signature(ctypes.addressof(ctypes.c_char.from_buffer(code)))
        for n in (*range(18), 24, 4096, 4103):
            disjoint = n + 19
            cases = [(3, disjoint), (disjoint, 3), (3, 3)]
            for gap in range(1, 8):
                cases.extend(((3, 3 + gap), (3 + gap, 3)))
            for dst, src in cases:
                data = bytearray((i * 37 + i // 251) % 256 for i in range(disjoint + n + 2))
                data[dst - 1] = 0xA5
                data[dst + n] = 0x5A
                expected = data.copy()
                for i in range(n):
                    expected[dst + i] = data[src + i]
                actual = (ctypes.c_ubyte * len(data)).from_buffer(data)
                case = f"move_bytes(dst={dst}, src={src}, n={n})"
                result = move(ctypes.byref(actual, dst), ctypes.byref(actual, src), n)
                if result.value or result.status:
                    raise SystemExit(f"{case} returned nonzero")
                if data != expected:
                    i = next(i for i, (got, want) in enumerate(zip(data, expected)) if got != want)
                    raise SystemExit(f"{case} byte {i}: got {data[i]:#04x}, expected {expected[i]:#04x}")


def check_self_compiled(compiler, kit, work):
    """Lay the compiler out with itself, then require the fixpoint and its behaviour."""
    inputs = bootstrap.freeze_input(Path("compiler/hirsel-compiler"), work)
    stream = Path(inputs["stream"]).read_bytes()
    units = []
    for spec in inputs["units"]:
        name, size = spec.rsplit(":", 1)
        start = sum(len(text) for _, text in units)
        units.append((name, stream[start:start + int(size)]))
    c2 = standalone(compiler, kit, units, [], work / "compiler-c2", 16 << 20)
    c3 = standalone(c2, kit, units, [], work / "compiler-c3", 16 << 20)
    if c2.read_bytes() != c3.read_bytes():
        raise SystemExit("the self-laid-out compiler does not reproduce itself")
    check_move_bytes(linked_move_bytes(c2, kit, work))

    def invoke(mode, text):
        return subprocess.run([c2, mode], input=text, capture_output=True)

    source = b"fn twice(x: i64) -> i64 { x + x }\nfn main() -> i64 { twice(21) }\n"
    expect(invoke("check", source), 0, b"accepted: 2 functions\n")
    refused = invoke("check", b"fn f() -> u8 { 256u8 }\n")
    if refused.returncode != 65 or refused.stdout or not refused.stderr.startswith(b"1:16: "):
        raise SystemExit(f"unexpected overflow refusal: {refused}")
    native = invoke("native", source)
    expect(native, 0, native.stdout)
    twice = work / "twice"
    twice.write_bytes(native.stdout)
    twice.chmod(0o700)
    if subprocess.run([twice]).returncode != 42:
        raise SystemExit("C2 native program did not return 42")

    size = Path("compiler/hirsel-size-class")
    generator = standalone(c2, kit, [("classes", (size / "classes.hirsel").read_bytes()),
                                     ("main", (size / "main.hirsel").read_bytes())], [], work / "size-classes")
    expect(subprocess.run([generator], capture_output=True), 0,
           Path("crates/hirsel-rt-kernel/src/size_class/small_classes.bin").read_bytes())
    return c2


def source_reader(compiler, kit, work):
    worker = [("content", "read-source/content"), ("exports", "read-source/exports"),
              ("query", "read-source/query")]
    return with_source(compiler, kit, worker, Path("compiler/hirsel-read-source/main.hirsel").read_bytes(),
                       work / "source-reader", root=Path.cwd(), layout=standalone)


def reader_frame(request, content, limit, release=(0, 6, 0)):
    n = len(content)
    return words(n, limit, len(request), n, *release) + request + content


def expect_reader(reader, frame, code, stdout=b"", stderr=b"", arg="__read-source"):
    expect(subprocess.run([reader, arg], input=frame, capture_output=True), code, stdout, stderr)


def check_reader_frames(reader, archive, text):
    request = b"\0src/one.hirsel"
    exact = reader_frame(request, archive, 13)
    expect_reader(reader, exact, 0, text)
    expect_reader(reader, reader_frame(b"\0src/empty.hirsel", archive, 0), 0)
    expect_reader(reader, reader_frame(request, archive, 12), 77)
    expect_reader(reader, reader_frame(b"\0src/two.hirsel", archive, 13), 75)
    expect_reader(reader, reader_frame(b"\0../one.hirsel", archive, 13), 74)
    expect_reader(reader, exact[:-1], 2)
    expect_reader(reader, reader_frame(request, archive, 13, (0, 5, 9)), 76)
    for invalid in (archive.replace(b"src/empty", b"Src/empty"), archive.replace(b"/empty", b"/zmpty")):
        expect_reader(reader, reader_frame(request, invalid, 13), 76)
    driver = b"\x08" + archive[1:] + b"\x06client\x04" + bytes(7)
    expect_reader(reader, reader_frame(request, driver, 13), 0, text)
    expect_reader(reader, reader_frame(request, b"\x07" + driver[1:], 13), 76)
    malformed = b"hirsel-read-source: malformed source request\n"
    expect_reader(reader, words(len(archive) - 1) + exact[8:], 2, stderr=malformed)
    expect_reader(reader, exact + b"!", 2, stderr=malformed)
    expect_reader(reader, b"", 2, arg="bad",
                  stderr=b"hirsel-read-source: expected the single argument __read-source\n")


def check_source_pin(compiler, kit, work, reader):
    pin = standalone(compiler, kit, [("std.sha256", Path("core/std/sha256.hirsel").read_bytes()),
                                     ("main", Path("compiler/hirsel-pin-source/main.hirsel").read_bytes())],
                     [], work / "source-pin")
    marker = b"HIRSEL-SRC-PIN\0\x01"
    empty = marker + bytes(32)

    def observe(worker, binary, size, code, stdout, stderr):
        result = subprocess.run([pin, str(len(worker)), str(size)], input=worker + binary,
                                capture_output=True)
        expect(result, code, stdout, stderr)

    def worker_digest(worker):
        return hashlib.sha256(words(16) + b"hirsel.worker.v1" + words(len(worker)) + worker).digest()

    def image(slot):
        return b"\x7fELFH" + marker + slot + b"\xff" + marker + slot

    # Cross the SHA-256 padding and block boundaries, then bind the real
    # source reader and a same-length copy with one bit changed.
    actual = reader.read_bytes()
    changed = actual[:-1] + bytes([actual[-1] ^ 1])
    binary = image(bytes(32))
    for worker in (actual[:23], actual[:24], actual[:32], empty, actual, changed):
        digest = worker_digest(worker)
        expect(subprocess.run([pin, str(len(worker))], input=worker, capture_output=True), 0, digest)
        observe(worker, binary, len(binary), 0, image(digest), b"")

    diagnostic = b"expected source worker pins, all empty\n"
    dirty = empty[:-1] + b"\x01"
    for bad in (b"none", empty[:-1], empty + dirty):
        observe(b"x", bad, len(bad), 65, b"", diagnostic)
    stale = image(worker_digest(actual))
    observe(changed, stale, len(stale), 65, b"", diagnostic)
    for size in (len(empty) - 1, len(empty) + 1):
        observe(b"x", empty, size, 65, b"", b"")
    observe(b"", b"", 1, 64, b"", b"")


def publish_workers(compiler, kit, work, *, root, layout):
    registry = [("registry.manifest", "registry-check/manifest"),
                ("registry.manifest", "registry-check/closure"),
                ("registry.manifest", "registry-check/reply")]
    for group in (work / "worker-groups").read_text().splitlines():
        names = [line.split(" ", 1) for line in (work / f"{group}.units").read_text().splitlines()]
        if group != "graph":
            if ["std.net", "net"] not in names:
                names.append(["std.net", "net"])
            names = [*registry, *names]
        with_source(compiler, kit, names, (work / f"{group}.hirsel").read_bytes(),
                    work / f"published-{group}", root=root, layout=layout)
