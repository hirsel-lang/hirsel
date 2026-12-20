"""Installer hop authority and exclusions for offline and direct executables."""
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from unittest.mock import patch

import installer_download as install

sys.path.insert(0, str(install.SOURCES))
from guest_worker import package_inputs


def without_lookup(image):
    symbols = subprocess.check_output(["readelf", "-Ws", image], text=True)
    names = {line.split()[7].partition("@")[0].lstrip("_") for line in symbols.splitlines()
             if len(line.split()) >= 8 and line.split()[0].rstrip(":").isdigit()}
    assert names, "no ELF symbols examined"
    forbidden = re.compile(r"(?:hs_resolver_(?:start|worker)|(?:hs_)?(?:getaddrinfo|freeaddrinfo)|"
                           r"hirsel_(?:kernel_resolve|resolver_row)_(?:installer|embed|launcher)|"
                           r"getnameinfo|getipnodebyname|gethostby.*|nss_.*gethostby.*|res_n?(?:query|search|send).*)")
    assert not (found := sorted(filter(forbidden.fullmatch, names))), found


def hops(driver, root, client):
    local = root / "hops"
    sources = local / "sources"
    sources.mkdir(parents=True)
    units = [("cli_generation", "generation"), ("hirsel_install", "installer"),
             ("hirsel_install_download", "installer"), ("installer_resolver", "main"),
             ("installer_resolver_laws", "main")]
    for stem, _ in units:
        name = f"{stem}.hirsel"
        (sources / name).symlink_to(install.SOURCES / name)
    for path, module, data in package_inputs(install.ROOT / "core/hosts/resolver"):
        if path == Path("hirsel.hcfg"):
            continue
        assert module == "resolver_host" and path.suffix == ".hirsel", (path, module)
        with (sources / path.name).open("xb") as unit:
            unit.write(data)
        units.append((path.stem, "main"))
    with patch.object(install, "SOURCES", sources):
        binary = install.build(driver, local, units, "Stdout, Clock, Random, Tasks", client=client)
    work = local / "cold"
    work.mkdir()
    run = install.offline(binary, work)
    assert (run.returncode, run.stdout, run.stderr) == (0, b"installer hops accepted\n", b""), run
    assert not list(work.iterdir())
    print("checked published, redirect, rolling and mirror lookup scopes with served Net", flush=True)


def check(driver, root, client):
    hops(driver, root, client)
    local = root / "offline"
    local.mkdir()
    binary = install.download_binary(driver, local, client)
    without_lookup(binary)
    work = local / "cold"
    work.mkdir()
    (work / "input").write_bytes(install.BODY)
    run = install.offline(binary, work, "supplied", "input", str(len(install.BODY)), install.SHA)
    assert (run.returncode, run.stdout, run.stderr) == (0, b"accepted\n", b""), run
    assert (work / "staging").read_bytes() == install.BODY
    assert not (work / "home").exists()
    print("offline supplied archive staged without a resolver, network or child exec", flush=True)

    direct = root / "direct"
    direct.mkdir()
    binary = install.build(driver, direct, [("cli_generation", "generation"), ("hirsel_install", "installer"),
                           ("hirsel_install_download", "installer"), ("hirsel_install_download_laws", "main")],
                           'Dir("."), Stdout, Clock, Random, Tasks, Net(Resolve("localhost"))', client=client)
    without_lookup(binary)
    work = direct / "cold"
    work.mkdir()
    run = install.offline(binary, work)
    expected = b"not started: grant `net` needs the launcher's resolver; start it with `hirsel launcher run IMAGE`\n"
    assert (run.returncode, run.stdout, run.stderr) == (103, b"", expected), run
    assert not list(work.iterdir())
    print("ordinary direct Resolve entry refused before user code with status 103", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        compiler, runtime = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])
        flags = ["--backend", "direct", "--runtime", runtime,
                 "--libraries", install.ROOT / "core", "--source-core", "--source-std"]
        check((compiler, flags), Path(tmp), install.ROOT / "core/net_client")
