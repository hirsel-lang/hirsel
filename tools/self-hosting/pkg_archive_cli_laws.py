"""Focused native CLI laws for prepare-closure, vendor export|import, and assets export."""

import base64
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
from tools.compiler_cycle.cache import ensure_staged_hirsel, staged_hirsel

HIRSEL = staged_hirsel()

HPKG_MAGIC = b"HIRSCLOS"
HPKG_VERSION = 1
KIND_LIBRARY = 6
KIND_LOCK = 11
KIND_DOCS = 12


def _uleb(n: int) -> bytes:
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def _text(s: str) -> bytes:
    raw = s.encode("utf-8")
    return _uleb(len(raw)) + raw


def _bytes(raw: bytes) -> bytes:
    return _uleb(len(raw)) + raw


def _zstd_raw_frame(data: bytes) -> bytes:
    n = len(data)
    out = bytearray([0x28, 0xB5, 0x2F, 0xFD, 0x80, 0x38])
    out += n.to_bytes(4, "little")
    if n == 0:
        out += bytes([1, 0, 0])
        return bytes(out)
    block_max = 131072
    at = 0
    while at < n:
        take = min(block_max, n - at)
        last = 1 if at + take == n else 0
        hdr = (take << 3) | last
        out += bytes([hdr & 0xFF, (hdr >> 8) & 0xFF, (hdr >> 16) & 0xFF])
        out += data[at : at + take]
        at += take
    return bytes(out)


def _domain_hash(domain: bytes, data: bytes) -> bytes:
    h = hashlib.sha256()
    h.update(len(domain).to_bytes(8, "little"))
    h.update(domain)
    h.update(len(data).to_bytes(8, "little"))
    h.update(data)
    return h.digest()


def _library_root(content: bytes) -> bytes:
    return _domain_hash(b"hirsel.library-root.v1", content)


def _docs_digest(docs_json: bytes) -> bytes:
    return _domain_hash(b"hirsel.package-docs.v1", docs_json)


def _encode_content_v7(
    name: str,
    major: int,
    minor: int,
    patch: int,
    files: list[tuple[str, list[str], bytes]],
    *,
    min_hirsel: tuple[int, int, int] = (0, 6, 0),
    bindings: list[tuple[str, str, int, bytes | None]] | None = None,
    assets: list[tuple[str, bytes]] | None = None,
) -> tuple[bytes, bytes]:
    """Encode canonical v7 PackageContent (matching ContentInventory::encode) and return (raw_bytes, root_digest)."""
    out = bytearray()
    out += _uleb(7)
    out += _uleb(min_hirsel[0]) + _uleb(min_hirsel[1]) + _uleb(min_hirsel[2])
    out += _text(name)
    out += _uleb(major)
    out += _uleb(minor)
    out += _uleb(patch)
    out += _text("")  # pre
    out += _text("charge-v1")
    out += _uleb(16777216) + _uleb(67108864) + _uleb(4096) + _uleb(33554432)
    b_list = sorted(bindings or [], key=lambda x: x[0])
    out += _uleb(len(b_list))
    for alias, bname, bmaj, broot in b_list:
        out += _text(alias)
        out += _text(bname)
        out += _uleb(bmaj)
        if broot is None:
            out += _uleb(0)
        else:
            out += _uleb(1)
            out += broot
    f_list = sorted(files, key=lambda x: x[0])
    out += _uleb(len(f_list))
    for fpath, fmod, fbody in f_list:
        out += _text(fpath)
        out += _uleb(len(fmod))
        for seg in fmod:
            out += _text(seg)
        out += _bytes(fbody)
    out += _uleb(0)  # no foreign
    a_list = sorted(assets or [], key=lambda x: x[0])
    out += _uleb(len(a_list))
    for apath, abody in a_list:
        out += _text(apath)
        out += _bytes(abody)
    raw = bytes(out)
    return raw, _library_root(raw)


def _encode_library_archive(
    head_root: bytes,
    entries: list[tuple[bytes, bytes]],
    *,
    docs_payload: bytes | None = None,
) -> bytes:
    """Encode a HIRSCLOS KIND_LIBRARY archive with sorted library entries + optional DOCS."""
    sorted_entries = sorted(entries, key=lambda x: x[0])
    out = bytearray()
    out += HPKG_MAGIC
    out.append(HPKG_VERSION)
    out.append(KIND_LIBRARY)
    out += head_root
    count = len(sorted_entries) + (1 if docs_payload is not None else 0)
    out += _uleb(count)
    for root, raw in sorted_entries:
        frame = _zstd_raw_frame(raw)
        out.append(KIND_LIBRARY)
        out += root
        out += _bytes(frame)
    if docs_payload is not None:
        out.append(KIND_DOCS)
        out += _docs_digest(docs_payload)
        out += _bytes(docs_payload)
    return bytes(out)


def _hirsel(args: list[str], cwd: Path) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run([str(HIRSEL), *args], cwd=cwd, capture_output=True, timeout=30)


