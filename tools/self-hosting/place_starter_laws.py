"""Contract, security, concurrency, and differential laws for the dedicated checked `new --place` starter.

Synthetic offline scratch projects only: zero live credentials, issuance, signing, or trust changes.
"""

import base64
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]

UNSERVED = 70
UNSERVED_MARKER = b"hirsel: direct cli does not serve new\n"


def _select_place_starter(args: list[str]) -> bool:
    if not args or args[0] != "new":
        return False
    place = False
    literal = False
    positionals = 0
    for word in args[1:]:
        if not literal and word == "--":
            literal = True
        elif not literal and word == "--place":
            if place:
                return False
            place = True
        elif not literal and word.startswith("-") and word != "-":
            return False
        else:
            positionals += 1
    return place and positionals == 1


def _b64url_decode(text: str) -> bytes:
    pad = "=" * ((4 - len(text) % 4) % 4)
    return base64.urlsafe_b64decode(text + pad)


def _snapshot(root: Path) -> tuple[tuple[str, str, bytes], ...]:
    items = []
    for path in sorted(root.rglob("*")):
        rel = str(path.relative_to(root))
        if path.is_symlink():
            items.append((rel, "symlink", os.readlink(path).encode()))
        elif path.is_file():
            items.append((rel, "file", path.read_bytes()))
    return tuple(items)


def _run(program: Path, argv: list[str], cwd: Path, home: Path, *, umask: int | None = None):
    env = {
        "PATH": "/usr/bin:/bin",
        "HOME": str(home),
        "TMPDIR": str(home),
        "XDG_CACHE_HOME": str(home),
        "HIRSEL_OFFLINE": "1",
        "HIRSEL_NO_RESIDENT": "1",
    }
    preexec = (lambda: os.umask(umask)) if umask is not None else None
    return subprocess.run(
        [str(program), *argv],
        cwd=cwd,
        env=env,
        capture_output=True,
        timeout=60,
        preexec_fn=preexec,
    )


def _count_seed_getrandom(program: Path, argv: list[str], cwd: Path, home: Path) -> tuple[int, int, bytes, bytes]:
    """Count 32-byte `host.random` seed draws (ignoring the 16-byte runtime SipHash startup seed)."""
    env = {
        "PATH": "/usr/bin:/bin",
        "HOME": str(home),
        "TMPDIR": str(home),
        "XDG_CACHE_HOME": str(home),
        "HIRSEL_OFFLINE": "1",
        "HIRSEL_NO_RESIDENT": "1",
    }
    trace = home / "strace.log"
    r = subprocess.run(
        ["strace", "-f", "-e", "trace=getrandom", "-o", str(trace), str(program), *argv],
        cwd=cwd,
        env=env,
        capture_output=True,
        timeout=60,
    )
    seed_draws = 0
    for line in trace.read_text(errors="replace").splitlines():
        m = re.search(r"getrandom\([^,]+,\s*(\d+),", line)
        if not m:
            continue
        size = int(m.group(1))
        if size == 16:
            continue
        seed_draws += 1
    return seed_draws, r.returncode, r.stdout, r.stderr


def _parse_and_verify_jwk(project: Path) -> tuple[dict, bytes, bytes]:
    jwk_path = project / ".dev-issuer.jwk"
    st = os.lstat(jwk_path)
    assert stat.S_ISREG(st.st_mode), f"expected regular file: {st.st_mode:o}"
    assert stat.S_IMODE(st.st_mode) == 0o600, f"expected mode 0600, got {stat.S_IMODE(st.st_mode):o}"
    raw = jwk_path.read_bytes()
    assert raw.endswith(b"\n"), raw
    doc = json.loads(raw)
    assert list(doc.keys()) == ["kty", "crv", "x", "d"], doc.keys()
    assert doc["kty"] == "OKP" and doc["crv"] == "Ed25519", doc
    pub = _b64url_decode(doc["x"])
    seed = _b64url_decode(doc["d"])
    assert len(pub) == 32 and len(seed) == 32, (len(pub), len(seed))
    derived = Ed25519PrivateKey.from_private_bytes(seed).public_key().public_bytes_raw()
    assert derived == pub, "Ed25519 public key x does not match seed d"
    auth = (project / "auth.hirsel").read_text()
    assert f'\\"x\\":\\"{doc["x"]}\\"' in auth, "auth.hirsel missing matching public key x"
    assert doc["d"] not in auth, "private seed leaked into auth.hirsel"
    return doc, pub, seed


