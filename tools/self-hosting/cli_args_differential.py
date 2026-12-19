"""Compare the Hirsel command line against the installed `hirsel` on help, refusals, supplied fmt input and fmt over private file trees."""
from concurrent.futures import ThreadPoolExecutor
import json, os, re, shutil, subprocess, tempfile, threading
from pathlib import Path, PurePosixPath
from tools.compiler_cycle.seed import BWRAP, package_units
import place_starter_laws
from registered_shell import standalone
from tools.compiler_cycle.cache import ensure_staged_hirsel, gen_units

UNSERVED = 70
DATA_NO_PATH = (2, b"", b"hirsel: data formatting requires files or --stdin\n")
HEX = "0123456789abcdef" * 2
WELL_FORMED = ("store/" + HEX, "@r", f"host/{HEX}/{HEX.upper()}")
MALFORMED = ("store/" + HEX.upper(), "store/1", "@", f"host/{HEX}/{HEX[:-1]}", f"x/{HEX}/{HEX}")
BARE = ("one", "one_or_pair", "many", "guest_tail")
SERVED = ("help", "toolchain", "lock inspect", "explain")
SUPPLIED = "--stdin"
CONFIG_BYTES = 1 << 20
# A run on a CONFIG_BYTES-sized input peaks near 1 GiB RSS (measured 1,057,692 KiB Direct, 991,320 KiB hirsel);
# every other run stays under 36 MiB. At most HEAVY_WORKERS such runs overlap, so the gate fits a 4 GiB unit.
HEAVY_INPUT = 1 << 16
HEAVY_WORKERS = 2
MODES = {"source": (), "signatures": ("--signatures",), "data": ("--data",)}
CORPUS = (("source", "compiler/hirsel-cli-args/render.hirsel"), ("source", "compiler/hirsel-format/program.hirsel"),
          ("source", "compiler/hirsel-source/syntax.hirsel"), ("source", "core/std/lock-schema.hirsel"),
          ("source", "tools/self-hosting/format_laws.hirsel"), ("signatures", "core/core/string.hirsel"),
          ("signatures", "core/core/char.hirsel"), ("data", "compiler/hirsel-cli-args/hirsel.hcfg"),
          ("data", "compiler/hirsel.hcfg"), ("data", "compiler/hirsel.lock"))
REFUSED = (("source", b"\xff\n"), ("source", b"// ok\r\n\xff"),
           ("source", "// header\r\nfn bad() { \"  é→😀  \" # }\r\n".encode()),
           ("source", b"fn main( {\n"), ("source", b"fn f() {}\x00\n"),
           ("signatures", b"fn f() {\n"), ("data", b""), ("data", b"\n"), ("data", b"a: [1,2\n"), ("data", b"pkg_v1.Package(\n"),
           ("data", b"p.P("), ("data", b"// ok\r\n\xff"),
           ("data", "// header\r\np.P(a: \"  é→😀  \" # )\r\n".encode()),
           ("data", b"p.P(a: " + b"[" * 64 + b"1" + b"]" * 64 + b")\n"))
FMT_PATHS = ("x", "a.hcfg", "a.hcfg/", "x.hcfg/.", ".hcfg", "dir/.", "a..hcfg")
TREE = {"a.hcfg": b"p.P(a:1)", "ok.hcfg": b"p.P(\n    a: 1,\n)\n", "bad.hcfg": b"p.P(", "s.hirsel": b"pub fn f(x:u64)->u64",
        "t.hirsel": b"pub fn f(x: u64) -> u64\n", "sub/b.hcfg": b"p.P(a:1)", "sub/c.hirsel": b"pub fn g(  )",
        "sub/d/e.hcfg": b"q.Q( )", "sub/bad.hirsel": b"pub fn g(", "pkg/hirsel.hcfg": "compiler/hirsel.hcfg",
        "pkg/hirsel.lock": "compiler/hirsel.lock", "pkg/string.hirsel": "core/core/string.hirsel",
        "sig/a.hirsel": b"pub fn a(x:u64)", "sig/n/b.hirsel": b"pub fn b( )", "sig/.git/x.hirsel": b"pub fn (",
        "sig/n/.git/y.hirsel": b"pub fn (", "sig/notes.txt": b"x", "sig/x.hirsel.bak": b"pub fn (", "sig/.hirsel": b"pub fn (",
        "src/a.hirsel": b"fn a(){1}", "src/ok.hirsel": b"fn ok() {\n    1\n}\n", "src/nested/b.hirsel": b"fn b(){2}",
        "src/.git/bad.hirsel": b"fn broken(", "src/nested/.git/bad.hirsel": b"fn broken(", "src/nested/c.txt": b"fn b(){2}",
        "mix/a.hirsel": b"fn a(){1}", "mix/bad.hirsel": "// header\r\nfn bad() { \"  é→😀  \" # }\r\n".encode(),
        "ffi/hirsel.hcfg": b'pkg_v1.Package(name: "fixture.test/ffi", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, sources: [("api.hirsel", "api"), ("native.hirsel", "native")], dependencies: [], foreign: Some([("native", Native(symbols: "aa_", archives: []))]))\n',
        "ffi/api.hirsel": b"pub opaque type Api {}\n\npub fn ping(f: Foreign[Api]) -> u64 {\n    native.ping(f)\n}\n",
        "ffi/native.hirsel": b"/// Opens the codec for `channels` channels.\npub fn open(f:Foreign[api.Api],channels:i32)->i32\n\n// Raw calls follow.\npub fn ping( f: Foreign[api.Api] ) -> u64\n\n/// Closes the codec.\n/// A second doc line.\npub fn close(f: Foreign[api.Api],handle:i32)\n",
        "empty": None, "sub/empty": None}
FILES = ((("a.hcfg", "ok.hcfg", "sub/b.hcfg"), True), (("./a.hcfg", "a.hcfg", "sub//b.hcfg", "sub/./b.hcfg"), True),
         (("sub/b.hcfg", "a.hcfg", "./sub/d/e.hcfg", "sub/b.hcfg"), True), (("pkg/hirsel.hcfg", "--data", "pkg/hirsel.lock"), True),
         (("--signatures", "s.hirsel", "t.hirsel", "sub/c.hirsel", "pkg/string.hirsel"), True),
         (("--signatures", "sub/c.hirsel", "./s.hirsel", "s.hirsel"), True), (("--data", "ok.hcfg"), True),
         (("--data", "sub"), True), (("--data", "a.hcfg", "sub/"), True), (("--data", "./sub/d"), True), (("--data", ".//."), True),
         (("--stdin", "--data", "sub"), True), (("--stdin", "a.hcfg"), True), (("--signatures", "s.hirsel", "a.hcfg"), True),
         (("a.hcfg", "bad.hcfg", "sub/b.hcfg"), "refuse"), (("sub/b.hcfg", "bad.hcfg", "a.hcfg"), "refuse"),
         (("bad.hcfg", "a.hcfg", "sub/b.hcfg"), "refuse"), (("--signatures", "s.hirsel", "sub/bad.hirsel"), True),
         (("--data", "ok.hcfg", "t.hirsel"), "refuse"), (("--data", "t.hirsel", "ok.hcfg"), "refuse"), (("missing.hcfg",), True), (("a.hcfg", "missing.hcfg"), True),
         (("--data", "a.hcfg/"), True), (("--data", "a.hcfg/x"), True), (("--stdin", "--data", "a.hcfg/x"), True),
         (("t.hirsel",), True), (("sub",), True), (("--data",), "refuse"),
         (("--data", "../a.hcfg"), False), (("sub/../a.hcfg",), False), (("--signatures", "sig"), True),
         (("--signatures", "sig/", "sig/a.hirsel", "./sig"), True), (("--signatures", "./sig//", "sig/n"), True), (("empty",), True),
         (("--signatures", "empty", "sub/empty"), True), (("--signatures",), True), (("--signatures", "sub"), True),
         (("empty", "missing.hcfg"), True), (("sig",), True), (("--signatures", "sig/n", "sig/../sig"), False),
         (("src",), True), (("src/a.hirsel",), True), (("src/a.hirsel", "src/nested"), True), (("src/ok.hirsel",), True),
         (("src/a.hirsel", "./src/nested/b.hirsel", "src/a.hirsel"), True), (("mix",), True),
         (("ffi",), True), (("ffi/native.hirsel",), True), (("ffi/api.hirsel", "ffi/native.hirsel"), True),
         (("ffi/hirsel.hcfg", "ffi"), True))
