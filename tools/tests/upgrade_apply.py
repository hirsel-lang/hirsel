#!/usr/bin/env python3
"""Public apply-path laws: the signed launcher, its worker and pre-launcher prefixes."""
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "toolchain-dist/fixtures"))
from tools.compiler_cycle.session import SessionV1Client
from upgrade_launcher import resident_check, signed_launcher_law
from product import host_target, load

A, B, C = "1.0.0", "1.1.0-rc.10", "1.1.0"


def concurrent_project_launches(root, launcher):
    bin_dir = root / "bin"
    bin_dir.mkdir()
    shutil.copyfile(launcher, bin_dir / "hirsel").chmod(0o755)
    env = dict(HOME=str(root), HIRSEL_HOME=str(root / "manager"), PATH=str(bin_dir))

    def launch(version):
        checkout = root / f"checkout-{version}"
        product = root / f"compiler-{version}"
        checkout.mkdir()
        product.mkdir()
        image = product / "hirsel"
        image.write_text(r"""#!/bin/sh
case "$1" in signal) exec /usr/bin/python3 -c 'import signal; signal.raise_signal(signal.SIGTERM)' ;; esac
printf '%s\n' "$0" "$PWD" "$@"
read resume || exit 90
read version < "${0%/*}/version"
printf '%s\n' "$version"
exit 23
""")
        image.chmod(0o755)
        (product / "version").write_text(version + "\n")
        subprocess.run(["hirsel", "toolchain", "override", "set", image], cwd=checkout, env=env, check=True)
        args = ["run", "--", "", "one two", "--frozen"]
        proc = subprocess.Popen(["hirsel", *args], cwd=checkout, env=env, text=True,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        for expected in [str(image), str(checkout), *args]:
            assert proc.stdout.readline() == expected + "\n"
        return checkout, proc, version

    first = launch("1.2.3")
    second = launch("2.0.0")
    for _, proc, version in (first, second):
        out, _ = proc.communicate("go\n")
        assert out == version + "\n" and proc.returncode == 23
    def run(*args):
        return subprocess.run(["hirsel", *args], cwd=first[0], env=env, capture_output=True, text=True)
    assert run("signal").returncode == -signal.SIGTERM
    run("toolchain", "override", "unset").check_returncode()
    missing = run("check", "--frozen")
    assert missing.returncode == 2 and "no default toolchain" in missing.stderr


def native_project_services(directory, launcher, source):
    """Identical compiler builds at different physical roots must have independent residents."""
    bin_dir = directory / "bin"
    bin_dir.mkdir(parents=True)
    shutil.copy2(launcher, bin_dir / "hirsel")
    env = dict(PATH=f"{bin_dir}:/usr/bin:/bin", HOME=str(directory),
               HIRSEL_HOME=str(directory/"home"), XDG_RUNTIME_DIR=str(directory/"runtime"))

    def run(cwd, *args):
        return subprocess.run(["hirsel",*args], cwd=cwd, env=env, check=True, capture_output=True,timeout=30)

    def send(proc, method, ident, params=None):
        message = dict(jsonrpc="2.0",method=method)
        if ident is not None:
            message["id"] = ident
        if params is not None:
            message["params"] = params
        data = json.dumps(message).encode()
        proc.stdin.write(f"Content-Length: {len(data)}\r\n\r\n".encode()+data)
        proc.stdin.flush()

    def receive(proc):
        length = None
        while line := proc.stdout.readline():
            if line == b"\r\n":
                break
            if line.lower().startswith(b"content-length:"):
                length = int(line.split(b":")[1])
        assert length is not None, proc.poll()
        return json.loads(proc.stdout.read(length))

    services = []
    try:
        for name in ("a","b"):
            project = directory / f"project-{name}"
            project.mkdir()
            compiler = directory / name / "hirsel"
            compiler.parent.mkdir()
            shutil.copy2(source,compiler)
            run(project,"toolchain","override","set",str(compiler))
            shutil.copytree(source.resolve().parent / "toolchain", compiler.parent / "toolchain")
            daemon = SessionV1Client(["hirsel", "serve"], cwd=project, env=env)
            editor = subprocess.Popen(["hirsel","lsp"],cwd=project,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
            services.append((daemon,editor))
            resident_check(daemon, b"pub fn word() -> u64 { 7 }\n", 1)
            send(editor,"initialize",1,{"processId":None,"rootUri":project.as_uri(),"capabilities":{}})
            assert "capabilities" in receive(editor)["result"]
            if sys.platform == "linux":
                assert Path(f"/proc/{editor.pid}/exe").resolve() == compiler
                assert Path(f"/proc/{daemon.pid}/exe").resolve() == compiler
        for daemon, editor in services:
            resident_check(daemon, b"pub fn word() -> u64 { 7 }\n", 2)
            daemon.close()
            send(editor,"shutdown",2)
            assert receive(editor)["id"] == 2
            send(editor,"exit",None)
            assert editor.wait(timeout=10) == 0
    finally:
        for daemon, editor in services:
            daemon.abort()
            if editor.poll() is None:
                editor.terminate()
                editor.wait(timeout=10)


def main():
    os.umask(0o022)
    worker = Path(os.environ["HIRSEL_UPGRADE_TEST_WORKER"]).resolve()
    fault = Path(os.environ["HIRSEL_UPGRADE_TEST_FAULT_WORKER"]).resolve()
    launcher = Path(os.environ["HIRSEL_UPGRADE_TEST_LAUNCHER"]).resolve()
    with tempfile.TemporaryDirectory(prefix="hirsel-projects-") as temp:
        root = Path(temp).resolve()
        concurrent_project_launches(root, launcher)
        native_project_services(root / "native-services", launcher, Path(os.environ["HIRSEL_UPGRADE_TEST_DRIVER"]))
    target = host_target(load()["hosts"])
    with tempfile.TemporaryDirectory(prefix="hirsel-upgrade-apply-") as temp:
        signed_launcher_law(Path(temp).resolve(), target, launcher, fault, worker, (A, B, C))
    print("upgrade apply laws passed")


if __name__ == "__main__":
    main()
