"""Offline minimum proof. Pass a development compiler and flags for preparation
and replay checks, or --joint for the private Direct publication entry.
"""
import fcntl
from hashlib import sha256
import json
import re
from pathlib import Path
import subprocess
import sys
import tempfile

import installer_download as install
from installer_catalog_fixture import TARGET, build_synthetic_authority, make_host_row, make_record, pub_bytes

UNITS = [
    ("cli_generation", "generation"), ("hirsel_install", "installer"),
    ("hirsel_install_download", "installer"), ("hirsel_install_provenance", "provenance"),
    ("hirsel_install_statements", "catalog"), ("hirsel_install_catalog", "catalog"),
    ("hirsel_install_worker", "worker"), ("cli_publish_minimum", "minimum"),
    ("minimum_profile", "worker"), ("minimum_profile_laws", "worker"),
    ("minimum_tagged_law", "main"), ("minimum_profile_entry", "main"),
]


def direct_units(repo):
    """The offline worker closure. Keep the sole staged signature first."""
    from tools.compiler_cycle.seed import package_units

    sources = repo / "tools/self-hosting"

    def read(stem):
        return (sources / (stem + ".hirsel")).read_bytes()

    catalog = read("hirsel_install_catalog")
    catalog = (catalog[:catalog.index(b"fn encode_plus(")]
               + catalog[catalog.index(b"fn extract_statement("):catalog.index(b"/// Fetch one catalog statement")]
               + catalog[catalog.index(b"fn open_relative_regular("):])
    worker = read("hirsel_install_worker")
    refusal = (repo / "core/net_client/release_download.hirsel").read_bytes().split(b"pub type Plan:", 1)[0]
    # Use the complete std modules, including the compiler-recognized codec
    # sources. The catalog belongs to its own package for codec derivation.
    std = {
        "arc", "arena", "base64", "bitset", "char", "codec", "codec_mismatch", "codec_sink",
        "codec_storage", "codec_walk", "crc64avro", "cursor", "dir", "file", "float", "format",
        "hex", "int", "io", "json", "json.budget", "json.glyphs", "json_scan", "json_schema",
        "key_sink", "list", "map", "order", "path", "path_pattern", "result", "set",
        "sha256", "string", "utf8",
    }
    files = package_units(repo / "core/std")
    assert std <= {module for _, module in files}
    return [
        ("worker", read("minimum_contract")),
        *(("core." + name, (repo / "core/core" / (name + ".hirsel")).read_bytes())
          for name in ("verify_hash", "verify_field", "verify_ed", "ed25519")),
        *(("std." + module, path.read_bytes()) for path, module in files if module in std),
        ("client.release_download", refusal),
        ("generation", read("cli_generation")),
        ("generation", read("cli_generation_platform")),
        ("installer", read("hirsel_install")),
        ("catalog.catalog", read("hirsel_install_statements")),
        ("catalog.catalog", catalog),
        ("worker", worker[worker.index(b"pub fn discover_tagged_compiler("):]),
        ("worker", read("minimum_profile")),
        ("minimum", read("cli_publish_minimum")),
        ("main", read("minimum_tagged_law")),
    ]


def fixture(work, cache=None):
    tag = "v0.6.0"
    home = work / "home"
    state = home / ".install"
    (state / "inventories").mkdir(parents=True)
    (work / "catalog/tags").mkdir(parents=True)
    auth = build_synthetic_authority(install.SHA, len(install.BODY), install.LAUNCHER_SHA)
    (work / "root.pub").write_bytes(pub_bytes(auth["root"]))
    (work / "catalog/keys.json").write_bytes(auth["keys_env"])
    row = make_host_row(tag, TARGET, install.SHA, len(install.BODY), install.LAUNCHER_SHA)
    raw, record = make_record(auth["rec_key"], tag, [row])
    (work / f"catalog/tags/{tag}.json").write_bytes(raw)
    owner = "12" * 16
    (state / "owner.json").write_text(json.dumps(dict(v=2, install_id=owner)))
    (state / f"lease-{install.SHA}").touch(mode=0o400)
    folder = home / "toolchains" / tag / TARGET / install.SHA
    folder.mkdir(parents=True)
    (folder / "install-receipt.json").write_text(json.dumps(dict(
        v=1, product="hirsel", install_id=owner, method="standalone",
        installed_by="hirsel toolchain", version=tag[1:], target=TARGET,
        archive_sha256=install.SHA, prefix="/work/home", path=dict(policy="no-modify", status="skipped"),
    )))
    image = folder / "hirsel"
    if cache is None:
        image.write_bytes(b"synthetic inventory image" * 4000)
    else:
        build_child(cache, image, record)
    digest = sha256(image.read_bytes()).hexdigest()
    rows = json.dumps([dict(path="hirsel", kind="file", executable=64, sha256=digest)]).encode()
    (state / "inventories" / f"{install.SHA}.json").write_bytes(rows)
    history = state / f"generation-{sha256(tag.encode()).hexdigest()}.json"
    history.write_text(json.dumps(dict(tag=tag, archive=install.SHA,
                                      inventory=sha256(rows).hexdigest(), record=record, compiler_leases=True)))
    changed = json.loads(history.read_text())
    changed["record"] = "ee" * 32
    (state / "changed").write_text(json.dumps(changed))
    return image