def check_prepare_closure() -> None:
    leaf_raw, leaf_root = _encode_content_v7(
        "acme/leaf",
        1,
        0,
        0,
        [("src/lib.hirsel", ["leaf"], b"pub fn one() -> u64 { 1 }\n")],
    )
    top_raw, top_root = _encode_content_v7(
        "acme/top",
        1,
        2,
        0,
        [("src/lib.hirsel", ["top"], b"pub fn two() -> u64 { 2 }\n")],
        bindings=[("leaf", "acme/leaf", 1, leaf_root)],
    )
    extra_raw, extra_root = _encode_content_v7(
        "acme/extra",
        1,
        0,
        0,
        [("src/lib.hirsel", ["extra"], b"pub fn zero() -> u64 { 0 }\n")],
    )

    single_arc = _encode_library_archive(leaf_root, [(leaf_root, leaf_raw)])
    readme = b"# acme/top\n"
    docs_payload = top_root + b"\x01" + _bytes(readme) + b"\x00"
    closure_arc = _encode_library_archive(
        top_root,
        [(leaf_root, leaf_raw), (top_root, top_raw)],
        docs_payload=docs_payload,
    )
    missing_dep_arc = _encode_library_archive(top_root, [(top_root, top_raw)])
    unreachable_arc = _encode_library_archive(
        leaf_root,
        [(leaf_root, leaf_raw), (extra_root, extra_raw)],
    )
    tampered_arc = single_arc[:10] + bytes([single_arc[10] ^ 1]) + single_arc[11:]

    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        (cwd / "single.hpkg").write_bytes(single_arc)
        (cwd / "closure.hpkg").write_bytes(closure_arc)
        (cwd / "missing_dep.hpkg").write_bytes(missing_dep_arc)
        (cwd / "unreachable.hpkg").write_bytes(unreachable_arc)
        (cwd / "tampered.hpkg").write_bytes(tampered_arc)

        # Valid single-package archive
        r = _hirsel(
            ["prepare-closure", "single.hpkg", "--output", "out/single.hpkg", "--max-bytes", "65536", "--max-packages", "4"],
            cwd,
        )
        # Parent directory "out" does not exist yet -> refused cleanly
        assert r.returncode == 1 and not (cwd / "out/single.hpkg").exists(), r
        (cwd / "out").mkdir()
        r = _hirsel(
            ["prepare-closure", "single.hpkg", "--output", "out/single.hpkg", "--max-bytes", "65536", "--max-packages", "4"],
            cwd,
        )
        assert (r.returncode, r.stdout, r.stderr) == (0, b"", b""), r
        assert (cwd / "out/single.hpkg").read_bytes() == single_arc

        # Valid 2-package closure + DOCS=12 entry
        r = _hirsel(
            ["prepare-closure", "closure.hpkg", "--output", "out/closure.hpkg", "--max-bytes", "65536", "--max-packages", "2"],
            cwd,
        )
        assert (r.returncode, r.stdout, r.stderr) == (0, b"", b""), r
        assert (cwd / "out/closure.hpkg").read_bytes() == closure_arc

        # Refusals must not create --output
        bad_cases = [
            ("missing.hpkg", "65536", "4", "missing"),
            ("tampered.hpkg", "65536", "4", "tampered"),
            ("missing_dep.hpkg", "65536", "4", "missing_dep"),
            ("unreachable.hpkg", "65536", "4", "unreachable"),
            ("closure.hpkg", "65536", "1", "over_pkgs"),
            ("closure.hpkg", str(len(closure_arc) - 1), "4", "over_bytes"),
        ]
        for arc_name, mb, mp, tag in bad_cases:
            out_path = f"out/{tag}.hpkg"
            r = _hirsel(["prepare-closure", arc_name, "--output", out_path, "--max-bytes", mb, "--max-packages", mp], cwd)
            assert r.returncode != 0 and not (cwd / out_path).exists(), (tag, r)

        # CLI argument validation -> exit 2
        for bad_args in (
            ["prepare-closure"],
            ["prepare-closure", "single.hpkg", "--max-bytes", "65536", "--max-packages", "4"],
            ["prepare-closure", "single.hpkg", "--output", "out/x.hpkg", "--max-bytes", "0", "--max-packages", "4"],
        ):
            r = _hirsel(bad_args, cwd)
            assert r.returncode == 2, (bad_args, r)

        # Path outside Dir=. refused cleanly
        r = _hirsel(
            ["prepare-closure", str(cwd / "single.hpkg"), "--output", "out/abs.hpkg", "--max-bytes", "65536", "--max-packages", "4"],
            cwd,
        )
        assert r.returncode == 1 and b"Dir=." in r.stderr and not (cwd / "out/abs.hpkg").exists(), r


