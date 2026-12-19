"""Test-suite and directory-grant cases for Direct package laws."""

from pathlib import Path
import subprocess
import tempfile

from package_capture import capture
from tools.compiler_cycle.session import isolated_command


def ordered_key_case(execute, files, standard):
    # Use the pinned std through its dependency alias. A local namesake must
    # never be selected as the maker for the generic key_of marker.
    entry = br'''fn key_u64() -> u64 { 99 }
fn emit[K](mut data: Bytes, k: toolkit.codec.Key[K], x: K) {
    toolkit.codec.encode_key(k, mut data, x)
}
pub fn run() -> Result[(), Exit] {
    let word: toolkit.codec.Key[u64] = toolkit.codec.key_of()
    let unit: toolkit.codec.Key[()] = toolkit.codec.key_of()
    let text: toolkit.codec.Key[String] = toolkit.codec.key_of()
    let mut data: Bytes = list.new()
    emit(mut data, unit, ())
    emit(mut data, word, 0x0102030405060708u64)
    assert(data == b"\x01\x02\x03\x04\x05\x06\x07\x08")
    let Ok(value) = toolkit.codec.decode_key(word, data) else { return Error(Exit(status: 1)) }
    assert(value == 0x0102030405060708u64)
    emit(mut data, text, "z")
    assert(data == b"\x01\x02\x03\x04\x05\x06\x07\x08z\x00\x00")
    Error(Exit(status: 42))
}
'''
    execute("ordered key makers", capture({**files, "app/entry.hirsel": entry}), 42, standard)


