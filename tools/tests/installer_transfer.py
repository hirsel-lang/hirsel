"""Check the published archive transfer with an isolated, served network."""

from pathlib import Path
import sys
import tempfile
from unittest.mock import patch

import installer_download as install
from installer_resolver import package_inputs


def transfer(driver, root):
    units = [("cli_generation", "generation"), ("hirsel_install", "installer"),
             ("hirsel_install_download", "installer"), ("installer_resolver", "main"),
             ("installer_transfer_laws", "main")]
    sources = root / "sources"
    sources.mkdir()
    for stem, _ in units:
        name = f"{stem}.hirsel"
        (sources / name).symlink_to(install.SOURCES / name)
    for path, module, data in package_inputs(install.ROOT / "core/hosts/resolver"):
        if module == "manifest":
            continue
        assert module == "resolver_host" and path.suffix == ".hirsel", (path, module)
        with (sources / path.name).open("xb") as unit:
            unit.write(data)
        units.append((path.stem, "main"))
    with patch.object(install, "SOURCES", sources):
        binary = install.build(driver, root, units, 'Dir("."), Stdout, Clock, Random, Tasks',
                               client=install.ROOT / "core/net_client")
    work = root / "cold"
    work.mkdir()
    prefixes = {}
    for path in (work / "partial", work / "proxied"):
        path.write_bytes(b"a")
        prefixes[path] = path.stat().st_ino
    run = install.offline(binary, work)
    assert (run.returncode, run.stdout, run.stderr) == (0, b"verified transfer\n", b""), run
    for path, inode in prefixes.items():
        assert path.stat().st_ino == inode and path.read_bytes() == b"abc"
    assert not (work / "home").exists()
    print("Address change and CONNECT refusal preserved the prefix. Direct and proxied resumes verified.")


if __name__ == "__main__":
    compiler, runtime, libraries = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])
    flags = ["--backend", "direct", "--runtime", runtime, "--libraries", libraries,
             "--source-core", "--source-std"]
    with tempfile.TemporaryDirectory() as tmp:
        transfer((compiler, flags), Path(tmp))