def _assert_no_secret_leak(project: Path, home: Path, doc: dict, seed: bytes, out: bytes, err: bytes) -> None:
    needles = (doc["d"].encode(), seed, seed.hex().encode())
    for label, blob in (("stdout", out), ("stderr", err)):
        for needle in needles:
            assert needle not in blob, f"secret leaked into {label}"
    for path in sorted(project.rglob("*")):
        if not path.is_file() or path.name == ".dev-issuer.jwk":
            continue
        data = path.read_bytes()
        for needle in needles:
            assert needle not in data, f"secret leaked into generated file {path}"
    for path in sorted(home.rglob("*")):
        if path == project or project in path.parents or not path.is_file():
            continue
        data = path.read_bytes()
        for needle in needles:
            assert needle not in data, f"secret leaked into scratch/cache {path}"


def _normalize_place_tree(tree: tuple[tuple[str, str, bytes], ...]) -> tuple[tuple[str, str, bytes], ...]:
    out = []
    for rel, kind, data in tree:
        if rel.endswith(".dev-issuer.jwk"):
            doc = json.loads(data)
            assert list(doc.keys()) == ["kty", "crv", "x", "d"]
            assert doc["kty"] == "OKP" and doc["crv"] == "Ed25519"
            out.append((rel, kind, b'{"kty":"OKP","crv":"Ed25519","x":"<X>","d":"<D>"}\n'))
        elif rel.endswith("auth.hirsel"):
            norm = re.sub(rb'\\"x\\":\\"[A-Za-z0-9_-]{43}\\"', rb'\"x\":\"<X>\"', data)
            out.append((rel, kind, norm))
        else:
            out.append((rel, kind, data))
    return tuple(out)


def check_confinement_and_no_random_on_refusals(starter: Path) -> None:
    # 1. Static confinement: hirsel-cli-args never holds Random.
    manifest = (ROOT / "compiler/hirsel-cli-args/hirsel.hcfg").read_text()
    assert "Random" not in manifest, "hirsel-cli-args must never receive Random"

    # 2. Routing confinement: non-place and malformed shapes stay on main hirsel (no Random).
    for argv in (
        [], ["fmt", "."], ["check"], ["new"], ["new", "app"], ["new", "app", "--lib"],
        ["new", "--lib"], ["new", "--place"], ["new", "app", "--lib", "--place"],
        ["new", "--place", "--help"], ["new", "app", "--place", "--place"],
        ["new", "app", "--place", "--zz"], ["new", "--json", "app", "--place"],
        ["new", "a", "b", "--place"],
    ):
        assert not _select_place_starter(argv), f"must not route {argv} to place-starter"
    for argv in (
        ["new", "app", "--place"],
        ["new", "--place", "app"],
        ["new", "--place", "--", "app"],
        ["new", "github.com/sam/service", "--place"],
    ):
        assert _select_place_starter(argv), f"expected {argv} to route to place-starter"

    # 3. Kernel-level getrandom check via strace: zero draws on any refusal, exactly one 32-byte draw on success.
    assert shutil.which("strace"), "strace is required to verify non-consumption of randomness"
    refusal_cases = (
        (["new"], None),
        (["new", "app"], None),
        (["new", "app", "--lib"], None),
        (["new", "app", "--lib", "--place"], None),
        (["new", "--place"], None),
        (["new", "--place", "--help"], None),
        (["new", "app", "--place", "--zz"], None),
        (["new", "GitHub.com/sam/json", "--place"], None),
        (["new", "../escape", "--place"], None),
        (["new", "/tmp/hirsel-place-escape", "--place"], None),
        (["new", "taken", "--place"], {"taken": b"not a dir\n"}),
        (["new", "dup", "--place"], {"dup/hirsel.hcfg": b"// keep\n"}),
        (["new", "dup", "--place"], {"dup/tests.hirsel": b"// keep\n"}),
        (["new", "dup", "--place"], {"dup/.dev-issuer.jwk": b"keep existing bytes"}),
    )
    for argv, seed in refusal_cases:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            cwd = home / "work"
            cwd.mkdir()
            for rel, content in (seed or {}).items():
                p = cwd / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(content)
            before = _snapshot(cwd)
            draws, rc, _, _ = _count_seed_getrandom(starter, argv, cwd, home)
            assert rc != 0, (argv, rc)
            assert draws == 0, f"expected 0 host.random draws for refused {argv}, got {draws}"
            assert _snapshot(cwd) == before, f"partial writes left on refused {argv}"

    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        cwd = home / "work"
        cwd.mkdir()
        trace = home / "jwk-openat2.log"
        env = {
            "PATH": "/usr/bin:/bin",
            "HOME": str(home),
            "TMPDIR": str(home),
            "XDG_CACHE_HOME": str(home),
            "HIRSEL_OFFLINE": "1",
            "HIRSEL_NO_RESIDENT": "1",
        }
        r = subprocess.run(
            ["strace", "-f", "-e", "trace=getrandom,openat2,rename,renameat,renameat2,chmod,fchmod,fchmodat",
             "-o", str(trace), str(starter), "new", "fresh", "--place"],
            cwd=cwd,
            env=env,
            capture_output=True,
            timeout=60,
        )
        assert r.returncode == 0, (r.returncode, r.stderr)
        lines = trace.read_text(errors="replace").splitlines()
        draws = sum(1 for line in lines if (m := re.search(r"getrandom\([^,]+,\s*(\d+),", line)) and int(m.group(1)) != 16)
        assert draws == 1, f"expected exactly 1 host.random draw for valid new --place, got {draws}"
        jwk_opens = [line for line in lines if '".dev-issuer.jwk"' in line and "openat2(" in line]
        assert len(jwk_opens) == 1, f"expected single atomic openat2 for .dev-issuer.jwk, got {jwk_opens}"
        open_line = jwk_opens[0]
        for token in ("O_WRONLY", "O_CREAT", "O_EXCL", "0600", "RESOLVE_BENEATH", "RESOLVE_NO_SYMLINKS"):
            assert token in open_line, f"missing {token} in .dev-issuer.jwk openat2: {open_line}"
        jwk_muts = [line for line in lines if ".dev-issuer.jwk" in line and any(
            op in line for op in ("rename(", "renameat(", "renameat2(", "chmod(", "fchmod"))]
        assert not jwk_muts, f"unexpected rename/chmod on .dev-issuer.jwk: {jwk_muts}"