PACKAGE = Path("compiler/hirsel-cli-args")
STD = ("string-find", "string-unicode", "string", "char", "list", "int", "net",
       "float", "float-ieee", "float-math", "cursor", "path_pattern", "path", "file", "dir", "io",
       "sha256")


def diag_units():
    return [("diag", (Path("compiler/hirsel-core-diag") / n).read_bytes()) for n in ("types.hirsel", "spec.hirsel", "cases.hirsel", "codec.hirsel", "explain.hirsel")]
def explain_data(_compiler=None, _kit=None, _work=None):
    gen_units(write=True)
    return (PACKAGE / "diag_data.hirsel").read_bytes()
def stage_installed_driver(driver_root, work):
    explain_dir = os.environ.get("HIRSEL_EXPLAIN_HELPER")
    if not explain_dir: return driver_root / "hirsel"
    staged_install = work / "prepared-install"
    shutil.copytree(driver_root, staged_install, symlinks=True)
    src = Path(explain_dir).resolve()
    libexec = staged_install / "libexec/hirsel"
    libexec.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src / "explain" if src.is_dir() else src, libexec / "explain")
    return staged_install / "hirsel"
EXPLAIN_CASES = (("LANG-7",), ("OWN-7", "--shape", "unmarked | mut"), ("OWN-7", "--shape", "view | take"), ("LANG-17", "--shape", "missing_pattern"),
                 ("LANG-11", "--shape", "call.arity"), ("LANG-11", "--shape", "call.shared_type"), ("LANG-11", "--shape", "call.waits"),
                 ("LANG-11", "--shape", "call.parameter_mode"), ("LANG-21", "--shape", "core@1/core/String | u64"), ("--list",), ("index",),
                 ("primer",), ("first-day",), ("cookbook",), ("debug-lines",), ("clock",), ("std.string",), ("Bytes",), ("net",), ("Args",),
                 ("json",), (), ("--list", "LANG-7"), ("--shape", "x", "--list"), ("--shape", "x", "index"), ("LANG4",), ("OWN7",), ("LAN-7",),
                 ("LNAG-7",), ("net.listen",), ("not-a-rule",), ("UNKNOWN-999",))
def add_explain_cases(compared):
    for row in EXPLAIN_CASES:
        for argv in (("explain", *row), ("explain", *row, "--json"), ("--json", "explain", *row)): compared[argv, b"", False] = None
LOCK_GUEST_UNITS = (
    ("release_manifest", ("release_manifest", "lock_inspect")),
    ("hook_ops", ("crypto", "digests", "hook_ops", "signatures", "storage", "machine", "guest_image", "cleanup", "packed", "stream", "maps", "scalar", "vectors", "sink")),
    ("ml_verify", ("ml_verify",)), ("hook_kernel", ("argon2_kernel",)), ("hook_blake", ("argon2_blake",)), ("hook_block", ("argon2_block",)),
    ("meter", ("meter",)), ("exec", ("exec",)), ("guest", ("guest",)), ("validate", ("origins", "validate")), ("plan", ("plan",)), ("witness", ("witness",)), ("decode", ("decode",)),
)
def units(data):
    units = [("core.sha3", Path("core/core/sha3.hirsel").read_bytes()), *((f"std.{s.partition('-')[0]}", Path(f"core/std/{s}.hirsel").read_bytes()) for s in STD),
             ("std.data", Path("core/std/data.hirsel").read_bytes()), ("std.lock", Path("core/std/lock-schema.hirsel").read_bytes()),
             *((f"evaluator.{m}", Path(f"compiler/hirsel-guest-eval/{m}.hirsel").read_bytes()) for m in ("docs_library", "environment_plan")),
             *((f"evaluator.{m}", Path(f"compiler/hirsel-guest-eval/{s}.hirsel").read_bytes()) for m, fs in LOCK_GUEST_UNITS for s in fs),
             *((u, p.read_bytes()) for p, u in package_units(Path("compiler/hirsel-format")))]
    gen_units()
    units.extend([*diag_units(), ("diag_data", data), ("lock_witness_data", (PACKAGE / "lock_witness_data.hirsel").read_bytes()), ("settings_data", (PACKAGE / "settings_data.hirsel").read_bytes())])
    manifest = (PACKAGE / "hirsel.hcfg").read_text()
    units.extend((m, (PACKAGE / f).read_bytes()) for f, m in re.findall(r'\("([^"]+\.hirsel)", "(\w+)"\)', manifest) if f not in ("diag_data.hirsel", "lock_witness_data.hirsel", "settings_data.hirsel"))
    return units


def layout(compiler, kit, work):
    """Lay the command line package out as one Direct program."""
    return standalone(compiler, kit, units(explain_data(compiler, kit, work)), ["--dir", "."], work / "cli-args", 16 << 20)


def fixture():
    """TREE's files; a None entry is an empty directory."""
    return {name: Path(text).read_bytes() if isinstance(text, str) else text for name, text in TREE.items() if text is not None}


def snapshot(root):
    return tuple(sorted((str(path.relative_to(root)), path.read_bytes()) for path in Path(root).rglob("*") if path.is_file()))


def run(program, argv, data=b"", tree=False, timeout=60):
    """Run in a private working directory, a fresh copy of TREE when `tree`, returning the copy as it was left."""
    with tempfile.TemporaryDirectory() as home:
        cwd = os.path.join(home, "tree") if tree else home
        for name in (name for name, text in TREE.items() if tree and text is None):
            Path(cwd, name).mkdir(parents=True)
        for name, text in (fixture() if tree else {}).items():
            Path(cwd, name).parent.mkdir(parents=True, exist_ok=True)
            Path(cwd, name).write_bytes(text)
        env = {"PATH": "/usr/bin:/bin", "HOME": home, "TMPDIR": home,
               "HIRSEL_OFFLINE": "1", "HIRSEL_NO_RESIDENT": "1"}
        result = subprocess.run([program, *argv], cwd=cwd, env=env, input=data,
                                capture_output=True, timeout=timeout)
        return result.returncode, result.stdout, result.stderr, snapshot(cwd) if tree else None


def declarations(oracle):
    code, out, err, _ = run(oracle, ["help", "--json"])
    if code:
        raise SystemExit(f"help --json failed: {code} {err!r}")
    return json.loads(out)["result"]["commands"]


def misspellings(word):
    yield word[:-1]
    yield word + word[-1]
    if len(word) > 2:
        yield word[1] + word[0] + word[2:]


def typos(words, known):
    for typo in misspellings(words[-1]):
        if typo and " ".join([*words[:-1], typo]) not in known:
            yield [*words[:-1], typo]


def declared(command):
    return {name for option in command["options"] for name in option["names"]}