def suite_cases(request, files_base):
    files = dict(files_base)
    files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(
        b"    program:", b'    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [Stdout], runs: [])),\n    program:')
    files["app/tests/laws.hirsel"] = b'''@test
fn pass(out: Stdout) waits { let _ = stdout.write(out, "pass\\n") }
@test
fn fault() {
    assert(answer.code(same.make()) == 0u8)
}
@test
fn returned() -> Result[(), Exit] { Error(Exit(status: 0)) }
@test
fn omitted() { fail("not selected") }
'''
    fault, passed, returned, omitted = ("local/app@1/laws/" + n for n in ("fault", "pass", "returned", "omitted"))
    exact = ("--exact", fault, "--exact", passed, "--exact", returned)

    def build(flags, **kw):
        return request("tests", capture(files), mode="test", flags=flags, **kw)["body"]

    def listing(*flags, **kw):
        return build(("--list", *flags), **kw)

    def run(image, args, status, stdout=b"", stderr=b""):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "tests"
            path.write_bytes(image)
            path.chmod(0o500)
            p = subprocess.run([*isolated_command(path), *args], input=b"", capture_output=True)
            assert (p.returncode, p.stdout, p.stderr) == (status, stdout, stderr), p

    def observe(image, number):
        run(image, [fault], 101, stderr=(
            f'Fail("assert") at app/tests/laws.hirsel:5:5: differ: {number} vs 0\n').encode())
        run(image, [returned], 1)
        run(image, [passed], 0, stdout=b"pass\n")

    assert listing("--exact", passed, "--exact", passed) == (passed + "\n").encode()
    for filters in [("--filter", "absent"), ("--filter", "/pass", "--filter", "absent")]:
        listing(*filters, status=2, refuse=b'--filter "absent" matches no test of local/app@1\n')
    listing("--exact", fault, "--filter", "/pass", status=2,
            refuse=b'--filter "/pass" matches no test of local/app@1\n')
    listing("--exact", "local/app@1/main/main", status=2,
            refuse=b'--exact "local/app@1/main/main": that definition exists but is not a test')
    listing("--filter", "absent", pin="0" * 64, refuse=b"capture digest mismatch")
    first = build(exact)
    observe(first, 41)
    assert build(exact) == first
    for args in ([], [passed, fault], [omitted], [passed[:-1]], [passed + "x"]):
        run(first, args, 64)
    run(build(("--filter", "/pass")), [], 0, stdout=b"pass\n")
    filtered = build(("--filter", "/fault", "--filter", "/returned"))
    run(filtered, [passed], 64)
    run(filtered, [returned], 1)
    build(("--filter", "absent"), refuse=b"matches no test")
    build(exact + ("--exact", "local/math@1/math/make"), refuse=b"not a test")
    build(exact + ("--exact", fault), refuse=b"duplicate")
    build(("--exact", passed, "--exact", fault), refuse=b"selection differs from listing")
    files["lib/lib.hirsel"] += b"@test\nfn foreign_test() {}\n"
    listing("--exact", "local/math@1/math/foreign_test", status=2, refuse=b"belongs to local/math@1")
    build(exact + ("--exact", "local/math@1/math/foreign_test"), refuse=b"belongs to local/math@1")
    files["lib/lib.hirsel"] = files_base["lib/lib.hirsel"]
    config = files["app/hirsel.hcfg"]
    files["app/hirsel.hcfg"] = config.replace(b"grants: [Stdout]", b"grants: []")
    build(exact, refuse=b"test parameters exceed declared test stream grants")
    files["app/hirsel.hcfg"] = config
    files["lib/lib.hirsel"] = files_base["lib/lib.hirsel"].replace(b"41", b"42")
    edited = build(exact)
    assert first != edited
    observe(edited, 42)
    files["lib/lib.hirsel"] = files_base["lib/lib.hirsel"].replace(b"41", b"false")
    mismatch = b"lib/lib.hirsel:2:37-42: LANG-11 expected `u8`, found `bool`"
    diagnostic = listing("--filter", "/pass", refuse=mismatch)
    assert listing("--filter", "absent", refuse=mismatch) == diagnostic
    assert listing("--exact", "local/app@1/laws/absent", refuse=mismatch) == diagnostic
    build(exact, refuse=b"lib/lib.hirsel:2:37-42: LANG-11 expected `u8`, found `bool`")
    files["lib/lib.hirsel"] = files_base["lib/lib.hirsel"]
    listing("--filter", "absent", status=2, refuse=b'--filter "absent" matches no test of local/app@1\n')
    assert build(exact) == first
    files["app/tests/laws.hirsel"] = b""
    assert listing() == b""
    build((), refuse=b"no test selected")
    # ReadOnlyDir in tests.grants and --fixture NAME contract.
    ro_files = dict(files_base)
    ro_files["app/hirsel.hcfg"] = files_base["app/hirsel.hcfg"].replace(
        b"    program:", b'    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [ReadOnlyDir(".")], runs: [])),\n    program:')
    ro_files["app/tests/laws.hirsel"] = b"@test\nfn pure() {}\n@test\nfn needs_dir(d: Dir) {}\n"
    pure_name, needs_dir_name = "local/app@1/laws/pure", "local/app@1/laws/needs_dir"
    assert request("ro test list", capture(ro_files), mode="test", flags=("--list",))["body"] == (
        f"{needs_dir_name}\n{pure_name}\n").encode()
    run(request("ro pure test emit", capture(ro_files), mode="test", flags=("--exact", pure_name))["body"], [], 0)
    request("ro dir test emit fails closed", capture(ro_files), mode="test", flags=("--exact", needs_dir_name),
            status=70, refuse=b"unsupported test entry capability")

    fx_files = dict(files_base)
    fx_files["app/hirsel.hcfg"] = files_base["app/hirsel.hcfg"].replace(
        b"    program:", b'    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [Tasks], runs: [])),\n    program:')
    fx_files["app/tests/laws.hirsel"] = (
        b"@test\nfn pure() {}\n"
        b"@test\nfn pinned(wasm_laws: Dir, extra_dir: Dir, t: Tasks) { let _ = wasm_laws; let _ = extra_dir; let _ = t }\n")
    pinned_name = "local/app@1/laws/pinned"
    request("fixture missing refused", capture(fx_files), mode="test", flags=("--list",),
            refuse=b"test parameters exceed declared test stream grants")
    fx_flags = ("--fixture", "wasm_laws", "--fixture", "extra_dir")
    assert request("fixture list", capture(fx_files), mode="test", flags=("--list", *fx_flags))["body"] == (
        f"{pinned_name}\n{pure_name}\n").encode()
    run(request("fixture pure exact", capture(fx_files), mode="test", flags=("--exact", pure_name, *fx_flags))["body"], [], 0)
    request("fixture unused refused", capture(fx_files), mode="test", flags=("--list", *fx_flags, "--fixture", "unused"),
            refuse=b"unused test fixture")
    request("fixture duplicate refused", capture(fx_files), mode="test",
            flags=("--list", "--fixture", "wasm_laws", "--fixture", "wasm_laws"), status=64, refuse=b"duplicate --fixture")
    for bad_name in (".", "..", "a/b", "../x"):
        request("fixture bad name " + bad_name, capture(fx_files), mode="test",
                flags=("--list", "--fixture", bad_name), status=64, refuse=b"invalid --fixture name")
    sneaky = {**fx_files, "app/tests/laws.hirsel": fx_files["app/tests/laws.hirsel"] + b"@test\nfn sneaky() { let opt: Option[Dir] = None; if let Some(d) = opt { let _ = d } }\n"}
    request("fixture does not widen non-matching test", capture(sneaky), mode="test", flags=("--list", *fx_flags),
            refuse=b"member capability unsupported")
    dep_dir = {**fx_files, "lib/lib.hirsel": files_base["lib/lib.hirsel"] + b"\npub fn dep_dir(d: Dir) {}\n"}
    request("fixture does not widen dependency", capture(dep_dir), mode="test", flags=("--list", *fx_flags),
            refuse=b"member capability unsupported")
    # Test emission admits Path dependency authority ceilings and still refuses violations and narrower edges.
    auth_test = dict(files_base)
    auth_test["app/hirsel.hcfg"] = files_base["app/hirsel.hcfg"].replace(
        b"authority: []", b"authority: [Stdout]").replace(
        b"    program:", b'    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [Stdout], runs: [])),\n    program:')
    auth_test["lib/lib.hirsel"] = files_base["lib/lib.hirsel"] + b'\npub fn say(o: Stdout) waits { let _ = stdout.write(o, "ok\\n") }\n'
    auth_test["app/tests/laws.hirsel"] = b"@test\nfn calls_dep(o: Stdout) waits { answer.say(o) }\n"
    calls_dep = "local/app@1/laws/calls_dep"
    run(request("test emit authorized path dep", capture(auth_test), mode="test", flags=("--exact", calls_dep))["body"],
        [], 0, stdout=b"ok\n")
    request("test emit narrower second edge refused", capture({
        **auth_test,
        "app/hirsel.hcfg": files_base["app/hirsel.hcfg"].replace(
            b"authority: []", b"authority: [Stdout]", 1).replace(
            b"    program:", b'    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [Stdout], runs: [])),\n    program:'),
    }), mode="test", flags=("--exact", calls_dep), refuse=b"member capability unsupported")
    request("test emit path dep exceeds authority refused", capture({
        **auth_test,
        "lib/lib.hirsel": auth_test["lib/lib.hirsel"] + b"\npub fn bad_in(i: Stdin) {}\n",
    }), mode="test", flags=("--exact", calls_dep), refuse=b"member capability unsupported")