def check_keys_modes_collisions_and_races(starter: Path) -> None:
    # 1. Distinct matching Ed25519 key pairs, mode 0600 under both umask 000 and umask 022, zero secret leaks.
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        cwd = home / "work"
        cwd.mkdir()
        r1 = _run(starter, ["new", "proj_a", "--place"], cwd, home, umask=0o000)
        assert r1.returncode == 0, (r1.returncode, r1.stderr)
        doc1, pub1, seed1 = _parse_and_verify_jwk(cwd / "proj_a")
        _assert_no_secret_leak(cwd / "proj_a", home, doc1, seed1, r1.stdout, r1.stderr)

        r2 = _run(starter, ["new", "proj_b", "--place"], cwd, home, umask=0o022)
        assert r2.returncode == 0, (r2.returncode, r2.stderr)
        doc2, pub2, seed2 = _parse_and_verify_jwk(cwd / "proj_b")
        _assert_no_secret_leak(cwd / "proj_b", home, doc2, seed2, r2.stdout, r2.stderr)

        assert seed1 != seed2 and pub1 != pub2, "independent projects must get distinct key pairs"

    # 2. Symlink collisions (live and dangling) at .dev-issuer.jwk refuse without touching target.
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        cwd = home / "work"
        cwd.mkdir()
        sentinel = home / "sentinel.txt"
        sentinel.write_bytes(b"untouched sentinel\n")
        live = cwd / "live_link"
        live.mkdir()
        (live / ".dev-issuer.jwk").symlink_to(sentinel)
        before_live = _snapshot(cwd)
        r = _run(starter, ["new", "live_link", "--place"], cwd, home)
        assert r.returncode != 0, (r.returncode, r.stdout, r.stderr)
        assert sentinel.read_bytes() == b"untouched sentinel\n"
        assert _snapshot(cwd) == before_live

        dangling_target = home / "never_created.txt"
        dangling = cwd / "dangling_link"
        dangling.mkdir()
        (dangling / ".dev-issuer.jwk").symlink_to(dangling_target)
        before_dangling = _snapshot(cwd)
        r = _run(starter, ["new", "dangling_link", "--place"], cwd, home)
        assert r.returncode != 0, (r.returncode, r.stdout, r.stderr)
        assert not dangling_target.exists()
        assert _snapshot(cwd) == before_dangling

        # Symlink target directory and read-only target directory refuse without partial writes or secret residue.
        outside = home / "outside"
        outside.mkdir()
        (cwd / "alias_dir").symlink_to(outside)
        r = _run(starter, ["new", "alias_dir", "--place"], cwd, home)
        assert r.returncode != 0, (r.returncode, r.stdout, r.stderr)
        assert not any(outside.iterdir()), "symlink target directory must not be written into"

        ro_dir = cwd / "ro_dir"
        ro_dir.mkdir()
        ro_dir.chmod(0o500)
        try:
            r = _run(starter, ["new", "ro_dir", "--place"], cwd, home)
            assert r.returncode != 0, (r.returncode, r.stdout, r.stderr)
            assert not any(ro_dir.iterdir()), "read-only failure must leave no partial secret residue"
        finally:
            ro_dir.chmod(0o700)

    # 3. Competing concurrent creators in one empty directory: strictly one winner, valid 0600 key, matching auth.hirsel.
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        cwd = home / "work"
        race = cwd / "race"
        race.mkdir(parents=True)
        workers = 8

        def attempt(_idx):
            return _run(starter, ["new", "race", "--place"], cwd, home, umask=0o000)

        with ThreadPoolExecutor(max_workers=workers) as pool:
            results = list(pool.map(attempt, range(workers)))
        winners = [r for r in results if r.returncode == 0]
        assert len(winners) == 1, f"expected strictly 1 winner among {workers} concurrent creators, got {len(winners)}: {[r.returncode for r in results]}"
        doc, _, seed = _parse_and_verify_jwk(race)
        _assert_no_secret_leak(race, home, doc, seed, winners[0].stdout, winners[0].stderr)