def build_child(cache, image, record):
    from cli_dev_loop import component
    from package_shell_laws import archive_units
    from tools.compiler_cycle.seed import package_units

    repo = install.ROOT
    reader = [("source." + name, path) for path, name in package_units(repo / "compiler/hirsel-source")]
    child = (install.SOURCES / "cli_publish_child.hirsel").read_bytes()
    marker = b"record:" + b"ab" * 32
    assert child.count(marker) == 1
    child = child.replace(marker, b"record:" + record.encode())
    names = "XDG_CONFIG_HOME,HIRSEL_NO_RESIDENT,HIRSEL_TOOLCHAIN,HIRSEL_COMPILER_SELECTED_BY"
    component(cache, "minimum-tagged-child", [*reader, *archive_units(repo), ("main", child)],
              ("--dir", ".", "--grant", f"Env={names}"), 8 << 20, image)


def proof_units(repo):
    import package_shell_laws as law

    worker = direct_units(repo)
    entry = repo / "tools/self-hosting/minimum_tagged_law.hirsel"
    assert worker[-1] == ("main", entry.read_bytes())
    worker.pop()
    for name, source in law.publication_units(repo):
        unit = (name, source.read_bytes() if isinstance(source, Path) else source)
        if unit not in worker:
            worker.append(unit)
    worker.append(law.publication_entry(repo, law.publication_standard(repo), entry))
    return worker


def traced_run(program, anchor, args, data, *, work_fd, child=False, cleanup=True):
    """Observe the lock and removal in syscall order without adding a child grant."""
    from tools.compiler_cycle.session import isolated_command

    trace = anchor.parent / "trace"
    trace.write_bytes(b"")
    before = set(anchor.iterdir())
    setup = "cd /work && " + {None: "", "work": "exec 3</work && ", "wrong": "exec 3</tmp && "}[work_fd]
    calls = "network,execve,execveat,flock,close,waitid,unlinkat"
    run = subprocess.run([
        *isolated_command(program)[:-2], "--dev", "/dev", "--proc", "/proc",
        "--ro-bind", "/usr/bin/dash", "/setup", "--ro-bind", "/usr/bin/strace", "/strace",
        "--bind", trace, "/trace", "--bind", anchor, "/work", "--", "/setup", "-c",
        setup + f'exec /strace -qq -f -e trace={calls} -o /trace /candidate "$@"', "proof", *args,
    ], env={}, input=data, capture_output=True)
    assert set(anchor.iterdir()) == before, run
    with (anchor / "home/.install" / f"lease-{install.SHA}").open("rb") as lease:
        fcntl.flock(lease, fcntl.LOCK_EX | fcntl.LOCK_NB)
    events = trace.read_text().splitlines()
    assert not any("AF_INET" in line or "connect(" in line for line in events), events
    assert sum("execve(" in line for line in events) == 1, events
    launched = [i for i, line in enumerate(events) if "execveat(" in line]
    assert len(launched) == int(child), (run, events)
    if cleanup:
        locks = [(i, m.groups()) for i, line in enumerate(events)
                 if (m := re.match(r"(\d+)\s+flock\((\d+), LOCK_SH\|LOCK_NB\)\s+= 0", line))]
        assert len(locks) == 1, (run, events)
        acquired, (pid, fd) = locks[0]
        parent = [(i, line) for i, line in enumerate(events)
                  if i > acquired and line.split()[0] == pid]
        released = next(i for i, line in parent if f"close({fd})" in line or f"flock({fd}," in line)
        removed = max(i for i, line in parent if "AT_REMOVEDIR" in line and line.endswith("= 0"))
        assert acquired < removed < released, events
        if child:
            waited = next(i for i, line in parent if "waitid(" in line and line.endswith("= 0"))
            assert acquired < launched[0] < waited < removed, events
    return run