def takes(command, tail):
    """Whether `command WORD *tail` parses as a request by the command's declared operands and options."""
    return command is not None and command["operands"] in BARE and set(tail) <= declared(command)


def value_forms(option):
    """Spellings that consume this option and leave the parser expecting more."""
    name = option["names"][0]
    syntax = option["syntax"]
    if syntax == "value":
        return [[name, "v"], [name, "-"], [name, "-5"], [name, "1e3"]]
    if syntax == "optional_equals":
        return [[name], [name + "=5s"], [name + "=250ms"]]
    if syntax == "optional_value":
        return [[name], [name + "=exact"], [name, "sampled"]]
    return [[name]]


def accepted_operand(command):
    """The shortest operand list the command accepts, so option checks are reached."""
    if command["operands"].startswith("host/"):
        return [f"host/{HEX}/{HEX}"]
    if command["operands"] == "one_or_pair":
        return ["a"]
    return []


def cases(commands):
    """Requests whose stdout, stderr and status must equal the installed `hirsel`."""
    known = {command["name"]: command for command in commands}
    yield []
    yield ["--help"]
    yield ["-h"]
    yield ["--version", "x"]
    yield ["--version", "--json"]
    yield ["help", "--json", "nowhere"]
    yield ["help", "--json"]
    yield ["--json", "--help"]
    for command in commands:
        words = command["name"].split(" ")
        yield [*words, "--help"]
        yield [*words, "-h"]
        yield ["help", *words]
        yield ["help", *words, "--json"]
        yield ["--json", "help", *words]
        yield [*words, "--help", "--json"]
        yield ["help", *words[:-1], "zz" + words[-1]]
        for refusal in (["--zz"], ["--zz", "--json"], ["-"], ["--mem", "--help"],
                        ["--mem=exact", "--help"], ["--mem=bad"], ["--seed", "--help"],
                        ["--seed=1"], ["--wait=5x"], ["--wait=", "--zz"], ["--wait=99999999999999999999s"]):
            yield [*words, *refusal]
        if command["operands"] != "guest_tail":
            yield [*words, "--", "--zz"]
        yield ["--json", *words, "--zz"]
        yield ["-C", "dir", *words, "--zz"]
        for count in range(1, 4):
            yield [*words, *["a"] * count, "--help"]
            yield [*words, *["a"] * count, "--zz", "--json"]
        parent = known.get(" ".join(words[:-1]))
        for typo in typos(words, known):
            for tail in ([], ["--json"]):
                if not takes(parent, tail):
                    yield [*typo, *tail]
        if command["operands"] == "namespace":
            yield [*words, "nowhere"]
            yield [*words, "nowhere", "--json"]
        if command["operands"].startswith("host/"):
            for operand in MALFORMED:
                yield [*words, operand]
                yield [*words, operand, "--json"]
            if "--json" not in declared(command):
                for operand in WELL_FORMED:
                    yield [*words, operand, "--json"]
        words = [*words, *accepted_operand(command)]
        once = [option for option in command["options"] if option["multiplicity"] == "once"]
        for first, second in zip(once, once[1:]):
            for a, b in ((first, second), (second, first)):
                twice = [*value_forms(a)[0], *value_forms(a)[0], *value_forms(b)[0], *value_forms(b)[0]]
                yield [*words, *twice]
                yield [*words, *twice, "--json"]
        for option in command["options"]:
            name = option["names"][0]
            if name == "--help":
                continue
            for form in value_forms(option):
                yield [*words, *form, "--help"]
                yield [*words, *form, "--zz"]
                if option["multiplicity"] == "once":
                    yield [*words, *form, *form]
                    yield [*words, *form, *form, "--json"]
            if option["syntax"] == "value":
                yield [*words, name]
                yield [*words, name, "--json"]
                yield [*words, name, "--zz"]
                for short in option["names"]:
                    if len(short) == 2 and short != "--":
                        yield [*words, short + "v", "--zz"]
                        yield [*words, short + "=v", "--zz"]


def fmt_served(argv):
    """fmt in an empty directory, where named files are absent: mode conflicts, a data path naming the directory,
    paths beside --stdin, formatting supplied bytes, relative missing paths, and discovering no sources in the directory."""
    words = argv[1:]
    data, signatures = "--data" in words, "--signatures" in words
    paths = [word for word in words if not word.startswith("--")]
    if data and signatures or not paths:
        return True
    for path in paths:
        if path.startswith("/") or ".." in PurePosixPath(path).parts:
            return False
    return True


def served(name, argv):
    """Requests the Direct command line dispatches, so they must match hirsel; reading supplied input is served by fmt and lock inspect."""
    if name == "fmt":
        return fmt_served(argv)
    if name == "new":
        words = argv[1:]
        if "--place" in words and "--lib" not in words:
            return False
        return SUPPLIED not in words
    if name == "lock inspect":
        return True
    return (name.split(" ")[0] in SERVED or name in SERVED) and SUPPLIED not in argv


def fmt_requests():
    for flags in ((), ("--signatures",), ("--data",), ("--data", "--signatures")):
        for stdin in ((), (SUPPLIED,)):
            for path in ((), *((p,) for p in FMT_PATHS)):
                yield ("fmt", *stdin, *flags, *path)


def supplied():
    """fmt input per mode: tracked files as written and unindented, the other mode's files, refused bytes, and documents around and past the configuration byte budget."""
    for mode, path in CORPUS:
        text = Path(path).read_bytes()
        loose = b"\n".join(line.lstrip() for line in text.split(b"\n"))
        other = MODES["source" if mode == "data" else "data"]
        for flags, data, refused in ((MODES[mode], text, False), (MODES[mode], loose, False), (other, text, True)):
            for check in ((), ("--check",)):
                yield ("fmt", SUPPLIED, *flags, *check), data, refused
    for mode, data in REFUSED:
        for check in ((), ("--check",)):
            yield ("fmt", SUPPLIED, *MODES[mode], *check), data, True
    for mode, flags in MODES.items():
        yield ("fmt", SUPPLIED, *flags), b"p.P(a: " + b"[" * 63 + b"1" + b"]" * 63 + b")\n", mode != "data"
        for size in (CONFIG_BYTES - (1 << 15), CONFIG_BYTES, CONFIG_BYTES + 1, 3 * CONFIG_BYTES):
            for check in ((), ("--check",)):
                yield ("fmt", SUPPLIED, *flags, *check), sized(mode, size), False


