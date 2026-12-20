"""Shared network, TLS, embed-header, and Hirsel CLI helpers for tools/tests/."""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import socket
import ssl
import subprocess
import tempfile
import time


ROOT = Path(__file__).resolve().parents[3]


def hirsel_argument(parser, env=os.environ):
    bundle = env.get("HIRSEL_TOOLCHAIN_BUNDLE")
    default = env.get("HIRSEL_BIN") or (Path(bundle) / "hirsel" if bundle else None)
    if not default:
        staged = ROOT / "target/self-host-stage/hirsel"
        default = staged if staged.is_file() else None
    parser.add_argument("--hirsel", "--compiler", dest="compiler", type=Path, default=default,
                        help="native hirsel executable (HIRSEL_BIN or HIRSEL_TOOLCHAIN_BUNDLE/hirsel)")


def build_wire(compiler, entry, binary, flags, *, runtime=None, cc=None):
    with tempfile.TemporaryDirectory(dir=ROOT, prefix="wire-build-") as directory:
        product = Path(directory) / binary.name
        command = [compiler, "build", "core/programs/wire", "--package-store", "core/vendor",
                   "--entry", "hirsel.ai/wire@1/" + entry, "--backend", "direct", *flags,
                   "-o", product.relative_to(ROOT)]
        if runtime is not None:
            command.extend(["--runtime", runtime.resolve()])
        if cc is not None:
            command.extend(["--cc", cc.resolve()])
        subprocess.run(command, cwd=ROOT, check=True)
        shutil.move(product, binary)
    return binary


def free_port(host: str = "127.0.0.1") -> int:
    """Reserve and release an ephemeral loopback TCP port."""
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind((host, 0))
        return sock.getsockname()[1]


def free_address(host: str = "127.0.0.1") -> str:
    """Return an ephemeral `host:port` string on loopback."""
    return f"{host}:{free_port(host)}"


def wait_tcp(host: str, port: int, timeout: float = 10.0, interval: float = 0.05) -> None:
    """Wait until a TCP listener accepts connections on `(host, port)`."""
    deadline = time.monotonic() + timeout
    while True:
        try:
            with socket.create_connection((host, port), timeout=1.0):
                return
        except OSError:
            if time.monotonic() >= deadline:
                raise
            time.sleep(interval)


def identity(*args, data=None):
    """Use a standalone Go standard-library oracle for disposable peer fixtures."""
    binary = os.environ.get("HIRSEL_TEST_IDENTITY")
    command = [binary] if binary else ["go", "run", Path(__file__).with_name("identity.go")]
    return subprocess.check_output([*command, *map(str, args)], input=data)


def certificate(directory, name, cn, *sans, issuer=None, ca=False, days=1):
    identity("cert", directory / f"{name}.pem", directory / f"{name}.key", cn, days,
             directory / f"{issuer}.pem" if issuer else ("ca" if ca else "-"),
             directory / f"{issuer}.key" if issuer else "-", *sans)


def make_tls_ca(
    directory: Path,
    *,
    cn: str = "hirsel.ai",
    ca_cn: str = "Hirsel synthetic release root",
    sans: tuple[str, ...] = ("DNS:hirsel.ai", "DNS:github.com", "DNS:localhost", "IP:127.0.0.1"),
    days: int = 2,
) -> ssl.SSLContext:
    """Generate a throwaway P-256 CA and server certificate for a loopback peer."""
    directory = Path(directory)
    certificate(directory, "ca", ca_cn, ca=True, days=days)
    certificate(directory, "fixture", cn, *sans, issuer="ca", days=days)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(directory / "fixture.pem", directory / "fixture.key")
    return context


def extract_header_v4(root: Path | None = None) -> str:
    """Extract the canonical C11 `HEADER_V4` constant from `crates/hirsel-core-ids/src/embed.rs`."""
    base = ROOT if root is None else Path(root)
    src = (base / "crates/hirsel-core-ids/src/embed.rs").read_text()
    match = re.search(r'pub const HEADER_V4: &str = r#"([\s\S]*?)"#;', src)
    if not match:
        raise AssertionError("HEADER_V4 not found in crates/hirsel-core-ids/src/embed.rs")
    return match.group(1)


def run_hirsel_json(
    hirsel,
    *args,
    cwd=None,
    env=None,
    stdin=None,
    code: int = 0,
    fault: str | None = None,
    context=None,
):
    """Run a Hirsel CLI command, asserting exit code, optional fault substring, and JSON v2 envelope."""
    result = subprocess.run(
        [hirsel, *args],
        cwd=cwd,
        env=env,
        input=stdin,
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode != code:
        detail = (args, result.returncode, result.stdout, result.stderr)
        if context is not None:
            detail = (*detail, context)
        raise AssertionError(detail)
    if fault:
        assert fault in result.stderr or fault in result.stdout, (args, result.stdout, result.stderr)
    if "--json" in args:
        reply = json.loads(result.stdout)
        assert (reply["v"], reply["exit"]) == (2, code), reply
        return reply
    return result.stdout