def check_differential(starter: Path, oracle: Path | None, fmt_candidate: Path | None = None) -> None:
    def run_case(program: Path, argv: list[str], seed_files=None):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            cwd = home / "work"
            cwd.mkdir()
            for rel, content in (seed_files or {}).items():
                p = cwd / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(content)
            r = _run(program, argv, cwd, home)
            tree = _snapshot(cwd)
            return r.returncode, r.stdout, r.stderr, _normalize_place_tree(tree) if r.returncode == 0 else tree

    cases = [
        (["new", "placeapp", "--place"], None),
        (["new", "--place", "placeapp"], None),
        (["new", "github.com/sam/service", "--place"], None),
        (["new", "acme.dev/notes", "--place"], None),
        (["new", "z.dev/app", "--place"], None),
        (["new", ".", "--place"], {".git/HEAD": b"ref: refs/heads/main\n", "README.md": b"# Existing\n",
                                   ".gitignore": b"custom-ignore\n", "AGENTS.md": b"# Custom Agents\n"}),
        (["new", "./", "--place"], None),
        (["new", "nested/place", "--place"], None),
        *(
            (["new", bad, "--place"], None)
            for bad in (
                "GitHub.com/sam/json", "github..com/sam/json", "github.com/-sam/json",
                "github.com/sam/", "github.com/sam/../json", "github.com/sam/sub/json",
                "github.com/sam/json@1", "github.com/sam/json/", "1.2/foo",
            )
        ),
        (["new", "taken", "--place"], {"taken": b"not a dir\n"}),
        (["new", "dup", "--place"], {"dup/hirsel.hcfg": b"// keep\n"}),
        (["new", "dup", "--place"], {"dup/tests.hirsel": b"// keep\n"}),
        (["new", "dup", "--place"], {"dup/.dev-issuer.jwk": b"keep existing bytes"}),
        (["new", "dup", "--place"], {"dup/web/dist/index.html": b"keep"}),
    ]
    if oracle is not None:
        for argv, seed in cases:
            ours = run_case(starter, argv, seed)
            theirs = run_case(oracle, argv, seed)
            if ours != theirs:
                raise SystemExit(
                    f"new --place differs for {argv}:\n"
                    f"  starter: {ours[:3]} ({len(ours[3])} files)\n"
                    f"  oracle:  {theirs[:3]} ({len(theirs[3])} files)\n"
                    f"  starter files: {[p for p, _, _ in ours[3]]}\n"
                    f"  oracle files:  {[p for p, _, _ in theirs[3]]}"
                )
    for argv in (["new", "/tmp/hirsel-place-unserved", "--place"], ["new", "../escape", "--place"]):
        ours = run_case(starter, argv)
        assert ours == (UNSERVED, b"", UNSERVED_MARKER, ()), (argv, ours[:3])

    if fmt_candidate is not None:
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            cwd = home / "work"
            cwd.mkdir()
            r = _run(starter, ["new", "acme.dev/notes", "--place"], cwd, home)
            assert r.returncode == 0, (r.returncode, r.stderr)
            fmt_r = _run(
                fmt_candidate,
                ["fmt", "--check", "hirsel.hcfg", "app.hirsel", "main.hirsel", "auth.hirsel", "tests.hirsel"],
                cwd / "notes",
                home,
            )
            assert fmt_r.returncode == 0, (fmt_r.returncode, fmt_r.stdout, fmt_r.stderr)