def joint(cache, work):
    import package_shell_laws as law
    from tools.lib.atomic import atomic_write_bytes

    anchor = work / "scratch"
    image = fixture(anchor, cache)
    law.stage_proof(cache, work, proof_units(install.ROOT), publication=True)
    program = work / "proof"
    files = {path: data.replace(b"local/", b"fixture.test/") for path, data in law.FILES.items()}

    def run(rows, *flags, **kwargs):
        raw = law.capture(rows)
        args = ["--package", "app", sha256(raw).hexdigest(), *flags]
        return traced_run(program, anchor, args, raw, **kwargs)

    refused = run(files, work_fd=None, cleanup=False)
    assert refused.returncode == 103 and not refused.stdout, refused
    good = run(files, work_fd="work", child=True)
    assert good.returncode == 0 and not good.stderr and good.stdout.startswith(b"HIRSCLOS\x01\x06"), good
    bad = {**files, "lib/lib.hirsel": files["lib/lib.hirsel"].replace(b"n: 41", b"n: 42")}
    failed = run(bad, "--all", work_fd="work", child=True)
    assert (failed.returncode, failed.stdout, failed.stderr) == (
        2, b"", b"publish: lib/hirsel.hcfg: cannot prove min_hirsel 0.6.0 for fixture.test/math@1: "
        b"check under v0.6.0 exited 2\ninvalid closure\n"), failed

    denied = (2, b"", b"publish: app/hirsel.hcfg: cannot prove min_hirsel 0.6.0 for fixture.test/app@1: "
              b"run tagged check: denied\n")
    wrong = run(files, work_fd="wrong")
    assert (wrong.returncode, wrong.stdout, wrong.stderr) == denied, wrong

    # Same path and size, still executable, but no longer the admitted digest.
    original = image.read_bytes()
    atomic_write_bytes(image, original[:-1] + bytes([original[-1] ^ 1]), mode=0o500)
    refused = run(files, work_fd="work")
    assert (refused.returncode, refused.stdout, refused.stderr) == denied, refused
    print("leased publication checked child success, failure, cleanup, missing work fd and changed image")


def exercise(driver, root):
    image = fixture(root / "work")
    exe = install.build(driver, root, UNITS, 'Dir(".")', client=install.ROOT / "core/net_client")
    original = image.read_bytes()
    work = root / "work"
    for mode in ["bound", "error", "version", "substituted", "stale"]:
        if mode == "substituted":
            image.write_bytes(b"!" + image.read_bytes()[1:])
        else:
            image.write_bytes(original)
        result = traced_run(exe, work, [mode], b"", work_fd=None, cleanup=mode != "version")
        assert (result.returncode, result.stdout, result.stderr) == (0, b"", b""), result
    print("minimum preparation verified lease lifetime, exact profile, stale record and substituted image refusals")
    replay_laws(driver, root)


def replay_laws(driver, root):
    expired = """fn expired(e: Exec, take tagged: TaggedCompiler, parent: Dir, platform: generation.Platform) waits {
    finish_tagged(take tagged)
    let _ = check_minimum(e, take tagged, parent, (0, 6, 0), b"proof", platform, b"/work/home")
}
"""
    reuse = """fn reused(e: Exec, take tagged: TaggedCompiler, parent: Dir, platform: generation.Platform) waits {
    let _ = check_minimum(e, take tagged, parent, (0, 6, 0), b"proof", platform, b"/work/home")
    let _ = check_minimum(e, take tagged, parent, (0, 6, 0), b"proof", platform, b"/work/home")
}
"""
    replay = """fn replay(e: Exec, take prepared: Minimum) waits {
    let _ = run_minimum(e, take prepared)
    let _ = run_minimum(e, take prepared)
}
"""
    for arg, bad in [("tagged", expired), ("tagged", reuse), ("prepared", replay)]:
        (root / "consumer/minimum_profile_laws.hirsel").write_text(
            (install.SOURCES / "minimum_profile_laws.hirsel").read_text() + bad)
        cli, flags = driver
        r = subprocess.run([cli, "build", root / "consumer", *flags, "-o", root / "replay"], capture_output=True)
        assert r.returncode and f"`{arg}`".encode() in r.stderr and b"moved" in r.stderr, r.stderr[:800]
    print("lease and prepared row replay rejected by ownership checking")


if __name__ == "__main__":
    sys.path[:0] = [str(install.ROOT), str(install.SOURCES)]
    with tempfile.TemporaryDirectory() as tmp:
        if sys.argv[1:] == ["--joint"]:
            from tools.compiler_cycle.cache import NativeBuildCache
            with NativeBuildCache.open() as cache:
                joint(cache, Path(tmp))
        else:
            exercise((sys.argv[1], sys.argv[2:]), Path(tmp))
