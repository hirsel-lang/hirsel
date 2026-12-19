"""Native CLI laws for enclosing-workspace discovery (packages.md §3) and verified Published(Store)."""

import hashlib
from pathlib import Path
import shutil
import struct
import subprocess
import sys

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import cli_dev_loop


def _uleb(n: int) -> bytes:
    buf = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            b |= 0x80
        buf.append(b)
        if not n:
            return bytes(buf)


def _text(s: str) -> bytes:
    raw = s.encode("utf-8")
    return _uleb(len(raw)) + raw


def verify_enclosing_and_store(hirsel: Path, entry, project: Path, tmp: Path) -> None:
    # 1. A listed member directory discovers its enclosing workspace root + lock.
    st, out, err = entry(project / "app")("check", ".")
    assert st == 0 and out == b"accepted: 4 files, 7 checked definitions\n" and err == b"", (st, out, err)

    # 2. An unlisted package inside an enclosing workspace is refused even with its own lock.
    stray = project / "stray"
    cli_dev_loop.write(stray, {
        "hirsel.hcfg": (
            b'pkg_v1.Package(\n'
            b'    name: "local/stray",\n'
            b'    version: "1.0.0",\n'
            b'    min_hirsel: "0.6.0",\n'
            b'    charge: ChargeV1,\n'
            b'    sources: [("main.hirsel", "main")],\n'
            b'    dependencies: [],\n'
            b')\n'
        ),
        "hirsel.lock": (
            b"// hirsel.lock: written by hirsel; do not edit.\n"
            b"pkg_v1.Lock(\n"
            b"    packages: [\n"
            b'        ("local/stray@1", LockRow(\n'
            b"            kind: Member(\n"
            b'                version: "1.0.0",\n'
            b'                dir: ".",\n'
            b"            ),\n"
            b"            edges: [],\n"
            b"        )),\n"
            b"    ],\n"
            b")\n"
        ),
        "main.hirsel": b"pub fn x() -> u64 { 1 }\n",
    })
    st, out, err = entry(stray)("check", ".")
    assert st == 1 and out == b"" and b"does not list it as a member" in err, (st, out, err)
    shutil.rmtree(stray)

    # 3. Verified Published(locator: Store) capture via --package-store and $XDG_CACHE_HOME.
    ext_blob = (
        _uleb(7) + _uleb(0) + _uleb(6) + _uleb(0)
        + _text("fixture.test/ext") + _uleb(1) + _uleb(0) + _uleb(0) + _text("")
        + _text("charge-v1") + _uleb(50_000_000) + _uleb(67_108_864) + _uleb(4096) + _uleb(80_000_000)
        + _uleb(0)
        + _uleb(1) + _text("main.hirsel") + _uleb(1) + _text("ext")
        + _text("pub fn answer() -> u64 { 42u64 }\n")
        + _uleb(0) + _uleb(0)
    )
    ext_root = hashlib.sha256(
        struct.pack("<Q", 22) + b"hirsel.library-root.v1" + struct.pack("<Q", len(ext_blob)) + ext_blob
    ).hexdigest()
    store_ws = tmp / "store-ws"
    pkg_store = tmp / "pkg-store"
    store_entry = pkg_store / ext_root[:2] / ext_root[2:]
    store_entry.parent.mkdir(parents=True, exist_ok=True)
    store_entry.write_bytes(ext_blob)
    cli_dev_loop.write(store_ws, {
        "hirsel.hcfg": b'pkg_v1.Workspace(members: ["app"])\n',
        "app/hirsel.hcfg": (
            f'pkg_v1.Package(name: "fixture.test/app", version: "1.0.0", min_hirsel: "0.6.0", '
            f'charge: ChargeV1, sources: [("main.hirsel", "app")], dependencies: [("ext", '
            f'Published(package: "fixture.test/ext", major: 1, root: "sha256:{ext_root}", '
            f'locator: Store, authority: []))])\n'
        ).encode("utf-8"),
        "hirsel.lock": (
            f'// hirsel.lock: written by hirsel; do not edit.\n'
            f'pkg_v1.Lock(\n'
            f'    packages: [\n'
            f'        ("fixture.test/app@1", LockRow(\n'
            f'            kind: Member(\n'
            f'                version: "1.0.0",\n'
            f'                dir: "app",\n'
            f'            ),\n'
            f'            edges: ["fixture.test/ext@1"],\n'
            f'        )),\n'
            f'        ("fixture.test/ext@1", LockRow(\n'
            f'            kind: Published(\n'
            f'                version: "1.0.0",\n'
            f'                root: "sha256:{ext_root}",\n'
            f'                source: Store,\n'
            f'            ),\n'
            f'            edges: [],\n'
            f'        )),\n'
            f'    ],\n'
            f')\n'
        ).encode("utf-8"),
        "app/main.hirsel": b"pub fn run() -> u64 { ext.answer() }\n",
    })
    st, out, err = entry(store_ws)("check", "app", "--frozen", "--package-store", str(pkg_store))
    assert st == 0 and b"accepted:" in out and err == b"", (st, out, err)
    st, out, err = entry(store_ws / "app")("check", ".", "--package-store", str(pkg_store))
    assert st == 0 and b"accepted:" in out and err == b"", (st, out, err)
    # Default store resolution via $XDG_CACHE_HOME/hirsel/packages.
    xdg_base = tmp / "xdg-cache"
    xdg_entry = xdg_base / "hirsel/packages" / ext_root[:2] / ext_root[2:]
    xdg_entry.parent.mkdir(parents=True, exist_ok=True)
    xdg_entry.write_bytes(ext_blob)
    xdg_run = subprocess.run(
        [str(hirsel), "check", "app"],
        cwd=store_ws,
        env={"XDG_CACHE_HOME": str(xdg_base)},
        capture_output=True,
    )
    assert xdg_run.returncode == 0 and b"accepted:" in xdg_run.stdout and xdg_run.stderr == b"", xdg_run
    # No store env and no --package-store fails closed.
    no_env_run = subprocess.run([str(hirsel), "check", "app"], cwd=store_ws, env={}, capture_output=True)
    assert no_env_run.returncode == 1 and b"--package-store" in no_env_run.stderr, no_env_run
    # Damaged store entry fails closed on Root::of verification.
    bad_store = tmp / "bad-store"
    bad_entry = bad_store / ext_root[:2] / ext_root[2:]
    bad_entry.parent.mkdir(parents=True, exist_ok=True)
    bad_entry.write_bytes(ext_blob[:-1] + bytes([ext_blob[-1] ^ 1]))
    st, out, err = entry(store_ws)("check", "app", "--package-store", str(bad_store))
    assert st == 1 and b"root mismatch" in err, (st, out, err)
    # Missing store entry fails closed.
    empty_store = tmp / "empty-store"
    empty_store.mkdir()
    st, out, err = entry(store_ws)("check", "app", "--package-store", str(empty_store))
    assert st == 1 and b"missing package store entry" in err, (st, out, err)
