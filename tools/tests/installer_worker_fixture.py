"""Worker, launcher tagged discovery and offline qualification fixture suite."""

import hashlib
import http.client
import json
import os
import selectors
import socket
import ssl
import subprocess

from installer_catalog_fixture import (
    COMMIT,
    TARGET,
    build_synthetic_authority,
    make_channels,
    make_host_row,
    make_pointer,
    make_record,
    pub_bytes,
)
from loopback_peer import owned_by


def run_worker_suite(install, driver, root, client):
    units = [
        ("cli_generation", "generation"),
        ("hirsel_install", "installer"),
        ("hirsel_install_download", "installer"),
        ("hirsel_install_provenance", "provenance"),
        ("hirsel_install_statements", "catalog"),
        ("hirsel_install_catalog", "catalog"), ("hirsel_install_online", "catalog"),
        ("hirsel_install_worker", "worker"),
        ("hirsel_install_worker_laws", "main"),
    ]
    off_dir = root / "worker-off"
    off_dir.mkdir()
    off_bin = install.build(driver, off_dir, units, 'Dir("."), Stdout', "offline", client)

    work = root / "worker-local"
    cat = work / "catalog"
    (cat / "records").mkdir(parents=True)
    (cat / "tags").mkdir(parents=True)
    cache = work / "cache"
    (cache / "tags").mkdir(parents=True)
    assets = work / "assets"
    assets.mkdir()
    state = work / "state"
    state.mkdir()

    def run_off(args, expected, ok=False):
        r = install.offline(off_bin, work, *args)
        assert (r.returncode, r.stdout, r.stderr) == (0 if ok else 1, (expected + "\n").encode(), b""), r

    run_off(["unit"], "unit ok", ok=True)

    auth = build_synthetic_authority(install.SHA, len(install.BODY), install.LAUNCHER_SHA)
    (work / "root.pub").write_bytes(pub_bytes(auth["root"]))
    (cat / "keys.json").write_bytes(auth["keys_env"])

    rec1, d1 = auth["rec1"]
    rec2, d2 = auth["rec2"]
    rec_mod, d_mod = auth["rec_mod"]
    (cat / "records" / f"{d1}.json").write_bytes(rec1)
    (cat / "records" / f"{d2}.json").write_bytes(rec2)
    (cat / "tags" / "v1.2.3.json").write_bytes(rec2)
    (cat / "channels.json").write_bytes(make_channels(stable=auth["ptr_stable"], latest=auth["ptr_latest"]))

    # Pre-release and latest-core fallback records for tagged discovery.
    row_pre = make_host_row("v1.4.0-pre", TARGET, install.SHA, len(install.BODY), install.LAUNCHER_SHA)
    rec_pre, d_pre = make_record(auth["rec_key"], "v1.4.0-pre", [row_pre], release_class="pre")
    (cat / "tags" / "v1.4.0-pre.json").write_bytes(rec_pre)
    row_rc = make_host_row("v2.0.0-rc.1", TARGET, install.SHA, len(install.BODY), install.LAUNCHER_SHA)
    rec_rc, d_rc = make_record(auth["rec_key"], "v2.0.0-rc.1", [row_rc], release_class="pre")
    (cat / "tags" / "v2.0.0-rc.1.json").write_bytes(rec_rc)
    (cat / "records" / f"{d_rc}.json").write_bytes(rec_rc)
    ptr_rc = make_pointer(auth["ptr_key"], "latest", "v2.0.0-rc.1", d_rc, sequence=4)

    # Qualification --as-worker checks (offline under bwrap --unshare-net).
    (assets / install.LAUNCHER_NAME).write_bytes(install.LAUNCHER_BODY)
    (assets / f"{install.NAME}.attestation.json").write_text(json.dumps(dict(sha256=install.SHA, commit=COMMIT)))
    run_off(["qualify-worker", "1766050000", "-", "install", "--check", "--asset-base", "file:///assets"],
            f"available 1 v1.2.3 {install.NAME}", ok=True)
    run_off(["qualify-worker", "1766050000", "-", "install", "--dry-run", "--asset-base", "file:///assets"],
            f"planned 0 v1.2.3 {install.NAME}", ok=True)

    # Prior default matching via same_release (identical and schema 3 append) vs different default refused.
    (state / f"record-{d1}.json").write_bytes(rec1)
    (state / f"record-{d1}.tag").write_text(json.dumps("v1.2.3"))
    (state / f"record-{d_mod}.json").write_bytes(rec_mod)
    (state / f"record-{d_mod}.tag").write_text(json.dumps("v1.2.3"))
    run_off(["qualify-worker", "1766050000", d1, "install", "--check", "--version", "v1.2.3"],
            f"current 0 v1.2.3 {install.NAME}", ok=True)
    run_off(["qualify-worker", "1766050000", d_mod, "install", "--check", "--version", "v1.2.3"],
            "integrity prefix already has another default")

    # Local attestation failure blocks qualification.
    (assets / f"{install.NAME}.attestation.json").write_text(json.dumps(dict(sha256=install.SHA, commit="f" * 40)))
    run_off(["qualify-worker", "1766050000", "-", "install", "--check", "--asset-base", "file:///assets"],
            "integrity no accepted build attestation")

    # Tagged compiler discovery: offline refused, cached 0 remote calls, -pre discovery, latest fallback + leased.
    run_off(["tagged", "1", "2", "3", "offline"], "missing")
    (cache / "tags" / "v1.2.3.json").write_bytes(rec2)
    run_off(["tagged", "1", "2", "3", "online"], "v1.2.3 0", ok=True)
    run_off(["tagged", "1", "4", "0", "online"], "v1.4.0-pre 2", ok=True)
    (cat / "channels.json").write_bytes(make_channels(stable=auth["ptr_stable"], latest=ptr_rc))
    run_off(["tagged", "2", "0", "0", "online"], "v2.0.0-rc.1 5", ok=True)
    run_off(["tagged", "3", "0", "0", "online"], "missing")

    # Leased retained generation via discover_tagged_compiler + installer.retained.
    home = work / "home"
    inst = home / ".install"
    inst.mkdir(mode=0o700, parents=True)
    owner = "12" * 16
    (inst / "owner.json").write_text(json.dumps(dict(v=2, install_id=owner)))
    # The image digest is chosen here, not derived: the entry must return exactly this row's sha256.
    image = "56" * 32
    inventory = json.dumps([dict(path="lib", kind="directory"),
                            dict(path="hirsel", kind="file", executable=73, sha256=image)]).encode()
    (inst / "inventories").mkdir(mode=0o700)
    inventory_file = inst / "inventories" / f"{install.SHA}.json"
    inventory_file.write_bytes(inventory)
    history = inst / f"generation-{hashlib.sha256(b'v1.2.3').hexdigest()}.json"
    history.write_text(json.dumps(dict(tag="v1.2.3", archive=install.SHA,
                                       inventory=hashlib.sha256(inventory).hexdigest(),
                                       record=d2, compiler_leases=True)))
    (inst / f"lease-{install.SHA}").touch(mode=0o400)
    folder = home / "toolchains" / "v1.2.3" / TARGET / install.SHA
    folder.mkdir(parents=True)
    (folder / "install-receipt.json").write_text(json.dumps(dict(
        v=1, product="hirsel", install_id=owner, method="standalone",
        installed_by="hirsel toolchain", version="1.2.3", target=TARGET,
        archive_sha256=install.SHA, prefix="/work/home",
        path=dict(policy="no-modify", status="skipped"),
    )))
    run_off(["tagged", "1", "2", "3", "leased"],
            f"leased v1.2.3 0 /work/home/toolchains/v1.2.3/{TARGET}/{install.SHA}/hirsel {image}", ok=True)
    # A generation installed from another signed record of the same tag is not this release.
    good_history = history.read_text()
    history.write_text(json.dumps(dict(tag="v1.2.3", archive=install.SHA,
                                       inventory=hashlib.sha256(inventory).hexdigest(),
                                       record=d1, compiler_leases=True)))
    run_off(["tagged", "1", "2", "3", "leased"], "integrity generation history names another record")
    history.write_text(good_history)
    # An inventory edited after install no longer hashes to the history's digest.
    inventory_file.write_bytes(inventory.replace(image.encode(), b"78" * 32))
    run_off(["tagged", "1", "2", "3", "leased"], "integrity generation inventory changed")
    # A hirsel row without execute bits is no image to run.
    plain = json.dumps([dict(path="hirsel", kind="file", executable=0, sha256=image)]).encode()
    inventory_file.write_bytes(plain)
    history.write_text(json.dumps(dict(tag="v1.2.3", archive=install.SHA,
                                       inventory=hashlib.sha256(plain).hexdigest(),
                                       record=d2, compiler_leases=True)))
    run_off(["tagged", "1", "2", "3", "leased"], "integrity generation inventory hirsel image is not executable")
    # Installed-state cache (`.install/tag-<sha256(tag)>.json` -> `record-<d>.json`, as the Rust
    # installer writes them): a selected record is found with no remote call; another signed record
    # of the same tag under that name (payload digest differs), or a selection naming a missing
    # record, is refused.
    tag_file = inst / f"tag-{hashlib.sha256(b'v1.2.3').hexdigest()}.json"
    tag_file.write_text(json.dumps(d2) + "\n")
    record_file = inst / f"record-{d2}.json"
    record_file.write_bytes(rec2)
    run_off(["tagged", "1", "2", "3", "state"], "v1.2.3 0", ok=True)
    record_file.write_bytes(rec_mod)
    run_off(["tagged", "1", "2", "3", "state"], f"integrity cached release record {d2} changed")
    record_file.unlink()
    run_off(["tagged", "1", "2", "3", "state"], f"integrity missing cached release record {d2}")
    tag_file.unlink()
    print("worker & qualification offline: CLI guards, bootstrap same_release, tagged discovery and lease verified", flush=True)

    # Online HTTPS worker bootstrap: catalog on first, --asset-base overrides HIRSEL_DOWNLOAD_BASE (hits other, not first).
    peer, roots = install.loopback(root)
    on_dir = root / "worker-on"
    on_dir.mkdir()
    digest = hashlib.sha256(roots).hexdigest()
    grants = f'''Dir("."), Stdout, Clock, Random, Tasks,
        Net(Connect(cidr: "127.0.0.1/32", first_port: 1024, last_port: 65535)),
        Net(Tls("127.0.0.1 1024-65535 Roots=sha256:{digest}"))'''
    on_bin = install.build(driver, on_dir, units, grants, "main", client)
    wwork = root / "worker-net"
    wwork.mkdir()
    (wwork / "ca.pem").write_bytes(roots)
    (wwork / "root.pub").write_bytes(pub_bytes(auth["root"]))

    with socket.create_server(("127.0.0.1", 0)) as first, socket.create_server(("127.0.0.1", 0)) as other:
        cat_base = install.origin(first) + "/releases/v2"
        env_base = install.origin(first) + "/unused-env"
        flag_base = install.origin(other) + "/mirror"
        ch_bytes = make_channels(stable=auth["ptr_stable"], latest=auth["ptr_latest"])
        script = [
            (first, "/releases/v2/keys.json", install.reply(200, auth["keys_env"])),
            (first, "/releases/v2/channels.json", install.reply(200, ch_bytes)),
            (first, f"/releases/v2/records/{d1}.json", install.reply(200, rec1)),
            (other, f"/mirror/v1.2.3/{install.LAUNCHER_NAME}", install.reply(200, install.LAUNCHER_BODY)),
            (other, f"/mirror/v1.2.3/{install.NAME}", install.reply(200, install.BODY)),
        ]
        trace = []
        env = {"HOME": str(wwork), "HIRSEL_HOME": str(wwork / "home")}
        with subprocess.Popen([on_bin, cat_base, env_base, flag_base], cwd=wwork, env=env,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child, \
                selectors.DefaultSelector() as events:
            with os.fdopen(os.pidfd_open(child.pid), "rb") as done:
                events.register(done, selectors.EVENT_READ)
                for listener in (first, other):
                    events.register(listener, selectors.EVENT_READ)
                while True:
                    ready = [key.fileobj for key, _ in events.select()]
                    if ready == [done]:
                        break
                    for listener in ready:
                        if listener is done:
                            continue
                        conn, _ = listener.accept()
                        with conn:
                            assert len(trace) < len(script), ("unexpected connection", trace)
                            wanted, path, response = script[len(trace)]
                            assert listener is wanted, (path, trace)
                            assert owned_by(child.pid, conn), "unexpected loopback peer"
                            with peer.wrap_socket(conn, server_side=True) as tls:
                                with tls.makefile("rb") as stream:
                                    line = stream.readline()
                                    headers = http.client.parse_headers(stream)
                                trace.append((line, list(headers.items())))
                                assert line == f"GET {path} HTTP/1.1\r\n".encode(), trace
                                assert headers.get_all("Authorization", []) == [], trace
                                try:
                                    tls.sendall(response)
                                    tls.unwrap().close()
                                except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
                                    pass
            out, err = child.communicate()
            assert (child.returncode, out, err) == (0, b"bootstrapped v1.2.3\n", b""), (
                trace, child.returncode, out, err)
            assert len(trace) == len(script), trace
        assert (wwork / "partial").read_bytes() == install.BODY
    print("worker online: catalog + --asset-base override + launcher image + archive download verified", flush=True)

    # Served-Net integration with Runtime 9890's installer_parent(OfflineInstaller | OnlineInstaller).
    pdir = root / "worker-parent"
    psrc = pdir / "sources"
    psrc.mkdir(parents=True)
    punits = [
        ("cli_generation", "generation"),
        ("hirsel_install", "installer"),
        ("hirsel_install_download", "installer"),
        ("hirsel_install_statements", "catalog"),
        ("hirsel_install_catalog", "catalog"), ("hirsel_install_online", "catalog"),
        ("hirsel_install_worker", "worker"),
        ("installer_resolver", "main"),
        ("hirsel_install_parent_laws", "main"),
    ]
    for stem, _ in punits:
        name = f"{stem}.hirsel"
        (psrc / name).symlink_to(install.SOURCES / name)
    for stem in ("broker", "worker", "client", "ceiling", "stream"):
        name = f"{stem}.hirsel"
        (psrc / name).symlink_to(install.ROOT / "core/hosts/resolver" / name)
        punits.append((stem, "main"))
    old_sources = install.SOURCES
    try:
        install.SOURCES = psrc
        pbin = install.build(driver, pdir, punits,
                             'Stdout, Env(["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", '
                             '"NO_PROXY", "no_proxy"]), Clock, Random, Tasks', client=client)
    finally:
        install.SOURCES = old_sources
    pwork = pdir / "cold"
    pwork.mkdir()
    prun = install.offline(pbin, pwork)
    assert (prun.returncode, prun.stdout, prun.stderr) == (0, b"installer parent scopes verified\n", b""), prun
    # The proxy_env mixed case end to end: github.com (archive and launcher first hops) goes through
    # proxy.test:8080, NO_PROXY sends the release-assets redirect direct. Peers are hand-derived.
    prun = install.offline(pbin, pwork, env={"HTTPS_PROXY": "http://proxy.test:8080",
                                             "NO_PROXY": "release-assets.githubusercontent.com"})
    assert (prun.returncode, prun.stdout, prun.stderr) == (
        0, b"proxied proxy.test:8080 proxy.test release-assets.githubusercontent.com\n"
           b"installer parent scopes verified\n", b""), prun
    print("worker parent scopes: OfflineInstaller, OnlineInstaller(Tagged|Rolling|Mirror) and "
          "env-selected ProxiedInstaller verified", flush=True)

    # Trusted online proxy_from_env binding: direct, NO_PROXY bypass, and fail-closed on malformed proxy.
    xdir = root / "worker-proxy"
    xdir.mkdir()
    xbin = install.build(
        driver, xdir, units,
        'Stdout, Env(["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "NO_PROXY", "no_proxy"])',
        "proxy_env", client,
    )
    xwork = xdir / "cold"
    xwork.mkdir()
    def run_proxy(extra_env):
        cmd = ["bwrap", "--unshare-net", "--die-with-parent", "--clearenv", "--proc", "/proc",
               "--dev", "/dev", "--tmpfs", "/tmp", "--bind", xwork, "/work", "--chdir", "/work",
               "--ro-bind", xbin, "/bin-under-test"]
        for path in ("/lib", "/lib64", "/usr/lib", "/etc/ld.so.cache"):
            if os.path.exists(path):
                cmd.extend(["--ro-bind", path, path])
        for k, v in extra_env.items():
            cmd.extend(["--setenv", k, v])
        cmd.append("/bin-under-test")
        return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True)
    assert run_proxy({}).stdout == b"direct\n"
    assert run_proxy({"HTTPS_PROXY": "http://127.0.0.1:8080", "NO_PROXY": "github.com"}).stdout == b"bypass-gh 127.0.0.1:8080\n"
    assert run_proxy({"HTTPS_PROXY": "socks5://127.0.0.1:1080"}).stdout == b"refused invalid\n"
    assert run_proxy({"HTTPS_PROXY": "http://127.0.0.1:notaport"}).stdout == b"refused invalid\n"
    print("worker proxy env: direct, NO_PROXY re-evaluation, and fail-closed refusal verified", flush=True)