def dir_build_cases(request, files_base):
    config = "app/hirsel.hcfg"
    probe = (
        b"pub fn run(root: Dir) -> Result[(), Exit] waits {\n"
        b'    match host.open(root, "note.txt", Write) {\n'
        b"        Ok(mut f) => {\n"
        b'            let _ = host.write(mut f, b"ok")\n'
        b"            drop(take f)\n"
        b"            Error(Exit(status: 41))\n"
        b"        },\n"
        b"        Error(_) => Error(Exit(status: 42)),\n"
        b"    }\n"
        b"}\n"
    )

    def make(grants):
        return capture({
            **files_base,
            config: files_base[config].replace(b"grants: Some([])", b"grants: Some([" + grants + b"])"),
            "app/entry.hirsel": probe,
        })

    def run_in(image, workdir):
        path = workdir / "program"
        if path.exists():
            path.unlink()
        path.write_bytes(image)
        path.chmod(0o500)
        return subprocess.run([
            "bwrap", "--unshare-all", "--clearenv", "--die-with-parent", "--new-session",
            "--bind", str(workdir), "/work", "--chdir", "/work",
            "--setenv", "HOME", "/work", "--setenv", "TMPDIR", "/work", "--setenv", "LC_ALL", "C",
            "--ro-bind", "/usr/lib", "/usr/lib", "--ro-bind", "/lib", "/lib",
            "--ro-bind", "/lib64", "/lib64", "--ro-bind", "/etc/ld.so.cache", "/etc/ld.so.cache",
            "--ro-bind", str(path), "/candidate", "--", "/candidate",
        ], capture_output=True)

    rw = request("standalone selected dir build", make(b'Dir(".")'))["body"]
    ro = request("standalone selected readonly dir build", make(b'ReadOnlyDir(".")'))["body"]
    sub = request("standalone selected sub dir build", make(b'Dir("sub")'))["body"]
    assert rw != ro and rw != sub
    with tempfile.TemporaryDirectory() as tmp:
        w = Path(tmp)
        r_rw = run_in(rw, w)
        assert r_rw.returncode == 41 and (w / "note.txt").read_bytes() == b"ok", r_rw
        (w / "note.txt").unlink()
        r_ro = run_in(ro, w)
        assert r_ro.returncode == 42 and not (w / "note.txt").exists(), r_ro
        r_missing = run_in(sub, w)
        assert r_missing.returncode == 103, r_missing
        (w / "sub").mkdir()
        r_sub = run_in(sub, w)
        assert r_sub.returncode == 41 and (w / "sub/note.txt").read_bytes() == b"ok", r_sub
    request("standalone malformed dir refused", make(b'Dir("")'), refuse=b"invalid directory grant")
    request("standalone malformed readonly dir refused", make(b'ReadOnlyDir("")'), refuse=b"invalid directory grant")
    request("standalone malformed installed dir refused", make(b'InstalledDir("/abs")'), refuse=b"invalid directory grant")
    request("standalone duplicate dir refused", make(b'Dir("."), Dir(".")'), refuse=b"duplicate directory grant")
    request("standalone conflated dir + readonly refused", make(b'Dir("."), ReadOnlyDir(".")'),
            refuse=b"duplicate directory grant")
    request("standalone conflated dir + installed refused", make(b'Dir("."), InstalledDir(".")'),
            refuse=b"duplicate directory grant")
    request("standalone undeclared dir param refused", capture({**files_base, "app/entry.hirsel": probe}),
            refuse=b"do not match declared stream grants")

    # Standalone Dir(".") + InstalledDir("std@1") keeps the installed root distinct from cwd,
    # opens it read-only, and refuses missing/symlinked installed paths before main (status 103).
    inst_probe = (
        b"pub fn run(work: Dir, tools: Dir) -> Result[(), Exit] waits {\n"
        b'    let Ok(mut f) = host.open(tools, "hello.txt", Read) else { return Error(Exit(status: 50)) }\n'
        b"    let mut buf: Bytes = list.with_capacity(16)\n"
        b"    let Ok(n) = host.read(mut f, mut buf) else { return Error(Exit(status: 51)) }\n"
        b"    drop(take f)\n"
        b'    if list.slice(buf, 0, n) != b"hi" { return Error(Exit(status: 52)) }\n'
        b'    let Error(_) = host.open(tools, "deny.txt", Write) else { return Error(Exit(status: 53)) }\n'
        b'    let Ok(mut w) = host.open(work, "note.txt", Write) else { return Error(Exit(status: 54)) }\n'
        b'    let _ = host.write(mut w, b"ok")\n'
        b"    drop(take w)\n"
        b"    Error(Exit(status: 41))\n"
        b"}\n"
    )
    inst_img = request("standalone dir + installed dir build", capture({
        **files_base,
        config: files_base[config].replace(b"grants: Some([])", b'grants: Some([Dir("."), InstalledDir("std@1")])'),
        "app/entry.hirsel": inst_probe,
    }))["body"]

    def run_installed(image, instdir, workdir):
        exe = instdir / "program"
        if exe.exists():
            exe.unlink()
        exe.write_bytes(image)
        exe.chmod(0o500)
        return subprocess.run([
            "bwrap", "--unshare-all", "--clearenv", "--die-with-parent", "--new-session",
            "--proc", "/proc",
            "--bind", str(instdir), "/install", "--bind", str(workdir), "/work", "--chdir", "/work",
            "--setenv", "HOME", "/work", "--setenv", "TMPDIR", "/work", "--setenv", "LC_ALL", "C",
            "--ro-bind", "/usr/lib", "/usr/lib", "--ro-bind", "/lib", "/lib",
            "--ro-bind", "/lib64", "/lib64", "--ro-bind", "/etc/ld.so.cache", "/etc/ld.so.cache",
            "--", "/install/program",
        ], capture_output=True)

    with tempfile.TemporaryDirectory() as tmp:
        base_dir = Path(tmp)
        inst = base_dir / "install"
        work = base_dir / "work"
        inst.mkdir()
        work.mkdir()
        r_miss = run_installed(inst_img, inst, work)
        assert r_miss.returncode == 103 and b"not started: installed directory grant `std@1`" in r_miss.stderr, r_miss
        outside = base_dir / "outside"
        outside.mkdir()
        (outside / "hello.txt").write_bytes(b"hi")
        (inst / "std@1").symlink_to(outside)
        r_sym = run_installed(inst_img, inst, work)
        assert r_sym.returncode == 103 and b"leaves the installation through a symbolic link" in r_sym.stderr, r_sym
        (inst / "std@1").unlink()
        (inst / "std@1").mkdir()
        (inst / "std@1" / "hello.txt").write_bytes(b"hi")
        r_ok = run_installed(inst_img, inst, work)
        assert r_ok.returncode == 41 and (work / "note.txt").read_bytes() == b"ok", r_ok
        assert not (inst / "std@1" / "deny.txt").exists()