def check_vendor_and_assets() -> None:
    pub_b_raw, pub_b_root = _encode_content_v7(
        "acme/core",
        1,
        0,
        0,
        [("src/lib.hirsel", ["core"], b"pub fn id(x: u64) -> u64 { x }\n")],
    )
    pub_a_css = b"body { color: #111; }\n"
    pub_a_raw, pub_a_root = _encode_content_v7(
        "acme/theme",
        1,
        1,
        0,
        [("src/lib.hirsel", ["theme"], b"pub fn ok() -> bool { true }\n")],
        min_hirsel=(0, 6, 0),
        bindings=[("core", "acme/core", 1, pub_b_root)],
        assets=[("ui/style.css", pub_a_css)],
    )
    pub_a_arc = _encode_library_archive(
        pub_a_root,
        [(pub_a_root, pub_a_raw), (pub_b_root, pub_b_raw)],
    )
    pub_a_hex = pub_a_root.hex()
    pub_b_hex = pub_b_root.hex()
    git_url = "https://example.test/core.git"
    git_rev = "deadbeefcafebabe"
    git_dir = "sub"
    git_spelling = f"git:{git_url}#{git_rev}/{git_dir}"
    git_record_name = hashlib.sha256(git_spelling.encode("utf-8")).hexdigest()

    local_ui_src = b"pub fn widget() -> u64 { 7 }\n"
    local_ui_js = b"export const v = 1;\n"
    local_ui_json = b'{"ok":true}\n'
    _, local_ui_root = _encode_content_v7(
        "acme/ui",
        1,
        2,
        0,
        [("src/lib.hirsel", ["ui"], local_ui_src)],
        min_hirsel=(0, 6, 0),
        assets=[("data/meta.json", local_ui_json), ("web/app.js", local_ui_js)],
    )

    with tempfile.TemporaryDirectory() as tmp:
        cwd = Path(tmp)
        ws = cwd / "ws"
        (ws / "libs").mkdir(parents=True)
        (ws / "libs/theme.hpkg").write_bytes(pub_a_arc)

        # Member 1: local_ui (ships assets)
        ui_dir = ws / "ui"
        (ui_dir / "src").mkdir(parents=True)
        (ui_dir / "web").mkdir(parents=True)
        (ui_dir / "data").mkdir(parents=True)
        (ui_dir / "src/lib.hirsel").write_bytes(local_ui_src)
        (ui_dir / "web/app.js").write_bytes(local_ui_js)
        (ui_dir / "data/meta.json").write_bytes(local_ui_json)
        (ui_dir / "hirsel.hcfg").write_text(
            'pkg_v1.Package(\n'
            '    name: "acme/ui",\n'
            '    version: "1.2.0",\n'
            '    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("src/lib.hirsel", "ui")],\n'
            '    dependencies: [],\n'
            '    assets: Some(["web/app.js", "data/meta.json"]),\n'
            ')\n',
            encoding="utf-8",
        )

        # Member 2: no_assets (ships no assets)
        plain_dir = ws / "plain"
        (plain_dir / "src").mkdir(parents=True)
        (plain_dir / "src/lib.hirsel").write_text("pub fn noop() {}\n", encoding="utf-8")
        (plain_dir / "hirsel.hcfg").write_text(
            'pkg_v1.Package(\n'
            '    name: "acme/plain",\n'
            '    version: "1.0.0",\n'
            '    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("src/lib.hirsel", "plain")],\n'
            '    dependencies: [],\n'
            ')\n',
            encoding="utf-8",
        )

        # Root workspace with root_package referencing members local_ui, plain, and published pub_a (Archive locator)
        (ws / "src").mkdir(parents=True)
        (ws / "src/main.hirsel").write_text("pub fn main() {}\n", encoding="utf-8")
        app_hcfg = (
            'pkg_v1.Workspace(\n'
            '    members: ["ui", "plain"],\n'
            '    root_package: Some(\n'
            '        Package(\n'
            '            name: "acme/app",\n'
            '            version: "1.0.0",\n'
            '            min_hirsel: "0.6.0",\n'
            '            charge: ChargeV1,\n'
            '            sources: [("src/main.hirsel", "app")],\n'
            '            dependencies: [\n'
            '                ("local_ui", Path(package: "acme/ui", major: 1, path: "ui", authority: [])),\n'
            '                ("no_assets", Path(package: "acme/plain", major: 1, path: "plain", authority: [])),\n'
            '                (\n'
            '                    "pub_a",\n'
            '                    Published(\n'
            '                        package: "acme/theme",\n'
            '                        major: 1,\n'
            f'                        root: "sha256:{pub_a_hex}",\n'
            '                        locator: Archive("libs/theme.hpkg"),\n'
            '                        authority: [],\n'
            '                    ),\n'
            '                ),\n'
            '            ],\n'
            '        ),\n'
            '    ),\n'
            ')\n'
        )
        (ws / "hirsel.hcfg").write_text(app_hcfg, encoding="utf-8")

        lock_text = (
            'pkg_v1.Lock(\n'
            '    packages: [\n'
            '        (\n'
            '            "acme/app@1",\n'
            '            LockRow(\n'
            '                kind: Member(version: "1.0.0", dir: "."),\n'
            '                edges: ["acme/ui@1", "acme/plain@1", "acme/theme@1"],\n'
            '            ),\n'
            '        ),\n'
            '        (\n'
            '            "acme/ui@1",\n'
            '            LockRow(\n'
            '                kind: Member(version: "1.2.0", dir: "ui"),\n'
            '                edges: [],\n'
            '            ),\n'
            '        ),\n'
            '        (\n'
            '            "acme/plain@1",\n'
            '            LockRow(\n'
            '                kind: Member(version: "1.0.0", dir: "plain"),\n'
            '                edges: [],\n'
            '            ),\n'
            '        ),\n'
            '        (\n'
            '            "acme/theme@1",\n'
            '            LockRow(\n'
            '                kind: Published(\n'
            '                    version: "1.1.0",\n'
            f'                    root: "sha256:{pub_a_hex}",\n'
            '                    source: Archive("libs/theme.hpkg"),\n'
            '                ),\n'
            '                edges: ["acme/core@1"],\n'
            '            ),\n'
            '        ),\n'
            '        (\n'
            '            "acme/core@1",\n'
            '            LockRow(\n'
            '                kind: Published(\n'
            '                    version: "1.0.0",\n'
            f'                    root: "sha256:{pub_b_hex}",\n'
            f'                    source: Git(url: "{git_url}", rev: "{git_rev}", dir: Some("{git_dir}")),\n'
            '                ),\n'
            '                edges: [],\n'
            '            ),\n'
            '        ),\n'
            '    ],\n'
            ')\n'
        )
        (ws / "hirsel.lock").write_text(lock_text, encoding="utf-8")

        # 1. vendor info --json baseline
        r_info = _hirsel(["vendor", "info", "ws", "--json"], cwd)
        assert (r_info.returncode, r_info.stderr) == (0, b""), r_info
        info_env = json.loads(r_info.stdout)
        assert info_env["v"] == 2 and info_env["command"] == "vendor info", info_env

        # 2. vendor --archive FILE -> exports LockArchive + JSON v2 Exported envelope matching vendor info
        r_arc = _hirsel(["vendor", "ws", "--archive", "bundle.hpkg"], cwd)
        assert (r_arc.returncode, r_arc.stderr) == (0, b""), r_arc
        arc_env = json.loads(r_arc.stdout)
        assert arc_env["v"] == 2 and arc_env["command"] == "vendor" and arc_env["contract"] == "execute", arc_env
        assert arc_env["outcome"] == {"kind": "Exported", "effect": "committed"}, arc_env
        assert arc_env["result"]["key"] == info_env["result"]["key"], (arc_env, info_env)
        assert arc_env["result"]["lock_sha256"] == info_env["result"]["lock_sha256"], (arc_env, info_env)
        assert (cwd / "bundle.hpkg").read_bytes()[:10] == HPKG_MAGIC + bytes([HPKG_VERSION, KIND_LOCK])

        # 3. vendor import --archive FILE --package-store STORE -> materializes sharded store + git record
        r_imp = _hirsel(["vendor", "import", "ws", "--archive", "bundle.hpkg", "--package-store", "cache/store"], cwd)
        assert (r_imp.returncode, r_imp.stdout, r_imp.stderr) == (0, b"", b""), r_imp
        assert (cwd / "cache/store" / pub_a_hex[:2] / pub_a_hex[2:]).read_bytes() == pub_a_raw
        assert (cwd / "cache/store" / pub_b_hex[:2] / pub_b_hex[2:]).read_bytes() == pub_b_raw
        assert (cwd / "cache/store/git" / git_record_name).read_bytes() == pub_b_root

        # 4. vendor --output STORE (resolved relative to workspace root, using imported store)
        # Remove local libs/theme.hpkg temporarily and switch lock/manifest to Store to prove store resolution too!
        (ws / "libs/theme.hpkg").unlink()
        (ws / "hirsel.hcfg").write_text(app_hcfg.replace('Archive("libs/theme.hpkg")', "Store"), encoding="utf-8")
        store_lock = lock_text.replace('Archive("libs/theme.hpkg")', "Store")
        (ws / "hirsel.lock").write_text(store_lock, encoding="utf-8")

        r_out = _hirsel(["vendor", "ws", "--output", "vendored", "--package-store", "cache/store"], cwd)
        assert (r_out.returncode, r_out.stdout, r_out.stderr) == (0, b"", b""), r_out
        assert (ws / "vendored" / pub_a_hex[:2] / pub_a_hex[2:]).read_bytes() == pub_a_raw
        assert (ws / "vendored" / pub_b_hex[:2] / pub_b_hex[2:]).read_bytes() == pub_b_raw
        assert (ws / "vendored/git" / git_record_name).read_bytes() == pub_b_root

        # --output escaping workspace root must be refused
        r_esc = _hirsel(["vendor", "ws", "--output", "../escape_store", "--package-store", "cache/store"], cwd)
        assert r_esc.returncode == 1 and not (cwd / "escape_store").exists(), r_esc

        # --output into a non-empty directory must be refused without deleting existing files
        (ws / "nonempty").mkdir()
        (ws / "nonempty/keep.txt").write_text("keep", encoding="utf-8")
        r_ne = _hirsel(["vendor", "ws", "--output", "nonempty", "--package-store", "cache/store"], cwd)
        assert r_ne.returncode == 1 and (ws / "nonempty/keep.txt").read_text() == "keep", r_ne

        # 5. vendor import error exit codes: 66 missing, 65 corrupt, 65 lock mismatch
        r_miss = _hirsel(["vendor", "import", "ws", "--archive", "nope.hpkg", "--package-store", "s2"], cwd)
        assert r_miss.returncode == 66, r_miss

        (cwd / "corrupt.hpkg").write_bytes(b"HIRSCLOS\x01\x0b" + b"\x00" * 40)
        r_bad = _hirsel(["vendor", "import", "ws", "--archive", "corrupt.hpkg", "--package-store", "s2"], cwd)
        assert r_bad.returncode == 65, r_bad

        # bundle.hpkg was made for lock_text (Archive), while ws/hirsel.lock now has store_lock (Store) -> exit 65
        r_mm = _hirsel(["vendor", "import", "ws", "--archive", "bundle.hpkg", "--package-store", "s2"], cwd)
        assert r_mm.returncode == 65 and b"archive is for lock" in r_mm.stderr, r_mm

        # Missing/conflicting vendor CLI flags -> exit 2
        for bad_args in (
            ["vendor", "ws"],
            ["vendor", "ws", "--output", "v1", "--archive", "a1.hpkg"],
            ["vendor", "import", "ws", "--archive", "bundle.hpkg"],
            ["vendor", "import", "ws", "--package-store", "s2"],
        ):
            r = _hirsel(bad_args, cwd)
            assert r.returncode == 2, (bad_args, r)

        # 6. assets export: exports BOTH Path member (local_ui) and Published dep (pub_a) under --frozen
        r_as = _hirsel(
            [
                "assets",
                "export",
                "ws",
                "--from",
                "pub_a",
                "--from",
                "local_ui",
                "--output",
                "dist/assets_out",
                "--frozen",
                "--package-store",
                "cache/store",
            ],
            cwd,
        )
        assert (r_as.returncode, r_as.stdout, r_as.stderr) == (0, b"", b""), r_as
        dist = cwd / "dist/assets_out"
        assert (dist / "local_ui/web/app.js").read_bytes() == local_ui_js
        assert (dist / "local_ui/data/meta.json").read_bytes() == local_ui_json
        assert (dist / "pub_a/ui/style.css").read_bytes() == pub_a_css

        manifest = json.loads((dist / "assets.json").read_text(encoding="utf-8"))
        def _expected_row(alias: str, pkg: str, ver: str, root: bytes, path: str, body: bytes) -> dict[str, object]:
            d = hashlib.sha256(body).digest()
            return {
                "alias": alias,
                "package": pkg,
                "version": ver,
                "root": f"sha256:{root.hex()}",
                "path": path,
                "bytes": len(body),
                "sha256": d.hex(),
                "sri": f"sha256-{base64.b64encode(d).decode('ascii')}",
            }

        want_rows = [
            _expected_row("local_ui", "acme/ui", "1.2.0", local_ui_root, "data/meta.json", local_ui_json),
            _expected_row("local_ui", "acme/ui", "1.2.0", local_ui_root, "web/app.js", local_ui_js),
            _expected_row("pub_a", "acme/theme", "1.1.0", pub_a_root, "ui/style.css", pub_a_css),
        ]
        assert manifest == want_rows, (manifest, want_rows)

        # assets export refusals
        for bad_args, want_code in (
            (["assets", "export", "ws", "--output", "d1"], 2),
            (["assets", "export", "ws", "--from", "local_ui"], 2),
            (["assets", "export", "ws", "--from", "local_ui", "--from", "LOCAL_UI", "--output", "d1"], 2),
            (["assets", "export", "ws", "--from", "unknown_dep", "--output", "d1"], 1),
            (["assets", "export", "ws", "--from", "no_assets", "--output", "d1"], 1),
            (["assets", "export", "ws", "--from", "local_ui", "--output", "dist/assets_out"], 1),
        ):
            r = _hirsel(bad_args, cwd)
            assert r.returncode == want_code, (bad_args, want_code, r)

        # Frozen lock mismatch refusal in both vendor and assets export
        bogus_root = "0" * 64
        (ws / "hirsel.lock").write_text(store_lock.replace(pub_a_hex, bogus_root), encoding="utf-8")
        r_vmm = _hirsel(["vendor", "ws", "--output", "v_fail", "--package-store", "cache/store"], cwd)
        assert r_vmm.returncode == 1 and not (ws / "v_fail").exists(), r_vmm
        r_amm = _hirsel(
            ["assets", "export", "ws", "--from", "pub_a", "--output", "d_fail", "--frozen", "--package-store", "cache/store"],
            cwd,
        )
        assert r_amm.returncode == 1 and not (cwd / "d_fail").exists(), r_amm