def check_staged_entry() -> None:
    """Verify standalone native `hirsel` routes `new --place` to `place-starter`, refuses tampered binary, and passes fmt."""
    from tools.compiler_cycle.cache import UNAVAILABLE, staged_hirsel_dir

    staged = staged_hirsel_dir()
    hirsel = staged / "hirsel"
    starter_bin = staged / "toolchain/libexec/hirsel/place-starter"
    assert hirsel.is_file() and starter_bin.is_file(), f"missing staged binaries under {staged}"
    raw = starter_bin.read_bytes()
    clean_env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "LC_ALL": "C"}
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        cwd = home / "work"
        cwd.mkdir()
        # End-to-end standalone native `hirsel new --place` + `hirsel fmt --check`.
        r = subprocess.run([str(hirsel), "new", "acme.dev/notes", "--place"],
                           cwd=cwd, env=clean_env, capture_output=True, timeout=60)
        assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
        doc, _, seed = _parse_and_verify_jwk(cwd / "notes")
        _assert_no_secret_leak(cwd / "notes", home, doc, seed, r.stdout, r.stderr)
        fmt_r = subprocess.run(
            [str(hirsel), "fmt", "--check",
             "hirsel.hcfg", "app.hirsel", "main.hirsel", "auth.hirsel", "tests.hirsel"],
            cwd=cwd / "notes", env=clean_env, capture_output=True, timeout=60,
        )
        assert fmt_r.returncode == 0, (fmt_r.returncode, fmt_r.stdout, fmt_r.stderr)

        # Tampered or wrong-mode staged place-starter binary must be refused before exec.
        try:
            starter_bin.chmod(0o700)
            bad = subprocess.run([str(hirsel), "new", "tampered", "--place"],
                                 cwd=cwd, env=clean_env, capture_output=True, timeout=60)
            assert bad.returncode == UNAVAILABLE and b"image is invalid" in bad.stderr, bad
            starter_bin.chmod(0o600)
            starter_bin.write_bytes(raw[:-1] + bytes([raw[-1] ^ 1]))
            starter_bin.chmod(0o500)
            bad2 = subprocess.run([str(hirsel), "new", "tampered2", "--place"],
                                  cwd=cwd, env=clean_env, capture_output=True, timeout=60)
            assert bad2.returncode == UNAVAILABLE and b"image is invalid" in bad2.stderr, bad2
        finally:
            starter_bin.chmod(0o600)
            starter_bin.write_bytes(raw)
            starter_bin.chmod(0o500)


def check_all(starter: Path, oracle: Path | None = None, fmt_candidate: Path | None = None) -> None:
    check_confinement_and_no_random_on_refusals(starter)
    check_keys_modes_collisions_and_races(starter)
    check_differential(starter, oracle, fmt_candidate)
    print("place_starter_laws: confinement, zero-random refusals, Ed25519 keygen, 0600, symlinks, race, and differential passed")


if __name__ == "__main__":
    from tools.compiler_cycle.cache import stage_hirsel, staged_hirsel_dir

    stage_hirsel()
    staged = staged_hirsel_dir()
    oracle = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    check_all(staged / "toolchain/libexec/hirsel/place-starter", oracle, staged / "hirsel")
    check_staged_entry()
    print("place_starter_laws: standalone native hirsel integration and tamper refusal passed")
