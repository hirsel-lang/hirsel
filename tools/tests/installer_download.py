"""Run checked installer consumer laws with a development compiler and synthetic inputs."""

import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SOURCES = ROOT / "tools/self-hosting"
TAG = "v1.2.3"
TARGET = "x86_64-unknown-linux-gnu"
NAME = f"hirsel-{TAG}-{TARGET}.tar.gz"


def build(driver, root, units, grants):
    package = root / "consumer"
    package.mkdir()
    rows = []
    for stem, module in units:
        file = f"{stem}.hirsel"
        shutil.copyfile(SOURCES / file, package / file)
        rows.append(f'("{file}", "{module}")')
    (package / "hirsel.hcfg").write_text(f"""pkg_v1.Package(
    name: "local/install_consumer", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [{", ".join(rows)}],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("main"), grants: Some([{grants}]))),
    build: Some(Build(root_limit: Some(134217728))),
)
""")
    binary = root / "install-consumer"
    subprocess.run([driver, "build", package, "--backend", "cranelift", "-o", binary],
                   env=dict(os.environ, HIRSEL_HOME=str(root / "compiler-home")), check=True)
    return binary


def offline(binary, work, *args):
    trace = work.parent / "trace"
    cmd = ["bwrap", "--unshare-net", "--die-with-parent", "--clearenv", "--proc", "/proc",
           "--dev", "/dev", "--tmpfs", "/tmp", "--setenv", "HOME", "/tmp",
           "--setenv", "HIRSEL_HOME", "/work/home", "--bind", work, "/work", "--chdir", "/work",
           "--ro-bind", binary, "/install-consumer", "--ro-bind", "/usr/bin/strace", "/strace"]
    for path in ("/lib", "/lib64", "/usr/lib", "/etc/ld.so.cache"):
        if Path(path).exists():
            cmd.extend(["--ro-bind", path, path])
    trace.touch()
    cmd.extend(["--bind", trace, "/trace", "--", "/strace", "-qq", "-f",
                "-e", "trace=network,execve,execveat", "-o", "/trace", "/install-consumer", *args])
    run = subprocess.run(cmd, capture_output=True)
    lines = trace.read_text().splitlines()
    calls = [line for line in lines if re.search(r"execve(at)?\(", line)]
    assert len(calls) == 1 and 'execve("/install-consumer"' in calls[0], (calls, run.stderr)
    assert not any("AF_INET" in line or "connect(" in line for line in lines), lines
    return run


def retained(driver, root):
    binary = build(driver, root, [("cli_generation", "generation"), ("hirsel_install", "installer"),
                                  ("hirsel_install_retained_laws", "main")], 'Dir("."), Stdout')
    work = root / "empty"
    home = work / "home"
    home.mkdir(mode=0o700, parents=True)
    state = home / ".install"
    digest = hashlib.sha256(b"synthetic release bytes").hexdigest()
    lease = state / f"lease-{digest}"
    history = state / f"generation-{hashlib.sha256(TAG.encode()).hexdigest()}.json"
    folder = home / "toolchains" / TAG / TARGET / digest
    receipt = folder / "install-receipt.json"
    owner = "12" * 16

    def check(expected):
        run = offline(binary, work)
        assert (run.returncode, run.stdout, run.stderr) == (0, (expected + "\n").encode(), b""), run

    check("refused retained generation has no managed lease")
    state.mkdir(mode=0o700)
    folder.mkdir(parents=True)
    (folder / "hirsel").write_bytes(b"fixture")
    (state / "owner.json").write_text(json.dumps(dict(v=2, install_id=owner)))
    history.write_text(json.dumps(dict(tag=TAG, archive=digest, inventory="34"*32,
                                       record="56"*32, compiler_leases=True)))
    lease.touch(mode=0o400)
    fields = dict(v=1, product="hirsel", install_id=owner, method="standalone",
                  installed_by="hirsel toolchain", version=TAG[1:], target=TARGET,
                  archive_sha256=digest, prefix="/work/home",
                  path=dict(policy="no-modify", status="skipped"))
    receipt.write_text(json.dumps(fields | dict(install_id="ab"*16)))
    check("refused installer receipt does not bind this installation, generation and host")
    receipt.write_text(json.dumps(fields))
    with lease.open("rb") as collector:
        fcntl.flock(collector, fcntl.LOCK_EX | fcntl.LOCK_NB)
        check("busy")
    check("retained")
    print("retained generation: 3 refusals and managed reuse, no network or child exec", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("driver", type=Path)
    parser.add_argument("case", choices=["retained"])
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        retained(args.driver.resolve(strict=True), Path(tmp))