def check_app_cli_slice2() -> None:
    """Native App inspect, run, build, and --member laws (zero Rust, zero IR eval)."""
    def run_cli(args, cwd):
        r = _hirsel(args, cwd)
        return r.returncode, r.stdout.decode("utf-8", errors="replace"), r.stderr.decode("utf-8", errors="replace")

    with tempfile.TemporaryDirectory(prefix="hirsel-app-cli-laws-") as td:
        root = Path(td)
        (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(\n    members: ["a", "b"],\n)\n')
        (root / "a").mkdir()
        (root / "a/hirsel.hcfg").write_text(
            'pkg_v1.Package(\n'
            '    name: "local/a",\n'
            '    version: "0.1.0",\n'
            '    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("main.hirsel", "main")],\n'
            '    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],\n'
            '    program: Some(Program(grants: Some([Stdout, InstalledDir("assets/static")]))),\n'
            ')\n'
        )
        (root / "a/main.hirsel").write_text(
            'pub fn main(argv: Args, static: Dir, out: Stdout) -> Result[(), Exit] waits {\n'
            '    let mut s = "A:"\n'
            '    for i in 0u64 .. args.len(argv) {\n'
            '        if let Some(a) = args.get(argv, i) {\n'
            '            string.push(mut s, " ")\n'
            '            string.push(mut s, a)\n'
            '        }\n'
            '    }\n'
            '    let mut data: Bytes = list.new()\n'
            '    if let Ok(_) = std.file.read(static, mut data, "hello.txt") {\n'
            '        if let Ok(t) = string.from_utf8(take data) {\n'
            '            string.push(mut s, " [")\n'
            '            string.push(mut s, string.trim(t))\n'
            '            string.push(mut s, "]")\n'
            '        }\n'
            '    }\n'
            '    string.push(mut s, "\\n")\n'
            '    let _ = stdout.write(out, s)\n'
            '    Ok(())\n'
            '}\n'
        )
        (root / "b").mkdir()
        (root / "b/hirsel.hcfg").write_text(
            'pkg_v1.Package(\n'
            '    name: "local/b",\n'
            '    version: "0.1.0",\n'
            '    min_hirsel: "0.6.0",\n'
            '    charge: ChargeV1,\n'
            '    sources: [("main.hirsel", "main")],\n'
            '    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],\n'
            '    program: Some(Program(grants: Some([Stdout]))),\n'
            ')\n'
        )
        (root / "b/main.hirsel").write_text(
            'pub fn main(argv: Args, out: Stdout) -> Result[(), Exit] waits {\n'
            '    let mut s = "B:"\n'
            '    for i in 0u64 .. args.len(argv) {\n'
            '        if let Some(a) = args.get(argv, i) {\n'
            '            string.push(mut s, " ")\n'
            '            string.push(mut s, a)\n'
            '        }\n'
            '    }\n'
            '    string.push(mut s, "\\n")\n'
            '    let _ = stdout.write(out, s)\n'
            '    Ok(())\n'
            '}\n'
        )
        (root / "assets/static").mkdir(parents=True)
        (root / "assets/static/hello.txt").write_text("hi-from-asset\n")
        (root / "app.hirsel").write_text(
            'pub fn compose() -> app.App {\n'
            '    let a = app.program("a", "a")\n'
            '    let b = app.program("b", "b")\n'
            '    app.new("demo", [\n'
            '        app.entry(a),\n'
            '        app.entry(b),\n'
            '        app.default(b),\n'
            '        app.assets(a, "static", "assets/static"),\n'
            '        app.program_root_limit(b, 134217728),\n'
            '    ])\n'
            '}\n'
        )

        rc, out, err = run_cli(["lock"], root)
        assert rc == 0, (rc, out, err)

        # 1. inspect (implicit, explicit, --json, --member).
        rc, out, err = run_cli(["inspect"], root)
        assert rc == 0 and err == "" and "app demo from app.hirsel" in out and "assets/static/hello.txt (Assets)" in out, (rc, out, err)
        rc, out, err = run_cli(["inspect", "app.hirsel", "--json"], root)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert doc["v"] == 2 and doc["command"] == "inspect" and doc["exit"] == 0, doc
        assert doc["result"]["key"] == "demo" and doc["result"]["explicit"] is True, doc["result"]
        assert doc["result"]["selected"] == ["a", "b"] and doc["result"]["root_limits"]["b"] == 134217728, doc["result"]

        rc, out, err = run_cli(["inspect", "--member", "a", "--json"], root)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert doc["exit"] == 0 and doc["result"]["selected"] == ["a"], doc
        assert any(f["destination"] == "assets/static/hello.txt" for f in doc["result"]["ship"]["files"]), doc["result"]

        # 2. run: root_limit ceiling refusal, allowed under --set build.root_limit, --rebind-dir refusal.
        rc, out, err = run_cli(["run", "--", "caller1"], root)
        assert rc == 1 and "APP-ROOT" in err and "134217728 bytes exceeds allowance 67108864" in err, (rc, out, err)
        rc, out, err = run_cli(["run", "--set", "build.root_limit=268435456", "--", "caller1"], root)
        assert rc == 0 and err == "" and out == "B: caller1\n", (rc, out, err)
        rc, out, err = run_cli(["run", "--member", "b", "--set", "build.root_limit=134217728", "--", "arg2"], root)
        assert rc == 0 and err == "" and out == "B: arg2\n", (rc, out, err)
        rc, out, err = run_cli(["run", "--rebind-dir", "assets=."], root)
        assert rc == 1 and "APP-RUN" in err and "cannot rebind directories" in err, (rc, out, err)

        # 3. build: full App bundle + single --member bundle + executable verification.
        rc, out, err = run_cli(["build", "-o", "out", "--json"], root)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert doc["exit"] == 0 and doc["outcome"] == {"kind": "Built", "effect": "committed"}, doc
        assert {m["key"] for m in doc["result"]} == {"a", "b"}, doc["result"]
        assert (root / "out/a/bundle.json").is_file() and (root / "out/a/exec.hcfg").is_file()
        assert (root / "out/a/assets/static/hello.txt").read_text() == "hi-from-asset\n"
        ra = subprocess.run([str(root / "out/a/a"), "x"], cwd=root, capture_output=True, text=True, timeout=30)
        assert ra.returncode == 0 and ra.stdout == "A: x [hi-from-asset]\n" and ra.stderr == "", ra
        rb = subprocess.run([str(root / "out/b/b"), "y"], cwd=root, capture_output=True, text=True, timeout=30)
        assert rb.returncode == 0 and rb.stdout == "B: y\n" and rb.stderr == "", rb

        rc, out, err = run_cli(["build", "--member", "b", "-o", "out_b", "--json"], root)
        assert rc == 0 and err == "", (rc, out, err)
        doc = json.loads(out)
        assert doc["exit"] == 0 and [m["key"] for m in doc["result"]] == ["b"], doc
        assert not (root / "out_b/a").exists() and (root / "out_b/b/b").is_file()

        # 4. Negative controls: --emit module, missing required binding, bad compose, missing Dir param, non-App --member.
        rc, out, err = run_cli(["build", "app.hirsel", "--emit", "module", "--json"], root)
        assert rc == 2 and err == "" and "APP-SELECT" in json.loads(out)["error"]["message"], (rc, out, err)

        (root / "bad_missing_bind.hirsel").write_text(
            'pub fn compose() -> app.App {\n'
            '    let a = app.program("a", "a")\n'
            '    let b = app.program("b", "b")\n'
            '    let ep = app.program_endpoint(a, "srv", app.Http)\n'
            '    app.new("demo", [\n'
            '        app.entry(a), app.entry(b), app.default(b), app.expose(ep),\n'
            '        app.program_input(b, "SRV", ep, true),\n'
            '    ])\n'
            '}\n'
        )
        rc, out, err = run_cli(["run", "bad_missing_bind.hirsel"], root)
        assert rc == 1 and "APP-RESOLVE" in err and "missing binding" in err, (rc, out, err)

        (root / "bad_compose.hirsel").write_text('fn compose() -> app.App { app.new("x", []) }\n')
        rc, out, err = run_cli(["inspect", "bad_compose.hirsel", "--json"], root)
        assert rc == 1 and err == "" and "APP-ENTRY" in json.loads(out)["error"]["message"], (rc, out, err)

        (root / "bad_dir.hirsel").write_text(
            'pub fn compose() -> app.App {\n'
            '    let b = app.program("b", "b")\n'
            '    app.new("demo", [app.entry(b), app.assets(b, "missing_param", "assets/static")])\n'
            '}\n'
        )
        rc, out, err = run_cli(["inspect", "bad_dir.hirsel"], root)
        assert rc == 1 and "APP-INPUT" in err and "missing Dir parameter" in err, (rc, out, err)

        (root / "app.hirsel").write_text('pub fn not_compose() -> u64 { 1 }\n')
        rc, out, err = run_cli(["inspect", "--json"], root)
        assert rc == 1 and err == "" and "APP-ENTRY" in json.loads(out)["error"]["message"], (rc, out, err)

        (root / "app.hirsel").unlink()
        rc, out, err = run_cli(["inspect", "--member", "a", "--json"], root)
        assert rc == 2 and err == "" and "APP-SELECT" in json.loads(out)["error"]["message"], (rc, out, err)


def check_app_cli_slice3() -> None:
    """Cut-1 Domino 4 Slice 3: standalone App `pack app.hirsel` and `inspect FILE.hpkg`."""
    def run_cli(argv: list[str], cwd: Path) -> tuple[int, str, str]:
        r = _hirsel(argv, cwd)
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["a", "b", "unused"])\n')
        for key, grants, params in [
            ("a", 'ReadOnlyDir("static")', "static: Dir"),
            ("b", "", ""),
            ("unused", "", ""),
        ]:
            (root / key).mkdir()
            (root / key / "hirsel.hcfg").write_text(
                f'pkg_v1.Package(name: "local/{key}", version: "1.0.0", min_hirsel: "0.4.4", '
                f'charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], '
                f'program: Some(Program(grants: Some([{grants}]))))\n'
            )
            (root / key / "main.hirsel").write_text(
                f'pub fn main({params}) -> Result[(), ()] {{ Ok(()) }}\n'
            )
        (root / "assets").mkdir()
        (root / "assets/hello.txt").write_text("packed-asset\n")
        (root / "app.hirsel").write_text(
            'pub fn compose() -> app.App {\n'
            '    let a = app.place("a", "a")\n'
            '    let b = app.place("b", "b")\n'
            '    app.new("notes", [\n'
            '        app.host(a),\n'
            '        app.host(b),\n'
            '        app.place_assets(a, "static", "assets"),\n'
            '        http.publish(http.site(app.origin("web"), a)),\n'
            '    ])\n'
            '}\n'
        )

        # Negative controls before packing (with workspace intact, no lockfile yet).
        rc, out, err = run_cli(["pack", "app.hirsel"], root)
        assert rc == 2 and "App pack requires -o FILE" in err, (rc, out, err)
        rc, out, err = run_cli(["pack", ".", "--version", "1.0.0", "-o", "x.hpkg"], root)
        assert rc == 2 and "App release arguments require app.hirsel" in err, (rc, out, err)
        rc, out, err = run_cli(["pack", "app.hirsel", "--app-name", "acme.dev/notes", "-o", "x.hpkg"], root)
        assert rc == 2 and "App signing requires --version" in err, (rc, out, err)
        rc, out, err = run_cli(["pack", "app.hirsel", "--version", "1.0.0", "-o", "x.hpkg"], root)
        assert rc == 2 and "App signing requires a scoped --app-name" in err, (rc, out, err)
        rc, out, err = run_cli(
            ["pack", "app.hirsel", "--version", "1.0.0", "--app-name", "acme.dev/notes",
             "--key", "k", "--agent-key", "fp", "-o", "x.hpkg"],
            root,
        )
        assert rc == 2 and "choose one of --key and --agent-key" in err, (rc, out, err)
        rc, out, err = run_cli(
            ["pack", "app.hirsel", "--version", "1.0.0", "--app-name", "acme.dev/notes", "--offline", "-o", "x.hpkg"],
            root,
        )
        assert rc == 1 and "registry" in err, (rc, out, err)
        rc, out, err = run_cli(["pack", "app.hirsel", "--locked", "-o", "x.hpkg"], root)
        assert rc == 1 and "missing frozen App lock" in err, (rc, out, err)

        # 1. Pack offline (pretty JSON + --json v2 envelope + deterministic bytes + no-clobber).
        rc, out, err = run_cli(["pack", "app.hirsel", "--offline", "-o", "out.hpkg"], root)
        assert rc == 0 and err == "", (rc, out, err)
        pack_doc = json.loads(out)
        archive_bytes = (root / "out.hpkg").read_bytes()
        assert archive_bytes[:10] == b"HIRSCLOS\x01\x0c", archive_bytes[:16]
        expected_root = "sha256:" + archive_bytes[10:42].hex()
        assert pack_doc["root"] == expected_root and pack_doc["output"] == "out.hpkg", pack_doc
        assert "app.hirsel" in pack_doc["files"] and "assets/hello.txt" in pack_doc["files"], pack_doc
        assert not any(f.startswith("unused/") for f in pack_doc["files"]), pack_doc

        rc, out, err = run_cli(["pack", "app.hirsel", "--offline", "-o", "out2.hpkg", "--json"], root)
        assert rc == 0 and err == "", (rc, out, err)
        env = json.loads(out)
        assert env["v"] == 2 and env["command"] == "pack" and env["exit"] == 0, env
        assert env["result"]["root"] == expected_root and env["result"]["declarations"] == pack_doc["declarations"], env
        assert (root / "out2.hpkg").read_bytes() == archive_bytes

        rc, out, err = run_cli(["pack", "app.hirsel", "--offline", "-o", "out.hpkg", "--json"], root)
        assert rc == 1 and err == "" and "App archive output already exists" in json.loads(out)["error"]["message"], (rc, out, err)

        # 2. Remove workspace sources, then inspect the self-contained archive (zero side effects).
        (root / "app.hirsel").unlink()
        (root / "hirsel.hcfg").unlink()
        shutil.rmtree(root / "assets")
        before_entries = sorted(p.name for p in root.iterdir())

        rc, out, err = run_cli(["inspect", "out.hpkg"], root)
        assert rc == 0 and err == "", (rc, out, err)
        rep = json.loads(out)
        assert rep["root"] == expected_root and rep["declarations"] == pack_doc["declarations"], rep
        assert rep["evidence"] == hashlib.sha256(archive_bytes).hexdigest(), rep
        assert rep["members"] == {"a": None, "b": None}, rep
        assert rep["sites"] == {"web": {"kind": "OneHost", "consumers": ["a"]}}, rep
        assert rep["unresolved"] == ["deploy.origin.web"], rep
        assert rep["provenance"] == "publisher, version and revocation unverified", rep
        assert rep["release"] is None and rep["effects"] == "none", rep
        assert sorted(p.name for p in root.iterdir()) == before_entries

        rc, out, err = run_cli(["inspect", "out.hpkg", "--json"], root)
        assert rc == 0 and err == "", (rc, out, err)
        ienv = json.loads(out)
        assert ienv["v"] == 2 and ienv["command"] == "inspect" and ienv["exit"] == 0, ienv
        assert ienv["result"]["root"] == expected_root and ienv["result"]["effects"] == "none", ienv

        # 3. Archive inspect negative controls: --locked, --member without publication, tampered byte.
        rc, out, err = run_cli(["inspect", "out.hpkg", "--locked", "--json"], root)
        assert rc == 2 and "archive inspection takes no workspace lock options" in json.loads(out)["error"]["message"], (rc, out, err)
        rc, out, err = run_cli(["inspect", "out.hpkg", "--member", "a"], root)
        assert rc == 1 and "no publication for the selected member" in err, (rc, out, err)

        tampered = bytearray(archive_bytes)
        tampered[-1] ^= 0xFF
        (root / "tampered.hpkg").write_bytes(bytes(tampered))
        rc, out, err = run_cli(["inspect", "tampered.hpkg", "--json"], root)
        assert rc == 1 and "digest mismatch" in json.loads(out)["error"]["message"], (rc, out, err)


def main() -> None:
    global HIRSEL
    HIRSEL = ensure_staged_hirsel()
    check_prepare_closure()
    check_vendor_and_assets()
    check_app_cli_slice2()
    check_app_cli_slice3()
    print("pkg_archive_cli_laws: prepare-closure, vendor export|import, assets export, and app inspect|run|build|pack passed")


if __name__ == "__main__":
    main()