def sized(mode, size):
    """A `size`-byte document of many short items, which formatting lengthens; data input exceeds the configuration node budget."""
    if mode == "data":
        body = b"p.P(a: [\n" + b"1,\n" * ((size - 64) // 3) + b"])\n"
    else:
        item = b"pub fn f() -> u64\n" if mode == "signatures" else b"fn f() {}\n"
        body = item * ((size - 64) // len(item))
    return b"//" + b"x" * (size - len(body) - 3) + b"\n" + body


def invocations(commands):
    """Well-formed requests and the command each reaches."""
    known = {command["name"]: command for command in commands}
    yield ("--version",), "--version"
    for command in commands:
        words = command["name"].split(" ")
        if command["operands"] not in ("namespace", "one_or_pair") and not command["operands"].startswith("host/"):
            yield tuple(words), command["name"]
            if "--json" in declared(command):
                yield (*words, "--json"), command["name"]
                yield ("--json", *words), command["name"]
            if SUPPLIED in declared(command):
                yield (*words, SUPPLIED), command["name"]
                if "--json" in declared(command):
                    yield (*words, SUPPLIED, "--json"), command["name"]
                    yield ("--json", *words, SUPPLIED), command["name"]
        if command["operands"] == "one_or_pair":
            yield (*words, "a"), command["name"]
        if command["operands"] == "guest_tail":
            yield (*words, "--", "--zz"), command["name"]
        if command["operands"].startswith("host/"):
            for operand in WELL_FORMED:
                yield (*words, operand), command["name"]
                if "--json" in declared(command):
                    yield (*words, operand, "--json"), command["name"]
        parent = known.get(" ".join(words[:-1]))
        for typo in typos(words, known):
            for tail in ([], ["--json"]):
                if takes(parent, tail):
                    yield (*typo, *tail), parent["name"]


def plan(commands):
    """Map each (argv, stdin, tree) request to the command it must report unserved, or None when it must match,
    with the requests hirsel must refuse."""
    compared = dict.fromkeys((tuple(case), b"", False) for case in cases(commands))
    unserved, refusals = {}, set()
    for argv, name in [*invocations(commands), *((argv, "fmt") for argv in fmt_requests())]:
        if served(name, argv):
            compared[argv, b"", False] = None
        else:
            unserved[argv, b"", False] = name
    for argv, data, refused in supplied():
        compared.pop((argv, data, False), None)
        compared[argv, data, False] = None
        if refused:
            refusals.add((argv, data, False))
    for words, match in FILES:
        for check in ((), ("--check",)):
            key = (("fmt", *check, *words), b"", True)
            if match is False:
                unserved[key] = "fmt"
            else:
                compared[key] = None
            if match == "refuse":
                refusals.add(key)
    add_explain_cases(compared)
    if both := compared.keys() & unserved.keys():
        raise SystemExit(f"requests both compared and unserved: {sorted(both)[:5]}")
    return {**compared, **unserved}, refusals


def marker(name):
    return f"hirsel: {name} is not served by the Hirsel command line yet\n".encode()


def faults(rows):
    """Rows the gate rejects: a planned request without its exact marker or that changed its tree, or any other row
    unequal to hirsel in status, streams or tree."""
    untouched = snapshot_of(fixture())
    for key, name, mine, actual in rows:
        if name is not None:
            if mine != (UNSERVED, b"", marker(name), untouched if key[2] else None):
                yield key, name, mine, actual
        elif mine[0] == UNSERVED or mine != actual:
            yield key, name, mine, actual


def snapshot_of(tree):
    return tuple(sorted(tree.items()))


def data_no_path_argv(argv):
    words = argv[1:]
    return bool(argv) and argv[0] == "fmt" and "--data" in words and all(w in ("--data", "--check") for w in words)


def compare(candidate, oracle, workers=8, heavy_workers=HEAVY_WORKERS):
    planned, refusals = plan(declarations(oracle))
    heavy = threading.BoundedSemaphore(heavy_workers)

    def bounded(program, key):
        if len(key[1]) < HEAVY_INPUT:
            return run(program, *key)
        with heavy:
            return run(program, *key)

    def oracle_key(key):
        argv, data, tree = key
        return ((*argv, "."), data, tree) if data_no_path_argv(argv) else key

    with ThreadPoolExecutor(workers) as pool:
        ours = dict(zip(planned, pool.map(lambda key: bounded(candidate, key), planned)))
        asked = [key for key, name in planned.items()
                 if key in refusals or name is None and ours[key][0] != UNSERVED]
        theirs = dict(zip(asked, pool.map(lambda key: bounded(oracle, oracle_key(key)), asked)))
    untouched = snapshot_of(fixture())
    for key in asked:
        if data_no_path_argv(key[0]):
            expected = (*DATA_NO_PATH, untouched if key[2] else None)
            if theirs[key] != expected:
                raise SystemExit(f"oracle explicit-dot data refusal drifted for {list(key[0])}: {theirs[key][:3]!r}")
    accepted = [key for key in refusals if theirs[key][0] not in (1, 2) or not theirs[key][2]
                or (theirs[key][1] if not key[2] else theirs[key][3] != untouched)]
    written = [key for key in theirs if key[2] and "--check" in key[0] and theirs[key][3] != untouched]
    if written:
        raise SystemExit(f"hirsel writes under --check for {list(written[0][0])}")
    small = [key for key, name in planned.items() if len(key[1]) == CONFIG_BYTES - (1 << 15)
             and "--check" not in key[0] and key in theirs and len(theirs[key][1]) <= CONFIG_BYTES]
    if small:
        raise SystemExit(f"formatting does not grow {list(small[0][0])} past {CONFIG_BYTES} bytes")
    if accepted:
        raise SystemExit(f"hirsel does not refuse {len(accepted)} planned refusals, first {accepted[0][0]}")
    return [(key, name, ours[key], theirs.get(key)) for key, name in planned.items()]


def controls(rows):
    """Require the gate to reject an unserved claim on each request that must match or name another command, a missed
    or stray write, and wrong fmt answers."""
    index = {key: position for position, (key, *_) in enumerate(rows)}
    refused = next(key for key, name, mine, _ in rows
                   if name is None and len(key[0]) == 2 and key[0][1] == "--zz" and mine[0] != UNSERVED)
    other = next(key for key, name, *_ in rows if name not in (None, "--version"))
    loose = next(key for key, name, mine, _ in rows if name is None and key[1] and mine[1] != key[1])
    rejected = next(key for key, name, _, actual in rows
                    if name is None and not key[2] and "--data" in key[0] and actual is not None and actual[0] in (1, 2))
    data_refused = next(key for key, name, _, actual in rows
                        if name is None and key[2] and "bad.hcfg" in key[0] and actual is not None)
    wrote = next(key for key, name, _, actual in rows if name is None and key[2] and actual[3] != snapshot_of(fixture()))
    planned = next(key for key, name, _, _ in rows if name == "fmt" and key[2])
    stray = snapshot_of({**fixture(), "a.hcfg": b"p.P(\n    a: 1,\n)\n"})
    blank = (UNSERVED, b"", marker("fmt"), None)

    def plain(argv):
        return argv, b"", False

    def unserved(name):
        return UNSERVED, b"", marker(name), None
    setup = plain(("toolchain", "setup", "install", "--json"))
    swaps = [(plain(("help", "--json")), unserved("help --json")),
             (plain(("--json", "--help")), unserved("help")),
             (plain(("--version", "x")), unserved("--version")),
             (refused, unserved(refused[0][0])),
             (plain(("--version",)), unserved("foo")),
             (plain(("--version",)), (UNSERVED, b"", repr(b"unknown exit 70\n").encode(), None)),
             (plain(("--version",)), (UNSERVED, b"hirsel\n", marker("--version"), None)),
             (plain(("--version",)), (2, b"", b"hirsel: --version failed\n", None)),
             (other, unserved("help")),
             (plain(("toolchain", "list")), unserved("toolchain list")),
             (plain(("lock", "inspect")), unserved("lock inspect")),
             (plain(("lock", "inspect", SUPPLIED)), unserved("lock inspect")),
             (loose, (0, loose[1], b"", None)),
             (rejected, unserved("fmt")),
             (rejected, (0, b"", b"", None)),
             (data_refused, (*blank[:3], snapshot_of(fixture()))),
             (data_refused, (*rows[index[data_refused]][3][:3], stray)),
             (plain(("fmt", "--data")), unserved("fmt")),
             (plain(("fmt", "--data")), (2, b"", b"hirsel: no .hirsel sources in .\n", None)),
             ((("fmt", "--data"), b"", True), (*blank[:3], snapshot_of(fixture()))),
             (plain(("fmt", "--data", "a.hcfg")), (2, b"", b"hirsel: data formatting requires files or --stdin\n", None)),
             (wrote, (*rows[index[wrote]][3][:3], snapshot_of(fixture()))),
             (planned, blank),
             (planned, (*blank[:3], stray)),
             (planned, (1, b"", b"wrong\n", snapshot_of(fixture()))),
             (setup, (2, rows[index[setup]][3][1].replace(b'"contract":"read"', b'"contract":"submit"'), b"", None))]
    for key, mine in swaps:
        row = rows[index[key]]
        changed = [*rows[:index[key]], (key, row[1], mine, row[3]), *rows[index[key] + 1:]]
        if [fault[0] for fault in faults(changed)] != [key]:
            raise SystemExit(f"gate accepts {mine[:3]!r} for {list(key[0])}")
    return len(swaps)


def require_bwrap():
    """Refuse when the generator's sandbox cannot run; callers check before building, never skip the step."""
    try:
        probe = subprocess.run([BWRAP, "--unshare-all", "--ro-bind", "/", "/", "true"], capture_output=True, timeout=30)
    except OSError as error:
        raise SystemExit(f"the command line differential needs {BWRAP}: {error}")
    if probe.returncode:
        raise SystemExit(f"the command line differential needs a working {BWRAP}: rc {probe.returncode} "
                         f"{probe.stderr.decode(errors='replace').strip()}")


def check_fmt_contracts(candidate, oracle, base_env=None):
    """Preserve the retired command/format.rs and data-mode fmt contracts across the Direct CLI and live hirsel."""
    def invoke(program, cwd, argv, data=b""):
        env = dict(base_env) if base_env is not None else {
            "PATH": "/usr/bin:/bin", "HOME": str(cwd), "TMPDIR": str(cwd),
            "HIRSEL_OFFLINE": "1", "HIRSEL_NO_RESIDENT": "1",
        }
        r = subprocess.run([program, *argv], cwd=cwd, env=env, input=data, capture_output=True, timeout=60)
        return r.returncode, r.stdout, r.stderr

    # 1. Exact stdin bytes and refusal locations on both Direct CLI and installed hirsel.
    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        sig_in = b"pub fn f(x:u64)->u64\r\n"
        sig_canon = b"pub fn f(x: u64) -> u64\n"
        bad_scalar = "// header\r\nfn bad() { \"  é→😀  \" # }\r\n".encode()
        for program in (candidate, oracle):
            assert invoke(program, cwd, ["fmt", "--stdin", "--signatures"], sig_in) == (0, sig_canon, b"")
            assert invoke(program, cwd, ["fmt", "--stdin", "--check", "--signatures"], sig_in) == (1, b"", b"")
            assert invoke(program, cwd, ["fmt", "--stdin", "--check", "--signatures"], sig_canon) == (0, b"", b"")
            assert invoke(program, cwd, ["fmt", "--stdin"], b"// ok\r\n\xff") == (
                1, b"", b"<stdin>:2:1-2: LANG-1: source is not UTF-8\n")
            rc, out, err = invoke(program, cwd, ["fmt", "--stdin"], bad_scalar)
            assert (rc, out) == (1, b"") and b"<stdin>:2:22-23: LANG-1: " in err, (program, rc, out, err)
            for check_flag in ([], ["--check"]):
                assert invoke(program, cwd, ["fmt", "--data", "--stdin", *check_flag], b"p.P(") == (
                    1, b"", b"<stdin>:1:5: LANG-5: expected `)` to close `(`\n")
                deep = b"p.P(a: " + b"[" * 64 + b"1" + b"]" * 64 + b")\n"
                assert invoke(program, cwd, ["fmt", "--data", "--stdin", *check_flag], deep) == (
                    2, b"", b"<stdin>:1:72-73: resource: parser nesting limit of 128 active productions reached at bytes 71..72\n")

        a_raw, bad_raw, b_raw = b"p.P(a:1)", b"p.P(", b"p.P(b:2)"
        (cwd / "a.hcfg").write_bytes(a_raw)
        (cwd / "bad.hcfg").write_bytes(bad_raw)
        (cwd / "b.hcfg").write_bytes(b_raw)
        for program in (candidate, oracle):
            for perm in (["a.hcfg", "bad.hcfg", "b.hcfg"], ["b.hcfg", "bad.hcfg", "a.hcfg"]):
                for check_flag in ([], ["--check"]):
                    assert invoke(program, cwd, ["fmt", *check_flag, *perm]) == (
                        1, b"a.hcfg\nb.hcfg\n", b"bad.hcfg:1:5: LANG-5: expected `)` to close `(`\n")
                    assert (cwd / "a.hcfg").read_bytes() == a_raw
                    assert (cwd / "bad.hcfg").read_bytes() == bad_raw
                    assert (cwd / "b.hcfg").read_bytes() == b_raw

    # 2. Directory preparation, no partial writes, and matching check --inputs sites on the live caller.
    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        good = cwd / "a.hirsel"
        good_source = b"fn a(){1}"
        good.write_bytes(good_source)
        bad = cwd / "main.hirsel"
        bad_source = "// header\r\nfn bad() { \"  é→😀  \" # }\r\n".encode()
        bad.write_bytes(bad_source)
        manifest = cwd / "inputs.json"
        manifest.write_text(json.dumps({
            "core": {"name": "core", "version": "1"},
            "packages": [{
                "package": {"name": "app", "version": "1"},
                "sources": [{"file": str(bad), "modules": ["main"], "signatures": False}],
                "dependencies": [],
            }],
        }))
        store = cwd / "store"
        rc, _, check_err = invoke(oracle, cwd, ["check", "--inputs", str(manifest), "--store", str(store)])
        assert rc == 1 and f"{bad}:2:22-23: LANG-1 ".encode() in check_err, (rc, check_err)
        for program in (candidate, oracle):
            rc, out, err = invoke(program, cwd, ["fmt", "."])
            assert rc == 1 and out == b"./a.hirsel\n", (program, rc, out, err)
            assert b"./main.hirsel:2:22-23: LANG-1: " in err, (program, err)
            assert good.read_bytes() == good_source and bad.read_bytes() == bad_source
        bad.unlink()
        for program in (candidate, oracle):
            good.write_bytes(good_source)
            assert invoke(program, cwd, ["fmt", "--check", "a.hirsel"]) == (1, b"a.hirsel\n", b"")
            assert good.read_bytes() == good_source
            assert invoke(program, cwd, ["fmt", "a.hirsel"]) == (0, b"a.hirsel\n", b"")
            assert good.read_bytes() == b"fn a() {\n    1\n}\n"

    # 3. Unreadable-path matrix: Direct CLI on fmt/fmt --check, live installed hirsel across all 10 commands.
    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        for argv in (["fmt", "missing"], ["fmt", "--check", "missing"]):
            rc, _, err = invoke(candidate, cwd, argv)
            assert rc == 2 and b"missing: No such file or directory" in err, (argv, rc, err)
        missing = str(cwd / "missing")
        for command in (["fmt"], ["fmt", "--check"], ["build"], ["check"], ["test"], ["run"],
                        ["inspect"], ["audit"], ["lock"], ["data", "check"]):
            rc, _, err = invoke(oracle, cwd, [*command, missing])
            assert rc == 2 and f"{missing}: No such file or directory".encode() in err, (command, rc, err)

    # 4. Foreign manifest resolution parity between check and fmt on both Direct CLI and installed hirsel.
    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        ffi = cwd / "ffi"
        ffi.mkdir()
        (ffi / "hirsel.hcfg").write_text(
            'pkg_v1.Package(\n    name: "fixture.test/ffi",\n    version: "1.0.0",\n    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n    sources: [("api.hirsel", "api"), ("native.hirsel", "native")],\n'
            '    dependencies: [],\n    foreign: Some([("native", Native(symbols: "aa_", archives: []))]),\n)\n')
        (ffi / "api.hirsel").write_text(
            "pub opaque type Api {}\n\npub fn ping(f: Foreign[Api]) -> u64 {\n    native.ping(f)\n}\n")
        unformatted = (
            "/// Opens the codec for `channels` channels.\npub fn open(f:Foreign[api.Api],channels:i32)->i32\n\n"
            "// Raw calls follow.\npub fn ping( f: Foreign[api.Api] ) -> u64\n\n"
            "/// Closes the codec.\n/// A second doc line.\npub fn close(f: Foreign[api.Api],handle:i32)\n")
        canonical = (
            "/// Opens the codec for `channels` channels.\npub fn open(f: Foreign[api.Api], channels: i32) -> i32\n\n"
            "// Raw calls follow.\npub fn ping(f: Foreign[api.Api]) -> u64\n\n"
            "/// Closes the codec.\n/// A second doc line.\npub fn close(f: Foreign[api.Api], handle: i32)\n")
        (ffi / "native.hirsel").write_text(unformatted)
        rc, _, err = invoke(oracle, cwd, ["check", "ffi"])
        assert rc == 0, (rc, err)
        for program in (candidate, oracle):
            (ffi / "native.hirsel").write_text(unformatted)
            assert invoke(program, cwd, ["fmt", "--check", "ffi"]) == (1, b"ffi/native.hirsel\n", b"")
            assert invoke(program, cwd, ["fmt", "ffi"]) == (0, b"ffi/native.hirsel\n", b"")
            assert (ffi / "native.hirsel").read_text() == canonical
            assert invoke(program, cwd, ["fmt", "--check", "ffi"]) == (0, b"", b"")
        rc, _, err = invoke(oracle, cwd, ["check", "ffi"])
        assert rc == 0, (rc, err)

    # 5. Permission refusals, invalid manifests, --data no-path, and Dir(".") confinement / symlink refusals.
    with tempfile.TemporaryDirectory() as outer_tmp:
        outer, cwd = Path(outer_tmp), Path(outer_tmp) / "work"
        outside_src, outside_cfg, outside_dir = outer / "outside.hirsel", outer / "outside.hcfg", outer / "outside-dir"
        for d in (outside_dir, cwd, cwd / "sub", cwd / "walk_link", cwd / "sympkg", cwd / "badpkg", cwd / "cycle_dir"):
            d.mkdir(parents=True, exist_ok=True)
        for p, raw in ((outside_src, b"fn out(){1}"), (outside_cfg, b"p.P(a:1)"),
                       (outside_dir / "a.hirsel", b"fn out(){1}"), (outside_dir / "a.hcfg", b"p.P(a:1)")):
            p.write_bytes(raw)
        for check_flag in ([], ["--check"]):
            assert invoke(candidate, cwd, ["fmt", "--data", *check_flag]) == DATA_NO_PATH
        for p, raw in ((cwd / "a.hirsel", b"fn a(){1}"), (cwd / "a.hcfg", b"p.P(a:1)"),
                       (cwd / "sub/keep.hirsel", b"fn k(){1}"), (cwd / "walk_link/sibling.hirsel", b"fn s(){1}"),
                       (cwd / "sympkg/m.hirsel", b"fn m(){1}"), (cwd / "badpkg/hirsel.hcfg", b"pkg_v1.Package("),
                       (cwd / "badpkg/m.hirsel", b"fn m(){1}"), (cwd / "cycle_dir/local.hirsel", b"fn c(){1}")):
            p.write_bytes(raw)
        for check_flag in ([], ["--check"]):
            assert invoke(candidate, cwd, ["fmt", "--data", *check_flag]) == DATA_NO_PATH
        assert (cwd / "a.hirsel").read_bytes() == b"fn a(){1}" and (cwd / "a.hcfg").read_bytes() == b"p.P(a:1)"
        if os.geteuid() != 0:
            unreadable, readonly, locked = cwd / "no_read.hirsel", cwd / "ro.hirsel", cwd / "locked_dir"
            locked.mkdir()
            for p, raw, mode in ((locked / "inner.hirsel", b"fn x(){1}", None), (unreadable, b"fn u(){1}", 0o000), (readonly, b"fn r(){1}", 0o444)):
                p.write_bytes(raw)
                if mode is not None:
                    os.chmod(p, mode)
            os.chmod(locked, 0o000)
            try:
                for argv in (["fmt", "no_read.hirsel"], ["fmt", "ro.hirsel"], ["fmt", "locked_dir"]):
                    ours, theirs = invoke(candidate, cwd, argv), invoke(oracle, cwd, argv)
                    assert ours == theirs and ours[0] == 2 and b"Permission denied" in ours[2], (argv, ours, theirs)
                assert readonly.read_bytes() == b"fn r(){1}"
            finally:
                for p, mode in ((unreadable, 0o644), (readonly, 0o644), (locked, 0o755)):
                    os.chmod(p, mode)
        assert invoke(candidate, cwd, ["fmt", "badpkg"]) == (2, b"", b"hirsel: badpkg/hirsel.hcfg: invalid package manifest\n")
        assert invoke(oracle, cwd, ["fmt", "badpkg"])[0] == 2 and (cwd / "badpkg/m.hirsel").read_bytes() == b"fn m(){1}"
        for target, link in ((outside_src, cwd / "link.hirsel"), (outside_cfg, cwd / "link.hcfg"),
                             (outside_dir, cwd / "dirlink"), (outside_src, cwd / "walk_link/esc.hirsel"),
                             (outside_cfg, cwd / "sympkg/hirsel.hcfg"), ("..", cwd / "cycle_dir/up")):
            os.symlink(str(target), link)
        for argv in (["fmt", "../outside.hirsel"], ["fmt", "--data", "../outside.hcfg"], ["fmt", "sub/../a.hirsel"],
                     ["fmt", str(outside_src)], ["fmt", "--data", str(outside_cfg)], ["fmt", "link.hirsel"],
                     ["fmt", "--data", "link.hcfg"], ["fmt", "dirlink"], ["fmt", "dirlink/a.hirsel"],
                     ["fmt", "--data", "dirlink/a.hcfg"], ["fmt", "walk_link"], ["fmt", "sympkg/m.hirsel"]):
            assert invoke(candidate, cwd, argv) == (UNSERVED, b"", marker("fmt")), argv
        assert outside_src.read_bytes() == b"fn out(){1}" and outside_cfg.read_bytes() == b"p.P(a:1)"
        assert (outside_dir / "a.hirsel").read_bytes() == b"fn out(){1}" and (outside_dir / "a.hcfg").read_bytes() == b"p.P(a:1)"
        assert (cwd / "walk_link/sibling.hirsel").read_bytes() == b"fn s(){1}" and (cwd / "sympkg/m.hirsel").read_bytes() == b"fn m(){1}"
        assert invoke(candidate, cwd, ["fmt", "cycle_dir"]) == (0, b"cycle_dir/local.hirsel\n", b"")
        assert (cwd / "cycle_dir/local.hirsel").read_bytes() == b"fn c() {\n    1\n}\n"
        assert (cwd / "a.hirsel").read_bytes() == b"fn a(){1}" and outside_src.read_bytes() == b"fn out(){1}"


def check_lock_inspect_contracts(candidate, oracle=None, base_env=None):
    """Preserve all six retired lock_stdin/tests.rs laws across Direct CLI / tools/hirsel and live hirsel."""
    root_sub = "a" * 64
    root_lib = "b" * 64
    root_shared = "c" * 64
    root_tool_only = "d" * 64
    realistic = (
        "// hirsel.lock: written by hirsel; do not edit.\n"
        "pkg_v1.Lock(\n"
        "    packages: [\n"
        '        ("example.test/lib@1", LockRow(\n'
        '            kind: Published(\n'
        '                version: "1.2.0",\n'
        f'                root: "sha256:{root_lib}",\n'
        '                source: Registry("https://pkg.example.test"),\n'
        "            ),\n"
        '            edges: ["example.test/shared@1"],\n'
        "        )),\n"
        '        ("example.test/shared@1", LockRow(\n'
        "            kind: Published(\n"
        '                version: "1.0.0",\n'
        f'                root: "sha256:{root_shared}",\n'
        '                source: Via("example.test/lib@1"),\n'
        "            ),\n"
        "            edges: [],\n"
        "        )),\n"
        '        ("example.test/toolchain_only@1", LockRow(\n'
        "            kind: Published(\n"
        '                version: "1.3.0",\n'
        f'                root: "sha256:{root_tool_only}",\n'
        '                source: Via("toolhost@1"),\n'
        "            ),\n"
        "            edges: [],\n"
        "        )),\n"
        '        ("local/app@1", LockRow(\n'
        '            kind: Member(version: "1.0.0", dir: "."),\n'
        '            edges: ["example.test/lib@1", "local/sub@1", "std@1", "toolhost@1"],\n'
        "        )),\n"
        '        ("local/sub@1", LockRow(\n'
        f'            kind: Member(version: "1.0.0", dir: "sub", exact_root: Some("sha256:{root_sub}")),\n'
        '            edges: ["std@1"],\n'
        "        )),\n"
        '        ("std@1", LockRow(kind: Toolchain, edges: [])),\n'
        '        ("toolhost@1", LockRow(kind: Toolchain, edges: ["example.test/shared@1", "example.test/toolchain_only@1"])),\n'
        "    ],\n"
        ")\n"
    )
    no_root = (
        "pkg_v1.Lock(\n"
        "    packages: [\n"
        '        ("local/sub@1", LockRow(kind: Member(version: "1.0.0", dir: "sub"), edges: ["std@1"])),\n'
        '        ("std@1", LockRow(kind: Toolchain, edges: [])),\n'
        "    ],\n"
        ")\n"
    )
    archived = (
        "pkg_v1.Lock(\n"
        "    packages: [\n"
        '        ("example.test/archived@1", LockRow(\n'
        f'            kind: Published(version: "1.0.0", root: "sha256:{root_lib}", source: Archive("does/not/exist.hpkg")),\n'
        "            edges: [],\n"
        "        )),\n"
        '        ("local/app@1", LockRow(kind: Member(version: "1.0.0", dir: "missing_member_dir"), edges: ["example.test/archived@1"])),\n'
        "    ],\n"
        ")\n"
    )
    orphan = (
        'pkg_v1.Lock(packages: [("example.test/orphan@1", LockRow('
        f'kind: Published(version: "1.0.0", root: "sha256:{root_lib}", source: Store), edges: []))])\n'
    )
    programs = (candidate, oracle) if oracle is not None else (candidate,)

    def invoke(program, cwd, argv, data=b""):
        env = dict(base_env) if base_env is not None else {
            "PATH": "/usr/bin:/bin", "HOME": str(cwd), "TMPDIR": str(cwd),
            "HIRSEL_OFFLINE": "1", "HIRSEL_NO_RESIDENT": "1",
        }
        r = subprocess.run([program, *argv], cwd=cwd, env=env, input=data, capture_output=True, timeout=60)
        return r.returncode, r.stdout, r.stderr

    def both(cwd, argv, data=b""):
        results = [invoke(p, cwd, argv, data) for p in programs]
        if len(results) == 2:
            assert results[0] == results[1], (argv, results[0], results[1])
        return results[0]

    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        assert not any(cwd.iterdir())
        # 1. Reject positional lock path and missing --stdin.
        rc, _, _ = both(cwd, ["lock", "inspect", "hirsel.lock"])
        assert rc == 2
        rc, out, err = both(cwd, ["lock", "inspect", "--json"])
        assert rc == 2 and err == b""
        env = json.loads(out)
        assert env["outcome"]["kind"] == "Invalid" and env["error"]["code"] == "invalid_input"

        # 2. Distinguish member inventory from complete publication closure (JSON + text).
        rc, out, err = both(cwd, ["lock", "inspect", "--stdin", "--json"], realistic.encode())
        assert rc == 0 and err == b""
        env = json.loads(out)
        assert env["command"] == "lock inspect" and env["exit"] == 0 and env["outcome"]["kind"] == "Observed"
        res = env["result"]
        assert res["inert"] is True and res["source"] == "stdin"
        assert res["inventory"] == {
            "boundary": "toolchain",
            "locals": [
                {"directory": ".", "identity": "local/app@1", "exact_root": None},
                {"directory": "sub", "identity": "local/sub@1", "exact_root": root_sub},
            ],
            "pins": [
                {"identity": "example.test/lib@1", "root": root_lib},
                {"identity": "example.test/shared@1", "root": root_shared},
            ],
        }
        assert res["publication_closure"] == {
            "boundary": "complete",
            "toolchains": ["std@1", "toolhost@1"],
            "pins": [
                {"identity": "example.test/lib@1", "version": "1.2.0", "root": root_lib,
                 "source": "registry:https://pkg.example.test", "toolchain_only": False},
                {"identity": "example.test/shared@1", "version": "1.0.0", "root": root_shared,
                 "source": "via:example.test/lib@1", "toolchain_only": False},
                {"identity": "example.test/toolchain_only@1", "version": "1.3.0", "root": root_tool_only,
                 "source": "via:toolhost@1", "toolchain_only": True},
            ],
            "toolchain_only_pins": [{"identity": "example.test/toolchain_only@1", "root": root_tool_only}],
        }
        rc, out, err = both(cwd, ["lock", "inspect", "--stdin"], realistic.encode())
        assert rc == 0 and err == b""
        text = out.decode()
        assert "Member / compiler-query inventory (stops at Toolchain):" in text
        assert "Complete frozen publication closure:" in text and "(toolchain-only)" in text

        # 3. Workspace without root package emits "." with null identity.
        rc, out, err = both(cwd, ["lock", "inspect", "--stdin", "--json"], no_root.encode())
        assert rc == 0 and err == b""
        res = json.loads(out)["result"]
        assert res["inventory"]["locals"] == [
            {"directory": ".", "identity": None, "exact_root": None},
            {"directory": "sub", "identity": "local/sub@1", "exact_root": None},
        ]
        assert res["inventory"]["pins"] == [] and res["publication_closure"]["toolchains"] == ["std@1"]

        # 4. Empty unrelated cwd with zero workspace resolution.
        rc, out, err = both(cwd, ["lock", "inspect", "--stdin", "--json"], archived.encode())
        assert rc == 0 and err == b""
        assert json.loads(out)["result"]["publication_closure"]["pins"][0]["source"] == "archive:does/not/exist.hpkg"

        # 5. Malformed, orphan, legacy TOML, unknown field with fix/hint, duplicate field, and oversized stdin.
        for data, want_rc, want_code, want_err in (
            (b"not a valid lockfile {{{", 1, "data_invalid", None),
            (b"pkg_v1.Lock(packagez: [])\n", 1, "data_invalid", None),
            (b"pkg_v1.Lock(packages: [], packages: [])\n", 1, "data_invalid", None),
            (orphan.encode(), 1, "data_invalid", "malformed_graph"),
            (b"version = 1\n[[package]]\n", 1, "data_invalid", "legacy_toml"),
            (b" " * (CONFIG_BYTES + 16), 3, "data_incomplete", None),
        ):
            rc, out, err = both(cwd, ["lock", "inspect", "--stdin", "--json"], data)
            assert rc == want_rc and err == b"", (rc, out, err)
            env = json.loads(out)
            assert env["outcome"]["kind"] == "Refused" and env["error"]["code"] == want_code
            if want_err is not None:
                assert env["result"]["error"] == want_err
            both(cwd, ["lock", "inspect", "--stdin"], data)

        # 6. Graph and schema refusals never emit a partial inventory.
        for mutated, kind in (
            (realistic.replace(root_tool_only, root_lib), "duplicate"),
            (realistic.replace('Via("toolhost@1")', 'Via("missing@1")'), "missing"),
            (realistic.replace('Via("toolhost@1")', 'Via("std@1")'), "malformed_graph"),
            (realistic.replace('dir: "sub"', 'dir: "@sub"'), "malformed_graph"),
            (realistic.replace('dir: "sub"', 'dir: "a/../b"'), "document"),
        ):
            rc, out, err = both(cwd, ["lock", "inspect", "--stdin", "--json"], mutated.encode())
            assert rc == 1 and err == b""
            env = json.loads(out)
            assert env["error"]["code"] == "data_invalid"
            want_res = {"inert": True, "source": "stdin", "valid": False}
            if kind != "document":
                want_res["error"] = kind
            assert env["result"] == want_res
        assert not any(cwd.iterdir())


def check_new_contracts(candidate, oracle):
    """Compare Direct CLI `new` and `new --lib` against Rust `hirsel` on exit status, streams, and generated trees."""
    def run_new(program, argv, seed_files=None):
        with tempfile.TemporaryDirectory() as home:
            cwd = Path(home) / "work"
            cwd.mkdir()
            for rel, content in (seed_files or {}).items():
                path = cwd / rel
                if content is None:
                    path.mkdir(parents=True, exist_ok=True)
                else:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_bytes(content)
            env = {"PATH": "/usr/bin:/bin", "HOME": home, "TMPDIR": home,
                   "XDG_CACHE_HOME": home, "HIRSEL_OFFLINE": "1", "HIRSEL_NO_RESIDENT": "1"}
            r = subprocess.run([program, *argv], cwd=cwd, env=env, capture_output=True, timeout=60)
            return r.returncode, r.stdout, r.stderr, snapshot(cwd)

    cases_matrix = [
        (["new"], None),
        (["new", "--lib"], None),
        (["new", "--lib", "--place"], None),
        (["new", "acme.dev/both", "--lib", "--place"], None),
        (["new", "app"], None),
        (["new", "libapp", "--lib"], None),
        (["new", "."], None),
        (["new", "./"], None),
        (["new", "nested/project"], None),
        (["new", "./github.com/sam/json"], None),
        (["new", "github.com/sam/json"], None),
        (["new", "acme.dev/http"], None),
        (["new", "k.hirsel.ai/q7m3xk2hbn4fz6tw5yd2lcrvge/codec"], None),
        (["new", "z.dev/app"], None),
        (["new", "github.com/sam/library", "--lib"], None),
        *(
            (["new", bad], None)
            for bad in (
                "GitHub.com/sam/json", "github..com/sam/json", "github.com/-sam/json",
                "github.com/sam/", "github.com/sam/../json", "github.com/sam/sub/json",
                "github.com/sam/json@1", "github.com/sam/json/", "1.2/foo",
            )
        ),
        (["new", "taken"], {"taken": b"not a dir\n"}),
        (["new", "."], {".git/HEAD": b"ref: refs/heads/main\n", "README.md": b"# Existing\n",
                        ".gitignore": b"custom-ignore\n", "AGENTS.md": b"# Custom Agents\n"}),
        (["new", "dup"], {"dup/hirsel.hcfg": b"// keep\n"}),
        (["new", "dup"], {"dup/main.hirsel": b"// keep\n"}),
        (["new", "dup"], {"dup/tests.hirsel": b"// keep\n"}),
        (["new", "dup", "--lib"], {"dup/lib.hirsel": b"// keep\n"}),
    ]
    for argv, seed in cases_matrix:
        ours = run_new(candidate, argv, seed)
        theirs = run_new(oracle, argv, seed)
        if ours != theirs:
            raise SystemExit(
                f"new differs for {argv}:\n  direct: {ours[:3]} ({len(ours[3])} files)\n"
                f"  hirsel: {theirs[:3]} ({len(theirs[3])} files)\n"
                f"  direct files: {[p for p, _ in ours[3]]}\n"
                f"  hirsel files: {[p for p, _ in theirs[3]]}"
            )
    for argv in (["new", "app", "--place"], ["new", "/tmp/hirsel-unserved"], ["new", "../escape"]):
        ours = run_new(candidate, argv)
        if ours != (UNSERVED, b"", marker("new"), ()):
            raise SystemExit(f"expected unserved for {argv}, got {ours[:3]}")
    with tempfile.TemporaryDirectory() as home:
        cwd = Path(home) / "verify"
        cwd.mkdir()
        env = {"PATH": "/usr/bin:/bin", "HOME": home, "TMPDIR": home,
               "XDG_CACHE_HOME": home, "HIRSEL_OFFLINE": "1", "HIRSEL_NO_RESIDENT": "1"}
        for argv, name, sources in (
            (["new", "app"], "app", ["main.hirsel", "tests.hirsel"]),
            (["new", "libapp", "--lib"], "libapp", ["main.hirsel", "lib.hirsel", "tests.hirsel"]),
        ):
            r = subprocess.run([candidate, *argv], cwd=cwd, env=env, capture_output=True, timeout=60)
            assert r.returncode == 0, (argv, r.returncode, r.stderr)
            r = subprocess.run([candidate, "fmt", "--check", *sources], cwd=cwd / name, env=env, capture_output=True, timeout=60)
            assert r.returncode == 0, (name, r.returncode, r.stdout, r.stderr)
            r = subprocess.run([oracle, "check", name], cwd=cwd, env=env, capture_output=True, timeout=60)
            assert r.returncode == 0, (name, r.returncode, r.stdout, r.stderr)


def check(compiler, kit, work, oracle):
    """Require the Direct command line to answer every help and refusal case as `oracle` does."""
    candidate = layout(compiler, kit, work)
    rows = compare(candidate, oracle)
    failed = list(faults(rows))
    for (argv, data, tree), name, mine, actual in failed[:20]:
        print("argv", list(argv), f"stdin {len(data)} bytes", "tree" if tree else "", "\n  hirsel:", name or actual[:3],
              "\n  direct:", mine[:3], "" if mine[3] == (actual or mine)[3] else "\n  trees differ")
    if failed:
        raise SystemExit(f"command line differs on {len(failed)} of {len(rows)} cases")
    check_fmt_contracts(candidate, oracle)
    check_lock_inspect_contracts(candidate, oracle)
    check_new_contracts(candidate, oracle)
    starter = ensure_staged_hirsel().parent / "toolchain/libexec/hirsel/place-starter"
    place_starter_laws.check_all(starter, oracle, candidate)
    rejected = controls(rows)
    unserved = [name for _, name, _, _ in rows if name is not None]
    print(f"command line: {len(rows) - len(unserved)} of {len(rows)} cases match hirsel; "
          f"{len(unserved)} unserved over {len(set(unserved))} commands; {rejected} controls rejected")