def prog3_error_and_default_entry_cases(request, files_base):
    config = "app/hirsel.hcfg"

    def run_bin(image, close_stdout=False):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "prog"
            exe.write_bytes(image)
            exe.chmod(0o500)
            if close_stdout:
                p = subprocess.run(
                    ["sh", "-c", f'exec "{exe}" 1>&-'],
                    input=b"", capture_output=True,
                )
            else:
                p = subprocess.run(isolated_command(exe), input=b"", capture_output=True)
            return p.returncode, p.stdout, p.stderr

    # PROG-3: Result[(), WriteError] succeeds with stdout bytes and fails on closed stdout
    # with exact `error: WriteError(written: 0, error: Closed)\n` and status 1.
    hello_files = {
        **files_base,
        config: files_base[config].replace(b"grants: Some([])", b"grants: Some([Stdout])"),
        "app/entry.hirsel": (
            b'pub fn run(out: Stdout) -> Result[(), WriteError] waits {\n'
            b'    stdout.write(out, "Hello, Hirsel!\\n")\n'
            b'}\n'
        ),
    }
    hello_img = request("prog3 write_error build", capture(hello_files))["body"]
    assert run_bin(hello_img) == (0, b"Hello, Hirsel!\n", b"")
    rc, out, err = run_bin(hello_img, close_stdout=True)
    assert (rc, out, err) == (1, b"", b"error: WriteError(written: 0, error: Closed)\n"), (rc, out, err)

    # PROG-3: custom error sum with labelled/nested/quoted fields formats as Hirsel source text.
    custom_src = (
        b"type ServeError = Configuration | Bind(port: u16)\n"
        b"type AppError = Serve(ServeError) | Config(file: String, line: u32)\n"
        b'pub fn run() -> Result[(), AppError] { Error(Config(file: "app \\"a\\".conf", line: 3)) }\n'
    )
    custom_img = request("prog3 custom error config", capture({**files_base, "app/entry.hirsel": custom_src}))["body"]
    assert run_bin(custom_img) == (1, b"", b'error: Config(file: "app \\"a\\".conf", line: 3)\n')
    serve_img = request("prog3 custom error serve", capture({
        **files_base,
        "app/entry.hirsel": custom_src.replace(
            b'Error(Config(file: "app \\"a\\".conf", line: 3))', b"Error(Serve(Configuration))",
        ),
    }))["body"]
    assert run_bin(serve_img) == (1, b"", b"error: Serve(Configuration)\n")

    # PROG-3: invalid return type refused, and omitted `program:` runs `main.main` with empty grants.
    request("prog3 bad return", capture({
        **files_base, "app/entry.hirsel": b"pub fn run() -> u8 { 0u8 }\n",
    }), mode="check", refuse=b"Result[(), E]")
    omitted_cfg = b"\n".join(
        line for line in files_base[config].splitlines() if b"program:" not in line
    ) + b"\n"
    omitted_img = request("omitted program default main", capture({**files_base, config: omitted_cfg}))["body"]
    assert run_bin(omitted_img) == (38, b"", b"")
    request("omitted program ungranted stream refused", capture({
        **files_base,
        config: omitted_cfg,
        "app/main.hirsel": b'pub fn main(out: Stdout) -> Result[(), WriteError] waits { stdout.write(out, "x") }\n',
    }), mode="check", refuse=b"do not match declared stream grants")



