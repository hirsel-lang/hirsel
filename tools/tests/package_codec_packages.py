"""Core and policy package CLI law runners for package_codec.py."""
from __future__ import annotations

import os
from pathlib import Path
import shutil
import subprocess
import threading

from package_codec import (
    CaseHost,
    ROOT,
    frame_bytes,
    frame_strs,
    package_entry_path,
    scratch_xdg,
    write,
    write_bytes,
)


def setup_fixture_json(law, host: CaseHost) -> tuple[str, str]:
    pkg_x, pkg_y, _ = law("arch-file", "roots").splitlines()
    write(host.path("jx/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("jx/json.hirsel"), law("arch-file", "jx.hirsel"))
    write(host.path("jy/hirsel.hcfg"), law("arch-file", "jy.hcfg"))
    write(host.path("jy/json.hirsel"), law("arch-file", "jy.hirsel"))
    host.path("vendor").mkdir(parents=True, exist_ok=True)
    law("arch-check-pack", "jx", stdin=host.cli_pass("pack", "jx", "--output", "vendor/jx.hpkg", store="fixtures"))
    law("arch-check-pack", "jy", stdin=host.cli_pass("pack", "jy", "--output", "vendor/jy.hpkg", store="fixtures"))
    return pkg_x, pkg_y


def run_packages_core(law, law_bytes, make_host) -> None:
    # 1. package_store_requires_persistent_cache_root
    host = make_host("pkg-store-cache-root")
    pkg_x, _ = law("arch-file", "roots").splitlines()[:2]
    write(host.path("jx/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("jx/json.hirsel"), law("arch-file", "jx.hirsel"))
    host.path("app/vendor").mkdir(parents=True, exist_ok=True)
    host.cli_pass("pack", "jx", "--output", "app/vendor/jx.hpkg", store="fixtures")
    write(host.path("app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("app/hirsel.hcfg"), law("pkgc-file", "store.app.hcfg"))
    for tmp_name in ("first-tmp", "second-tmp"):
        host.path(tmp_name).mkdir(parents=True, exist_ok=True)

    def raw_lock(tmp_name: str, extra_args: list[str], overrides: dict[str, str] | None = None):
        env = dict(host.base_env)
        env.pop("HOME", None)
        env.pop("XDG_CACHE_HOME", None)
        env.pop("HIRSEL_CACHE_DIR", None)
        env["XDG_CONFIG_HOME"] = str(host.path("config"))
        env["TMPDIR"] = str(host.path(tmp_name))
        if overrides:
            env |= overrides
        return subprocess.run([host.compiler, "lock", "app", *extra_args],
                              cwd=host.root, env=env, text=True, capture_output=True)

    res = raw_lock("first-tmp", [])
    law_bytes("pkgc-check-missing-cache", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    expected_x = package_entry_path(host.path("fixtures"), pkg_x).read_bytes()
    for cache_val, store_rel in ((str(host.path("xdg")), "xdg/hirsel/packages"), ("relative", "home/.cache/hirsel/packages")):
        res = raw_lock("first-tmp", [], {"XDG_CACHE_HOME": cache_val, "HOME": str(host.path("home"))})
        if res.returncode != 0:
            raise AssertionError(f"lock with XDG_CACHE_HOME={cache_val} failed: {res.stderr}")
        got_x = package_entry_path(host.path(store_rel), pkg_x).read_bytes()
        law_bytes("arch-check-bytes-eq", stdin=frame_bytes(got_x, expected_x))
    host.path("app/vendor/jx.hpkg").unlink()
    res = raw_lock("second-tmp", ["--frozen"], {"XDG_CACHE_HOME": str(host.path("xdg"))})
    if res.returncode != 0:
        raise AssertionError(f"offline frozen lock failed: {res.stderr}")
    res = raw_lock("second-tmp", ["--frozen", "--package-store", "xdg/hirsel/packages"])
    if res.returncode != 0:
        raise AssertionError(f"explicit --package-store lock failed: {res.stderr}")
    print("package_store_requires_persistent_cache_root: PASS", flush=True)

    # 2. package_known_roots
    host = make_host("pkg-known-roots")
    pkg_x, pkg_y, _ = law("arch-file", "roots").splitlines()
    res = host.cli("pack", "jx", "--out", "jx.hpkg")
    law_bytes("pkgc-check-bad-flag", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("jx.hpkg").exists():
        raise AssertionError("jx.hpkg must not exist after unknown flag")
    write(host.path("jx/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("jx/json.hirsel"), law("arch-file", "jx.hirsel"))
    write(host.path("jy/hirsel.hcfg"), law("arch-file", "jy.hcfg"))
    write(host.path("jy/json.hirsel"), law("arch-file", "jy.hirsel"))
    for name, root, flag in (("jx", pkg_x, "-o"), ("jy", pkg_y, "--output")):
        law("arch-check-pack", name, stdin=host.cli_pass("pack", name, flag, f"{name}.hpkg"))
        law_bytes("pkgc-check-len-106", stdin=package_entry_path(host.path("packages"), root).read_bytes())
    write(host.path("lx/hirsel.hcfg"), law("pkgc-file", "known.lx.hcfg"))
    write(host.path("lx/json.hirsel"), law("arch-file", "jx.hirsel"))
    res = host.cli("pack", "lx", "-o", "lx.hpkg")
    law_bytes("pkgc-check-refuse", "known-lx", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("lx.hpkg").exists():
        raise AssertionError("lx.hpkg must not exist")
    write(host.path("ws/hirsel.hcfg"), law("pkgc-file", "known.ws.hcfg"))
    write(host.path("ws/util/hirsel.hcfg"), law("pkgc-file", "known.util.hcfg"))
    write(host.path("ws/util/util.hirsel"), law("pkgc-file", "known.util.hirsel"))
    write(host.path("ws/api/hirsel.hcfg"), law("pkgc-file", "known.api.hcfg"))
    write(host.path("ws/api/api.hirsel"), law("pkgc-file", "known.api.hirsel"))
    res = host.cli("pack", "ws/api", "-o", "api.hpkg")
    law_bytes("pkgc-check-refuse", "known-ws-util", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("api.hpkg").exists():
        raise AssertionError("api.hpkg must not exist")
    print("package_known_roots: PASS", flush=True)

    # 3. package_l60_pack_refuses_a_minimum_below_its_closure
    host = make_host("pkg-l60-min")
    write(host.path("dep/hirsel.hcfg"), law("pkgc-file", "l60.dep.hcfg"))
    write(host.path("dep/dep.hirsel"), law("pkgc-file", "l60.dep.hirsel"))
    write(host.path("lib/lib.hirsel"), law("pkgc-file", "l60.lib.hirsel"))
    dep_root = host.cli_pass("pack", "dep", "-o", "lib/dep.hpkg").split()[-1]
    write(host.path("lib/hirsel.hcfg"), law("pkgc-file", "l60.lib.hcfg", dep_root))
    res = host.cli("pack", "lib", "-o", "lib.hpkg")
    law_bytes("pkgc-check-refuse", "l60-min", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("lib.hpkg").exists() or host.path("lib/hirsel.lock").exists():
        raise AssertionError("l60 refusal wrote output or lock")
    stored = [p for shard in host.path("packages").iterdir() for p in shard.iterdir()]
    if stored != [package_entry_path(host.path("packages"), dep_root)]:
        raise AssertionError(f"unexpected store entries after l60 refusal: {stored}")
    print("package_l60_pack_refuses_a_minimum_below_its_closure: PASS", flush=True)

    # 4. package_l40_pack_checks_before_publishing
    host = make_host("pkg-l40-pack-checks")
    write(host.path("work/hirsel.hcfg"), law("pkgc-file", "l40.ws.hcfg"))
    write(host.path("work/lib/hirsel.hcfg"), law("pkgc-file", "l40.lib.hcfg"))
    write(host.path("work/lib/json.hirsel"), law("pkgc-file", "l40.lib.broken"))
    write(host.path("work/middle/hirsel.hcfg"), law("pkgc-file", "l40.middle.hcfg"))
    write(host.path("work/middle/middle.hirsel"), law("pkgc-file", "l40.middle.hirsel"))
    write(host.path("work/app/hirsel.hcfg"), law("pkgc-file", "l40.app.hcfg"))
    write(host.path("work/app/app.hirsel"), law("pkgc-file", "l40.app.hirsel"))
    for member, out_name in (("lib", "out.hpkg"), ("middle", "middle.hpkg")):
        res = host.cli("pack", f"work/{member}", "--output", out_name)
        law_bytes("pkgc-check-l40-type", member, stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
        if host.path(out_name).exists() or host.path("work/hirsel.lock").exists():
            raise AssertionError(f"{member} refusal wrote output or lock")
        host.assert_empty_store()
    write(host.path("work/lib/json.hirsel"), law("arch-file", "jx.hirsel"))
    write(host.path("work/app/app.hirsel"), law("pkgc-file", "l40.app.broken"))
    law("arch-check-pack", "jx", stdin=host.cli_pass("pack", "work/lib", "--output", "out.hpkg"))
    write(host.path("work/app/app.hirsel"), law("pkgc-file", "l40.app.hirsel"))
    if not host.path("out.hpkg").is_file() or not package_entry_path(host.path("packages"), pkg_x).is_file():
        raise AssertionError("pack did not write out.hpkg or store entry")
    write(host.path("local/hirsel.hcfg"), law("pkgc-file", "l40.local.hcfg"))
    res = host.cli("pack", "local", "--output", "local.hpkg")
    law_bytes("pkgc-check-refuse", "l40-local", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("local.hpkg").exists():
        raise AssertionError("local.hpkg must not exist")

    setup_fixture_json(law, host)
    body = law("pkgc-file", "l40.body")
    write(host.path("binder/hirsel.hcfg"), law("pkgc-file", "l40.binder.hcfg"))
    write(host.path("binder/binder.hirsel"), body)
    write_bytes(host.path("binder/jx.hpkg"), host.path("vendor/jx.hpkg").read_bytes())
    binder_root = host.cli_pass("pack", "binder", "--output", "binder.hpkg", store="fixtures").splitlines()[0].split()[-1]
    write(host.path("displaced/hirsel.hcfg"), law("pkgc-file", "l40.displaced.ws.hcfg"))
    write(host.path("displaced/json/hirsel.hcfg"), law("arch-file", "jy.hcfg"))
    write(host.path("displaced/json/json.hirsel"), law("arch-file", "jy.hirsel"))
    write(host.path("displaced/lib/hirsel.hcfg"), law("pkgc-file", "l40.displaced.lib.hcfg", binder_root))
    write(host.path("displaced/lib/lib.hirsel"), body)
    write_bytes(host.path("displaced/lib/binder.hpkg"), host.path("binder.hpkg").read_bytes())
    res = host.cli("pack", "displaced/lib", "--output", "displaced.hpkg")
    law_bytes("pkgc-check-refuse", "l40-displaced", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("displaced.hpkg").exists() or host.path("displaced/hirsel.lock").exists():
        raise AssertionError("displaced refusal wrote output or lock")

    write(host.path("netpkg/hirsel.hcfg"), law("pkgc-file", "l40.netpkg.hcfg"))
    write(host.path("netpkg/netpkg.hirsel"), law("pkgc-file", "l40.netpkg.hirsel"))
    net_root = host.cli_pass("pack", "netpkg", "--output", "netpkg.hpkg", store="fixtures").split()[-1]
    write(host.path("network/hirsel.hcfg"), law("pkgc-file", "l40.network.hcfg", net_root))
    write(host.path("network/network.hirsel"), body)
    write_bytes(host.path("network/netpkg.hpkg"), host.path("netpkg.hpkg").read_bytes())
    res = host.cli("pack", "network", "--output", "network.hpkg")
    law_bytes("pkgc-check-l40-net", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("network.hpkg").exists() or host.path("network/hirsel.lock").exists():
        raise AssertionError("network refusal wrote output or lock")
    print("package_l40_pack_checks_before_publishing: PASS", flush=True)

    # 5. package_l4_symlink_escape
    host = make_host("pkg-l4-symlink")
    write(host.path("p/hirsel.hcfg"), law("pkgc-file", "l4.p.hcfg"))
    write(host.path("outside.hirsel"), law("arch-file", "app.main"))
    os.symlink("../outside.hirsel", host.path("p/a.hirsel"))
    for cli_args in (("check", "p"), ("pack", "p", "--output", "p.hpkg")):
        res = host.cli(*cli_args)
        law_bytes("pkgc-check-refuse", "l4-escape", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
        if host.path("p/hirsel.lock").exists() or host.path("p.hpkg").exists():
            raise AssertionError("symlink escape wrote lock or archive")
    host.path("p/a.hirsel").unlink()
    write(host.path("p/real/a.hirsel"), law("arch-file", "app.main"))
    os.symlink("real/a.hirsel", host.path("p/a.hirsel"))
    host.cli_pass("check", "p")
    linked = host.cli_pass("pack", "p", "--output", "p.hpkg")
    write(host.path("copy/hirsel.hcfg"), law("pkgc-file", "l4.p.hcfg"))
    write(host.path("copy/a.hirsel"), law("arch-file", "app.main"))
    copied = host.cli_pass("pack", "copy", "--output", "copy.hpkg")
    law_bytes("arch-check-bytes-eq", stdin=frame_strs(linked, copied))
    print("package_l4_symlink_escape: PASS", flush=True)

    # 6. package_l5_test_files_do_not_enter_content
    host = make_host("pkg-l5-tests")
    write(host.path("jx/hirsel.hcfg"), law("pkgc-file", "l5.jx.hcfg"))
    write(host.path("jx/json.hirsel"), law("arch-file", "jx.hirsel"))
    write(host.path("jx/json_laws.hirsel"), law("pkgc-file", "l5.jx.laws"))
    law("arch-check-pack", "jx", stdin=host.cli_pass("pack", "jx", "--output", "jx.hpkg"))
    test_out = host.cli_pass("test", "--all", "jx", "--json")
    law_bytes("pkgc-check-l5-test", stdin=test_out.encode("utf-8"))
    print("package_l5_test_files_do_not_enter_content: PASS", flush=True)

    # 7. package_l12_walks_never_leave_their_root
    host = make_host("pkg-l12-walks")
    write(host.path("W/hirsel.hcfg"), law("pkgc-file", "l12.ws.hcfg"))
    write(host.path("W/app/hirsel.hcfg"), law("pkgc-file", "l12.app.hcfg"))
    write(host.path("W/app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("elsewhere/lib/hirsel.hcfg"), law("pkgc-file", "l12.lib.hcfg"))
    write(host.path("elsewhere/lib/lib.hirsel"), law("arch-file", "app.main"))
    os.symlink("../elsewhere/lib", host.path("W/lib"))
    res = host.cli("lock", "W")
    law_bytes("pkgc-check-refuse", "l12-ws", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("W/hirsel.lock").exists():
        raise AssertionError("W/hirsel.lock must not exist")
    write(host.path("p/hirsel.hcfg"), law("pkgc-file", "l4.p.hcfg"))
    write(host.path("p/real.hirsel"), law("arch-file", "app.main"))
    os.symlink("..", host.path("p/up"))
    os.symlink("up/p/real.hirsel", host.path("p/a.hirsel"))
    res = host.cli("check", "p")
    law_bytes("pkgc-check-refuse", "l4-escape", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("p/hirsel.lock").exists():
        raise AssertionError("p/hirsel.lock must not exist")
    print("package_l12_walks_never_leave_their_root: PASS", flush=True)

    # 8. package_bad_compressed_entry
    host = make_host("pkg-bad-compressed")
    pkg_x, _ = setup_fixture_json(law, host)
    write(host.path("app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("app/hirsel.hcfg"), law("pkgc-file", "badcomp.app.hcfg"))
    content = package_entry_path(host.path("fixtures"), pkg_x).read_bytes()
    for name in ("double", "skippable", "no-size", "over-64m", "over-8m-win", "dict", "bad-checksum", "wrong-size", "too-much", "second-bad"):
        archive_bytes = law_bytes("pkgc-bad-comp-archive", name, stdin=content)
        write_bytes(host.path("app/json.hpkg"), archive_bytes)
        res = host.cli("fetch", "app")
        law_bytes("pkgc-check-bad-comp", name, stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
        host.assert_empty_store()
        if host.path("app/hirsel.lock").exists():
            raise AssertionError(f"app/hirsel.lock written on bad compressed case {name}")
    write_bytes(host.path(f"packages/{pkg_x.removeprefix('sha256:')}"), content)
    write_bytes(host.path("app/json.hpkg"), law_bytes("pkgc-bad-comp-archive", "valid", stdin=content))
    host.cli_pass("fetch", "app")
    stored = package_entry_path(host.path("packages"), pkg_x)
    law_bytes("arch-check-bytes-eq", stdin=frame_bytes(stored.read_bytes(), content))
    st1 = stored.stat()
    host.cli_pass("fetch", "app")
    st2 = stored.stat()
    if (st1.st_dev, st1.st_ino) != (st2.st_dev, st2.st_ino):
        raise AssertionError("second fetch replaced stored package file identity")
    print("package_bad_compressed_entry: PASS", flush=True)


def run_packages_policy(law, law_bytes, make_host) -> None:
    # 9. package_generic_codec_uses_callers_type
    host = make_host("pkg-generic-codec")
    write(host.path("lib/hirsel.hcfg"), law("pkgp-file", "gcodec.lib.hcfg"))
    write(host.path("lib/encoder.hirsel"), law("pkgp-file", "gcodec.lib.hirsel"))
    host.path("app").mkdir(parents=True, exist_ok=True)
    enc_root = host.cli_pass("pack", "lib", "--output", "app/encoder.hpkg", store="fixtures").split()[-1]
    write(host.path("app/hirsel.hcfg"), law("pkgp-file", "gcodec.app.hcfg", enc_root))
    write(host.path("app/main.hirsel"), law("pkgp-file", "gcodec.app.main"))
    host.cli_pass("lock", "app")
    host.cli_pass("check", "app")
    host.cli_pass("run", "app", "--backend", "direct")
    write(host.path("app/main.hirsel"), law("pkgp-file", "gcodec.app.bad"))
    res = host.cli("check", "app")
    law_bytes("pkgp-check", "gcodec-unbound", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    print("package_generic_codec_uses_callers_type: PASS", flush=True)

    # 10. package_l41_authority_ceiling
    host = make_host("pkg-l41-ceiling")
    write(host.path("lib/hirsel.hcfg"), law("pkgp-file", "l41.effects.hcfg"))
    write(host.path("lib/effects.hirsel"), law("pkgp-file", "l41.effects.hirsel"))
    effects_root = host.cli_pass("pack", "lib", "--output", "lib.hpkg", store="fixtures").split()[-1]
    write(host.path("w/hirsel.hcfg"), law("pkgp-file", "l41.ws.hcfg"))
    write_bytes(host.path("w/lib.hpkg"), host.path("lib.hpkg").read_bytes())
    write(host.path("generic/hirsel.hcfg"), law("pkgp-file", "l41.gen.hcfg"))
    write(host.path("generic/gen.hirsel"), law("pkgp-file", "l41.gen.hirsel"))
    gen_root = host.cli_pass("pack", "generic", "--output", "w/gen.hpkg", store="fixtures").split()[-1]
    write(host.path("w/middle/hirsel.hcfg"), law("pkgp-file", "l41.middle.hcfg", effects_root))
    write(host.path("w/middle/middle.hirsel"), law("pkgp-file", "l41.middle.hirsel"))
    wide = "Dir, Net, Clock, Exec"
    all_kinds = f"{wide}, Stdout"
    write(host.path("w/consumer/consumer.hirsel"), law("arch-file", "app.main"))
    write(host.path("w/consumer/hirsel.hcfg"), law("pkgp-file", "l41.consumer.hcfg", all_kinds))
    write(host.path("w/app/helpers.hirsel"), law("pkgp-file", "l41.app.helpers"))
    write(host.path("w/app/app.hirsel"), law("pkgp-file", "l41.app.hirsel"))
    roots_pair = f"{effects_root}|{gen_root}"
    write(host.path("w/app/hirsel.hcfg"), law("pkgp-file", "l41.app.hcfg", roots_pair, wide))
    host.cli_pass("check", "w/app")
    host.cli_pass("build", "w/app", "--output", "wide")
    host.cli_pass("build", "w/app", "--release", "--output", "out/release/wide")
    if not host.path("out/release/wide").is_file():
        raise AssertionError("release output was not created")
    write(host.path("blocked"), "")
    res = host.cli("build", "w/app", "--release", "--output", "blocked/wide")
    law_bytes("pkgp-check", "l41-blocked-dir", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    write(host.path("w/consumer/hirsel.hcfg"), law("pkgp-file", "l41.consumer.hcfg", wide))
    res = host.cli("check", "w/consumer")
    law_bytes("pkgp-check", "l41-consumer-stdout", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    write(host.path("w/consumer/hirsel.hcfg"), law("pkgp-file", "l41.consumer.hcfg", all_kinds))
    write(host.path("w/app/hirsel.hcfg"), law("pkgp-file", "l41.app.hcfg", roots_pair, ""))
    for cli_args in (("check", "w/app"), ("build", "w/app", "--output", "narrow"), ("pack", "w/app", "--output", "forbidden.hpkg")):
        res = host.cli(*cli_args)
        law_bytes("pkgp-check", "l41-empty-ceiling", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("forbidden.hpkg").exists() or host.path("narrow").exists():
        raise AssertionError("forbidden.hpkg or narrow must not exist")

    write(host.path("m/hirsel.hcfg"), law("pkgp-file", "l41.m.ws.hcfg"))
    write(host.path("m/dep/hirsel.hcfg"), law("pkgp-file", "l41.m.dep.hcfg"))
    write(host.path("m/dep/dep.hirsel"), law("pkgp-file", "l41.m.dep.hirsel"))
    write(host.path("m/app/hirsel.hcfg"), law("pkgp-file", "l41.m.app.hcfg"))
    write(host.path("m/app/main.hirsel"), law("arch-file", "app.main"))
    res = host.cli("build", "m/app", "--output", "stale")
    law_bytes("pkgp-check", "l41-stale-dep", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))

    for name in ("native", "contained"):
        if name == "contained":
            write_bytes(host.path("contained/ping.wasm"), law_bytes("pkgp-ping-wasm"))
        write(host.path(f"{name}/hirsel.hcfg"), law("pkgp-file", "l41.foreign.hcfg", name))
        write(host.path(f"{name}/api.hirsel"), law("pkgp-file", "l41.foreign.api", name))
        write(host.path(f"{name}/bridge.hirsel"), law("pkgp-file", "l41.foreign.bridge", name))
        host.path("ffi").mkdir(parents=True, exist_ok=True)
        root = host.cli_pass("pack", name, "--output", f"ffi/{name}.hpkg", store="fixtures").split()[-1]
        write(host.path("ffi/main.hirsel"), law("arch-file", "app.main"))
        write(host.path("ffi/hirsel.hcfg"), law("pkgp-file", "l41.ffi.app.hcfg", name, root))
        if name == "contained":
            host.cli_pass("check", "ffi")
        else:
            res = host.cli("check", "ffi")
            law_bytes("pkgp-check", "l41-native-foreign", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    print("package_l41_authority_ceiling: PASS", flush=True)

    # 11. package_l41_ceilings_share_one_image
    host = make_host("pkg-l41-share-image")
    write(host.path("lib/hirsel.hcfg"), law("pkgp-file", "l41.effects.hcfg"))
    write(host.path("lib/effects.hirsel"), law("pkgp-file", "img.effects.hirsel"))
    eff_root = host.cli_pass("pack", "lib", "--output", "lib.hpkg", store="fixtures").split()[-1]
    lib_bytes = host.path("lib.hpkg").read_bytes()
    for d, ceiling in (("wide", "Clock"), ("narrow", "")):
        write(host.path(f"{d}/hirsel.hcfg"), law("pkgp-file", "img.app.hcfg", eff_root, ceiling))
        write(host.path(f"{d}/main.hirsel"), law("pkgp-file", "img.app.main"))
        write_bytes(host.path(f"{d}/lib.hpkg"), lib_bytes)

    def images_set() -> set[str]:
        return {p.name for p in host.path("cache/hirsel/store/images").iterdir()}

    host.cli_pass("check", "wide", "--metrics", "metrics.json")
    law_bytes("pkgp-check-metrics", stdin=host.path("metrics.json").read_bytes())
    shared = images_set()
    res = host.cli("check", "narrow", "--metrics", "metrics.json")
    law_bytes("pkgp-check", "img-narrow", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if images_set() != shared:
        raise AssertionError(f"narrow check created new images: {images_set()} != {shared}")
    host.cli_pass("check", "wide", "--metrics", "metrics.json")
    law_bytes("pkgp-check-metrics", stdin=host.path("metrics.json").read_bytes())
    print("package_l41_ceilings_share_one_image: PASS", flush=True)

    # 12. package_l41_public_jws_verify_reaches_no_secret
    host = make_host("pkg-l41-jws")
    write(host.path("j/hirsel.hcfg"), law("pkgp-file", "jws.ws.hcfg"))
    write(host.path("j/verify/hirsel.hcfg"), law("pkgp-file", "jws.verify.hcfg"))
    write(host.path("j/app/hirsel.hcfg"), law("pkgp-file", "jws.app.hcfg"))
    write(host.path("j/app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("j/verify/verify.hirsel"), law("pkgp-file", "jws.verify.public"))
    host.cli_pass("check", "j/app")
    write(host.path("j/verify/verify.hirsel"), law("pkgp-file", "jws.verify.hmac"))
    res = host.cli("check", "j/app")
    law_bytes("pkgp-check", "jws-hmac", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    print("package_l41_public_jws_verify_reaches_no_secret: PASS", flush=True)

    # 13. package_l41_static_jwt_place_reaches_no_net_or_secret
    host = make_host("pkg-l41-jwt-place")
    place_pkgs_env = os.environ.get("HIRSEL_PLACE_TEST_PACKAGES")
    if not place_pkgs_env:
        raise AssertionError("missing HIRSEL_PLACE_TEST_PACKAGES")
    place_pkgs = Path(place_pkgs_env)
    if not place_pkgs.is_absolute():
        place_pkgs = ROOT / place_pkgs
    install = host.path("install")
    prep = host.raw_cli("std-product", "--install", str(install))
    if prep.returncode != 0:
        raise AssertionError(f"std-product --install failed: {prep.stdout}{prep.stderr}")
    for pkg_file in place_pkgs.iterdir():
        shutil.copy2(pkg_file, install / "core-packages" / pkg_file.name)
    write(host.path("j/hirsel.hcfg"), law("pkgp-file", "jwtplace.ws.hcfg"))
    write(host.path("j/app/hirsel.hcfg"), law("pkgp-file", "jwtplace.app.hcfg"))
    write(host.path("j/app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("j/place/hirsel.hcfg"), law("pkgp-file", "jwtplace.place.hcfg"))

    def installed_check(src_key: str) -> subprocess.CompletedProcess:
        write(host.path("j/place/place.hirsel"), law("pkgp-file", src_key))
        cmd = [str(install / "hirsel"), "check", "j/app", "--package-store", str(host.path("packages")),
               "--libraries", host.libraries]
        env = host.base_env | scratch_xdg(host.path("cache"), host.path("state"))
        return subprocess.run(cmd, cwd=host.root, env=env, text=True, capture_output=True)

    res = installed_check("jwtplace.static")
    if res.returncode != 0:
        raise AssertionError(f"static jwtbind check failed: {res.stdout}{res.stderr}")
    for src_key, check_kind in (("jwtplace.remote", "jwtplace-net"), ("jwtplace.mac", "jwtplace-secret")):
        res = installed_check(src_key)
        law_bytes("pkgp-check", check_kind, stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    print("package_l41_static_jwt_place_reaches_no_net_or_secret: PASS", flush=True)

    # 14. lang_7_names_the_other_file_and_the_dependency_module
    host = make_host("pkg-lang7")
    write(host.path("w/hirsel.hcfg"), law("pkgp-file", "lang7.ws.hcfg"))
    write(host.path("w/x11/hirsel.hcfg"), law("pkgp-file", "lang7.x11.hcfg"))
    write(host.path("w/x11/wire.hirsel"), law("pkgp-file", "lang7.wire.hirsel"))
    write(host.path("w/x11/x11.hirsel"), law("pkgp-file", "lang7.x11.hirsel"))
    write(host.path("w/app/hirsel.hcfg"), law("pkgp-file", "lang7.app.hcfg"))
    write(host.path("w/app/main.hirsel"), law("pkgp-file", "lang7.app.main"))
    write(host.path("w/app/extra.hirsel"), law("pkgp-file", "lang7.app.extra"))
    write(host.path("w/app/main_law.hirsel"), law("pkgp-file", "lang7.app.law"))
    res = host.cli("check", "w/app")
    law_bytes("pkgp-check", "lang7", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    print("lang_7_names_the_other_file_and_the_dependency_module: PASS", flush=True)

    # 15. hirsel_test_forwards_host_registry_check_settings_to_compiler_grant
    host = make_host("pkg-guest-test-settings")
    write(host.path("guest_test/hirsel.hcfg"), law("pkgp-file", "guest_test.hcfg"))
    write(host.path("guest_test/main.hirsel"), law("pkgp-file", "guest_test.main"))
    host.cli_pass(
        "test", "--all", "guest_test", "--source-core", "--backend", "direct",
        "--set", "host.registry.check.cpu_seconds=20",
        "--set", "host.registry.check.wall_ms=20000",
        "--set", "host.registry.check.memory_bytes=536870912",
        "--set", "host.registry.check.raw_bytes=4096",
    )
    res = host.cli(
        "test", "--all", "guest_test", "--source-core", "--backend", "direct",
        "--set", "host.registry.check.cpu_seconds=0",
    )
    law_bytes("pkgp-check", "guest-test-zero-cpu", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    host.assert_empty_store()
    print("hirsel_test_forwards_host_registry_check_settings_to_compiler_grant: PASS", flush=True)


def run_workspace_locks(law, law_bytes, make_host) -> None:
    # 1. package_l2_stale_locks_are_diffs_of_canonical_rows
    host = make_host("wlock-l2-stale")
    setup_fixture_json(law, host)
    for archive in ("jx", "jy"):
        write_bytes(host.path(f"app/vendor/{archive}.hpkg"), host.path(f"vendor/{archive}.hpkg").read_bytes())
    write(host.path("app/main.hirsel"), law("arch-file", "app.main"))
    lock_path = host.path("app/hirsel.lock")

    write(host.path("app/hirsel.hcfg"), law("wlock-file", "l2.app.jx.hcfg"))
    host.cli_pass("lock", "app")
    retired = law("wlock-file", "l2.retired")
    write(lock_path, retired)
    for cli_args in (("check", "app", "--frozen"), ("check", "app"), ("lock", "app")):
        res = host.cli(*cli_args)
        law_bytes("wlock-check-refuse", "l2-retired", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
        law_bytes("arch-check-bytes-eq", stdin=frame_strs(lock_path.read_text(), retired))
    lock_path.unlink()
    host.cli_pass("lock", "app")
    original = law("wlock-file", "l2.lock.jx")
    law_bytes("arch-check-bytes-eq", stdin=frame_strs(lock_path.read_text(), original))

    write(host.path("app/hirsel.hcfg"), law("wlock-file", "l2.app.jy.hcfg"))
    res = host.cli("check", "app", "--locked")
    law_bytes("wlock-check-refuse", "l2-stale", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    law_bytes("arch-check-bytes-eq", stdin=frame_strs(lock_path.read_text(), original))
    ordinary = host.cli("check", "app")
    law_bytes("wlock-check-l2-ordinary", stdin=frame_strs(str(ordinary.returncode), ordinary.stdout, ordinary.stderr))
    law_bytes("arch-check-bytes-eq", stdin=frame_strs(lock_path.read_text(), law("wlock-file", "l2.lock.jy")))

    write(host.path("work/hirsel.hcfg"), law("wlock-file", "l2.ws.hcfg"))
    write(host.path("work/app/hirsel.hcfg"), law("wlock-file", "l2.ws.app.hcfg"))
    write(host.path("work/app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("work/util/util.hirsel"), law("wlock-file", "one.hirsel"))
    for archive in ("jx", "jy"):
        write_bytes(host.path(f"work/vendor/{archive}.hpkg"), host.path(f"vendor/{archive}.hpkg").read_bytes())
    write(host.path("work/util/hirsel.hcfg"), law("wlock-file", "l2.ws.util.jx.hcfg"))
    host.cli_pass("lock", "work")
    write(host.path("work/util/hirsel.hcfg"), law("wlock-file", "l2.ws.util.jy.hcfg"))
    res = host.cli("check", "work/app", "--locked")
    law_bytes("wlock-check-refuse", "l2-stale", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    print("package_l2_stale_locks_are_diffs_of_canonical_rows: PASS", flush=True)

    # 2. package_l1_diamond_and_major_identity
    host = make_host("wlock-l1-diamond")
    setup_fixture_json(law, host)
    write(host.path("work/hirsel.hcfg"), law("wlock-file", "l1.ws.hcfg"))
    write(host.path("work/app/hirsel.hcfg"), law("wlock-file", "l1.app.hcfg"))
    write(host.path("work/app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("work/a/hirsel.hcfg"), law("wlock-file", "l1.a.hcfg"))
    write(host.path("work/a/a.hirsel"), law("wlock-file", "one.hirsel"))
    write(host.path("work/b/hirsel.hcfg"), law("wlock-file", "l1.b.jy.hcfg"))
    write(host.path("work/b/b.hirsel"), law("wlock-file", "one.hirsel"))
    for archive in ("jx", "jy"):
        write_bytes(host.path(f"work/vendor/{archive}.hpkg"), host.path(f"vendor/{archive}.hpkg").read_bytes())
    res = host.cli("check", "work/app")
    law_bytes("wlock-check-refuse", "l1-diamond", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("work/hirsel.lock").exists():
        raise AssertionError("work/hirsel.lock must not exist after diamond refusal")

    write(host.path("work/b/hirsel.hcfg"), law("wlock-file", "l1.b.jx.hcfg"))
    host.cli_pass("check", "work/app")
    law_bytes("wlock-check-l1-lock", "single", stdin=host.path("work/hirsel.lock").read_bytes())

    write(host.path("j2/hirsel.hcfg"), law("wlock-file", "l1.j2.hcfg"))
    write(host.path("j2/json.hirsel"), law("arch-file", "jy.hirsel"))
    j2_pin = host.cli_pass("pack", "j2", "--output", "work/vendor/j2.hpkg", store="fixtures").strip().rsplit(" ", 1)[1]
    write(host.path("work/b/hirsel.hcfg"), law("wlock-file", "l1.b.j2.hcfg", j2_pin))
    host.cli_pass("check", "work/app")
    law_bytes("wlock-check-l1-lock", "both", stdin=host.path("work/hirsel.lock").read_bytes())
    print("package_l1_diamond_and_major_identity: PASS", flush=True)

    # 3. package_l3_frozen_does_not_open_an_archive
    host = make_host("wlock-l3-frozen")
    pkg_x, _ = setup_fixture_json(law, host)
    write(host.path("app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("app/hirsel.hcfg"), law("wlock-file", "l3.app.url.hcfg"))
    host.cli_pass("lock", "app", store="fixtures")
    res = host.cli("check", "app", "--frozen")
    law_bytes("wlock-check-refuse", "l3-url-missing", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    host.assert_empty_store()
    encoded_x = package_entry_path(host.path("fixtures"), pkg_x).read_bytes()
    damaged_x = law_bytes("wlock-flip-first-byte", stdin=encoded_x)
    pkg_store_entry = package_entry_path(host.path("packages"), pkg_x)
    write_bytes(pkg_store_entry, damaged_x)
    res = host.cli("check", "app", "--frozen")
    law_bytes("wlock-check-refuse", "l3-url-damaged", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    pkg_store_entry.unlink()
    pkg_store_entry.parent.rmdir()

    write(host.path("app/hirsel.hcfg"), law("wlock-file", "l3.app.arch.hcfg"))
    archive = host.path("app/vendor/jx.hpkg")
    write_bytes(archive, host.path("vendor/jx.hpkg").read_bytes())
    host.cli_pass("lock", "app", store="fixtures")
    host.cli_pass("check", "app", "--locked", store="third-store")
    law_bytes(
        "arch-check-bytes-eq",
        stdin=frame_bytes(package_entry_path(host.path("third-store"), pkg_x).read_bytes(), encoded_x),
    )

    archive.unlink()
    os.mkfifo(archive, 0o600)
    started = threading.Event()
    opened = threading.Event()

    def fifo_writer() -> None:
        started.set()
        fd = os.open(archive, os.O_WRONLY)
        try:
            opened.set()
        finally:
            os.close(fd)

    writer = threading.Thread(target=fifo_writer, daemon=True)
    writer.start()
    started.wait()
    res = host.cli("check", "app", "--frozen")
    touched = opened.is_set()
    if not touched:
        reader_fd = os.open(archive, os.O_RDONLY | os.O_NONBLOCK)
        try:
            opened.wait(timeout=5.0)
        finally:
            os.close(reader_fd)
    writer.join(timeout=5.0)
    if writer.is_alive():
        raise AssertionError("fifo writer thread did not finish")
    law_bytes("wlock-check-refuse", "l3-arch-missing", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if touched:
        raise AssertionError("--frozen opened archive FIFO")
    host.assert_empty_store()
    print("package_l3_frozen_does_not_open_an_archive: PASS", flush=True)

    # 4. package_l10_coalesced_member_keeps_the_published_obligation
    host = make_host("wlock-l10-coalesced")
    setup_fixture_json(law, host)
    write(host.path("work/hirsel.hcfg"), law("wlock-file", "l10.ws.hcfg"))
    write(host.path("work/app/main.hirsel"), law("arch-file", "app.main"))
    for archive in ("jx", "jy"):
        write_bytes(host.path(f"work/vendor/{archive}.hpkg"), host.path(f"vendor/{archive}.hpkg").read_bytes())
    write(host.path("work/json/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("work/json/json.hirsel"), law("arch-file", "jx.hirsel"))
    write(host.path("work/app/hirsel.hcfg"), law("wlock-file", "l10.app.jx.hcfg"))
    host.cli_pass("lock", "work")
    lock_path = host.path("work/hirsel.lock")
    original = law("wlock-file", "l10.lock.original")
    law_bytes("arch-check-bytes-eq", stdin=frame_strs(lock_path.read_text(), original))

    write(host.path("work/json/hirsel.hcfg"), law("arch-file", "jy.hcfg"))
    write(host.path("work/json/json.hirsel"), law("arch-file", "jy.hirsel"))
    write(host.path("work/app/hirsel.hcfg"), law("wlock-file", "l10.app.jy.hcfg"))
    res = host.cli("check", "work/app", "--locked")
    law_bytes("wlock-check-refuse", "l10-stale-ver-root", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    law_bytes("arch-check-bytes-eq", stdin=frame_strs(lock_path.read_text(), original))

    write(host.path("work/json/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("work/json/json.hirsel"), law("arch-file", "jx.hirsel"))
    write(host.path("work/app/hirsel.hcfg"), law("wlock-file", "l10.app.path.hcfg"))
    res = host.cli("check", "work/app", "--locked")
    law_bytes("wlock-check-refuse", "l10-stale-root-none", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    law_bytes("arch-check-bytes-eq", stdin=frame_strs(lock_path.read_text(), original))
    print("package_l10_coalesced_member_keeps_the_published_obligation: PASS", flush=True)

    # 5. package_l11_store_hits_validate_every_incoming_edge
    host = make_host("wlock-l11-store-hits")
    write(host.path("jx/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("jx/json.hirsel"), law("arch-file", "jx.hirsel"))
    host.cli_pass("pack", "jx", "--output", "jx.hpkg")
    write(host.path("app/main.hirsel"), law("arch-file", "app.main"))
    for slot in ("l11.app.store.hcfg", "l11.app.both.hcfg"):
        write(host.path("app/hirsel.hcfg"), law("wlock-file", slot))
        res = host.cli("lock", "app")
        law_bytes("wlock-check-refuse", "l11-wrong-pkg", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if host.path("app/hirsel.lock").exists():
        raise AssertionError("app/hirsel.lock must not exist after L11 refusal")
    print("package_l11_store_hits_validate_every_incoming_edge: PASS", flush=True)

    # 6. inspect_reads_a_package_archive_and_a_named_dependency
    host = make_host("wlock-inspect")
    write(host.path("jx/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("jx/json.hirsel"), law("arch-file", "jx.hirsel"))
    host.cli_pass("pack", "jx", "--output", "vendored.hpkg", store="fixtures")
    write(host.path("hirsel.hcfg"), law("wlock-file", "insp.app.hcfg"))
    write(host.path("main.hirsel"), law("arch-file", "app.main"))
    for cli_args in (("inspect", "vendored.hpkg", "--interface"), ("inspect", "json")):
        out = host.cli_pass(*cli_args)
        law_bytes("wlock-check-inspect", stdin=out.encode("utf-8"))
    print("inspect_reads_a_package_archive_and_a_named_dependency: PASS", flush=True)

    # 7. check_reports_definition_count_on_a_request_hit
    host = make_host("wlock-hit-count")
    write(host.path("app/hirsel.hcfg"), law("wlock-file", "hit.app.hcfg"))
    write(host.path("app/main.hirsel"), law("wlock-file", "hit.main.hirsel"))
    core_product = str(host.path("core-product"))
    for _ in range(2):
        out = host.cli_pass("check", "app", "--core-product", core_product)
        law_bytes("wlock-check-hit", stdin=out.encode("utf-8"))
    print("check_reports_definition_count_on_a_request_hit: PASS", flush=True)


