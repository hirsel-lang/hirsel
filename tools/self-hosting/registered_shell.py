"""Lay programs out on the registered x86-64 target shell with the compiler's
standalone writer and check them, the self-laid-out compiler included."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import stat
import struct
import subprocess

import bootstrap


def words(*values):
    return struct.pack(f"<{len(values)}Q", *values)


def registered_shell(work):
    """Compose the private dev kit and read its verified x86-64 target shell back."""
    tool = os.environ["HIRSEL_DIRECT_KIT"]
    origins = [hashlib.sha256(side).hexdigest() for side in (b"producer", b"target")]
    files = [os.environ["HIRSEL_KIT_" + name] for name in
             ("KERNEL", "PROVIDER", "SUPERVISOR", "LOADER", "PROVIDER_X86_64")]
    inputs = [*origins, *files, os.environ["HIRSEL_TARGET_SHELL_X86_64"]]
    edge = subprocess.check_output([tool, "pin", *inputs]).strip()
    root = work / "kit"
    subprocess.run([tool, "compose", root, edge, *inputs], check=True)
    shell = subprocess.check_output([tool, "shell", root, edge])
    row, = json.loads((root / "hirsel-core-toolchain.json").read_text())["native_kits"]
    # Target input 10 is the registered shell descriptor the layout must reproduce.
    return shell, bytes(dict(row["target"]["inputs"])[10]).hex()


def standalone(compiler, kit, units, grants, dest, limit=4 << 20):
    """Lay out one program on the registered shell and publish it whole as `dest`."""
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
    ("source.lex", "source/lex"), ("source.number", "source/number"),
    ("source.hcfg", "source/hcfg"), ("source.hcfg", "source/keys"),
    ("source.syntax", "source/syntax"), ("source.syntax", "source/syntax_items"),
    ("source.syntax", "source/syntax_copy"),
]


def with_source(compiler, kit, worker, main, dest):
    # The path dependency first, then the worker, in manifest order.
    units = [(name, unit_file(name, file).read_bytes()) for name, file in [*SOURCE_UNITS, *worker]]
    return standalone(compiler, kit, [*units, ("main", main)], [], dest)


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


def check_process(compiler, kit, work):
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


def check_source_reader(compiler, kit, work):
    reference = work / "reference-reader"
    worker = [("content", "read-source/content"), ("exports", "read-source/exports"),
              ("query", "read-source/query")]
    reader = with_source(compiler, kit, worker, Path("compiler/hirsel-read-source/main.hirsel").read_bytes(),
                         work / "source-reader")

    # Encoding 7, two ordered members sharing a directory. Only the second has text.
    text = "// 猫\n// α\n".encode()
    archive = (b"\x07\x00\x06\x00\x17github.com/example/leaf\x01\x00\x00\x00\x09charge-v1"
               b"\0\0\0\0\0\x02\x10src/empty.hirsel\x01\x05empty\0"
               b"\x0esrc/one.hirsel\x01\x04leaf\x0d" + text + b"\0\0")

    def member(path, limit, content):
        n = len(content)
        return words(n, limit, 1 + len(path), n, 0, 6, 0) + b"\0" + path.encode() + content

    def observe(frame, code, stdout):
        for program in (reference, reader):
            expect(subprocess.run([program, "__read-source"], input=frame, capture_output=True), code, stdout)

    path = "src/one.hirsel"
    exact = member(path, 13, archive)
    observe(exact, 0, text)
    observe(member("src/empty.hirsel", 0, archive), 0, b"")
    observe(member(path, 12, archive), 77, b"")
    observe(member("src/two.hirsel", 13, archive), 75, b"")
    observe(member("../one.hirsel", 13, archive), 74, b"")
    observe(exact[:-1], 2, b"")
    first = archive.index(b"src/")
    invalid = bytearray(archive)
    invalid[first] = ord("S")  # Same directory, different spelling.
    observe(member(path, 13, bytes(invalid)), 76, b"")
    invalid[first] = ord("s")
    invalid[first + 4] = ord("z")  # Members out of byte order.
    observe(member(path, 13, bytes(invalid)), 76, b"")
    return reader


def check_source_pin(compiler, kit, work, reader):
    reference = work / "reference-pin"
    pin = standalone(compiler, kit, [("std.sha256", Path("core/std/sha256.hirsel").read_bytes()),
                                     ("main", Path("compiler/hirsel-pin-source/main.hirsel").read_bytes())],
                     [], work / "source-pin")
    marker = b"HIRSEL-SRC-PIN\0\x01"
    empty = marker + bytes(32)

    def observe(worker, binary, size, code, stdout, stderr):
        for program in (reference, pin):
            result = subprocess.run([program, str(len(worker)), str(size)], input=worker + binary,
                                    capture_output=True)
            expect(result, code, stdout, stderr)

    # Frame length is 32 bytes. Cross both padding and block boundaries,
    # then bind the actual registered source reader, spanning stdin reads.
    actual = reader.read_bytes()
    for worker in (actual[:23], actual[:24], actual[:32], empty, actual):
        digest = hashlib.sha256(words(16) + b"hirsel.worker.v1" + words(len(worker)) + worker).digest()

        def image(slot):
            return b"\x7fELFH" + marker + slot + b"\xff" + marker + slot

        binary = image(bytes(32))
        observe(worker, binary, len(binary), 0, image(digest), b"")
    diagnostic = b"expected source worker pins, all empty\n"
    dirty = empty[:-1] + b"\x01"
    for bad in (b"none", empty[:-1], empty + dirty):
        observe(b"x", bad, len(bad), 65, b"", diagnostic)
    for size in (len(empty) - 1, len(empty) + 1):
        observe(b"x", empty, size, 65, b"", b"")
    observe(b"", b"", 1, 64, b"", b"")


def publish_workers(compiler, kit, work):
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
                    work / f"published-{group}")
