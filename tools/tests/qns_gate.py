#!/usr/bin/env python3
"""QUIC/HTTP/3 Interop Runner (E-qns) gate against runner.serve_edge_h3.

Mirrors the recurring gate structure of tools/tests/h2spec_gate.py:
- Compiles each QNS server binary; a case depends only on the binaries it runs:
    1. `endpoint-h3` (`core/programs/wire/qns_h3.hirsel`) running the live Edge Front
       `runner.serve_edge_h3` + `local_edge_front_routed` + `std.router` for `http3`.
    2. `endpoint-hq` (`tools/qns/endpoint.hirsel`) against pinned `hirsel.ai/h3@cfef5175` +
       `hirsel.ai/quic@12cc1b34` for HTTP/0.9 (`hq-interop`) cases and the loopback client.
- Stages the unified QNS server Docker context (`Dockerfile`, `run_endpoint.sh`,
  `endpoint-h3`, `endpoint-hq`).
- Verifies run_endpoint.sh's QNS case dispatch contract across the 7 ordinary standards
  cases (`handshake`, `transfer`, `multiplexing`, `retry`, `resumption`, `zerortt`, `http3`):
  servers return 0 for active cases, and unsupported cases and client roles return 127.
- Runs live loopback UDP qualification for all seven cases. The ticket cases verify
  negotiated PSK resumption and early GET delivery. The `http3` case exercises
  `runner.serve_edge_h3` with three concurrent GETs and a 404.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.lib import hcfg  # noqa: E402
from wire_process import start_listening, stop_process  # noqa: E402

QNS_DIR = ROOT / 'tools/qns'
PACKAGE_STORE = ROOT / 'core/vendor'
H3_REV = 'cfef517538825d125bf5ee0d426ca150b7748fcd'
QUIC_REV = '12cc1b34b4cbfd3d37f479389d12f4b38ebd6077'

QNS_CASES = ('handshake', 'transfer', 'multiplexing', 'retry', 'resumption', 'zerortt', 'http3')
ACTIVE_CASES = QNS_CASES
H3_GRANTS = [
    '--grant', 'Clock', '--grant', 'Random', '--grant', 'Stdout', '--grant', 'Stderr',
    '--grant', 'Tasks',
    '--grant', 'Net=UdpBind 0.0.0.0/0 1-65535;UdpSend 0.0.0.0/0 1-65535',
    '--dir', '/www', '--dir', '/hq',
    '--grant', 'Secret:kek=file:/kek/kek.bin wrap',
]


def _hq_workspace(workspace: Path, compiler: Path, h3: Path, quic: Path, bitpack: Path) -> None:
    packages = {'bitpack': bitpack, 'h3': h3, 'qns': QNS_DIR, 'quic': quic}
    hcfg.workspace(workspace, packages)
    for name, source in packages.items():
        dest = workspace / name
        dest.mkdir()
        if name == 'qns':
            package, version, minimum = 'hirsel.ai/qns_endpoint', '1.0.0', '0.6.0'
            sources = {'endpoint.hirsel': 'main'}
            deps = {'quic': 'Net, Clock, Random, Secret', 'h3': ''}
        else:
            manifest = hcfg.package(source, compiler)
            package, version, minimum = manifest['name'], manifest['version'], manifest['min_hirsel']
            sources = manifest['sources']
            deps = {dep: ', '.join(cap['case'] for cap in fields['authority'])
                    for dep, fields in manifest['dependencies'].items() if dep != 'std'}
        for filename in sources:
            (dest / filename).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source / filename, dest / filename)
        if name == 'quic':
            for filename, module in (('tls_status.hirsel', 'handshake'), ('quic_status.hirsel', 'quic')):
                if filename not in sources:
                    shutil.copyfile(QNS_DIR / filename, dest / filename)
                    sources[filename] = module
        bindings = ['("std", Toolchain(package: "std", major: 1, authority: []))']
        for dep, authority in deps.items():
            bindings.append(f'("{dep}", Path(package: "hirsel.ai/{dep}", major: 1, '
                            f'path: "../{dep}", authority: [{authority}]))')
        units = ', '.join(f'({json.dumps(f)}, {json.dumps(m)})' for f, m in sources.items())
        (dest / 'hirsel.hcfg').write_text(
            f'pkg_v1.Package(name: "{package}", version: "{version}", min_hirsel: "{minimum}", charge: ChargeV1, '
            f'sources: [{units}], dependencies: [{", ".join(bindings)}])\n')
    subprocess.run([compiler, 'lock', '.', '--offline', '--package-store', PACKAGE_STORE], cwd=workspace, check=True)


class GateFailure(SystemExit):
    """A failed endpoint build or case. The gate records it against the dependent cases."""


def _build(compiler: Path, workspace: Path, package: str, entry: str, binary: Path,
           grants: list[str], store: Path) -> Path:
    # Native output paths are relative to the workspace. Isolate concurrent gate builds.
    with tempfile.TemporaryDirectory(dir=workspace, prefix='qns-build-') as tmp:
        product = Path(tmp) / binary.name
        cmd = [compiler, 'build', package, '--entry', entry, '--backend', 'direct',
               '--set', 'build.root_limit=536870912', '--package-store', store, *grants, '-o', product.relative_to(workspace)]
        res = subprocess.run(cmd, cwd=workspace, capture_output=True, text=True)
        if res.returncode or not product.is_file():
            raise GateFailure(f'build ({binary.name}) failed:\n{res.stdout[-12000:]}{res.stderr[-12000:]}')
        shutil.move(product, binary)
    return binary


def _build_hq_binary(
    compiler: Path, h3_dir: Path, quic_dir: Path, bitpack_dir: Path, out_dir: Path,
    *, grants: list[str], output_name: str,
) -> Path:
    with tempfile.TemporaryDirectory(dir=out_dir) as tmp:
        workspace = Path(tmp)
        _hq_workspace(workspace, compiler, h3_dir, quic_dir, bitpack_dir)
        return _build(compiler, workspace, 'qns', 'hirsel.ai/qns_endpoint@1/main/main',
                      out_dir / output_name, grants, PACKAGE_STORE)


def _build_runner_h3_binary(
    compiler: Path, out_dir: Path, *, grants: list[str], output_name: str,
) -> Path:
    return _build(compiler, ROOT, 'core/programs/wire', 'hirsel.ai/wire@1/qns_h3/serve',
                  out_dir / output_name, grants, PACKAGE_STORE.relative_to(ROOT))


def stage_docker_context(
    compiler: Path,
    h3_dir: Path,
    quic_dir: Path,
    bitpack_dir: Path,
    out_dir: Path,
) -> tuple[Path, dict[str, str]]:
    """Build each QNS container binary and stage context/{endpoint-h3,endpoint-hq,Dockerfile,run_endpoint.sh}.

    Returns the context and the build failure of each endpoint that did not build.
    """
    context = out_dir / 'context'
    shutil.rmtree(context, ignore_errors=True)
    context.mkdir(parents=True)
    hq_grants = [
        '--grant', 'Clock', '--grant', 'Random', '--grant', 'Stdout',
        '--grant', 'Net=UdpBind 0.0.0.0/0 1-65535;UdpSend 0.0.0.0/0 1-65535',
        '--dir', '/www', '--dir', '/downloads', '--dir', '/hq',
    ]
    builds = {
        'endpoint-hq': lambda: _build_hq_binary(
            compiler, h3_dir, quic_dir, bitpack_dir, out_dir, grants=hq_grants, output_name='endpoint-hq'),
        'endpoint-h3': lambda: _build_runner_h3_binary(
            compiler, out_dir, grants=H3_GRANTS, output_name='endpoint-h3'),
    }
    failed: dict[str, str] = {}
    for name, build in builds.items():
        try:
            shutil.copy2(build(), context / name)
        except GateFailure as failure:
            failed[name] = str(failure)
            continue
        os.chmod(context / name, 0o755)
    for name in ('Dockerfile', 'run_endpoint.sh'):
        shutil.copy2(QNS_DIR / name, context / name)
    os.chmod(context / 'run_endpoint.sh', 0o755)
    return context, failed


def verify_case_dispatch() -> None:
    """Verify run_endpoint.sh honors QNS exit codes (0 for active cases, 127 for unsupported)."""
    script = QNS_DIR / 'run_endpoint.sh'
    for role in ('server', 'client'):
        for tc in (*QNS_CASES, 'unknown_case'):
            want = 0 if role == 'server' and tc in ACTIVE_CASES else 127
            res = subprocess.run(['bash', str(script), '--check-case', role, tc], capture_output=True, text=True)
            if res.returncode != want:
                raise SystemExit(f'QNS GATE dispatch: expected exit {want} for {role}/{tc}, got {res.returncode}')


def _generate_der_cert_and_key(hq_dir: Path) -> str:
    """Create a self-signed Ed25519 DER cert + PKCS#8 DER key in hq_dir; return leaf SHA-256 hex.

    The bare Direct shells sign only Ed25519, from the canonical 48-byte PKCS#8 key.
    The fleet KEK goes beside hq_dir: a Secret source file may not sit inside a granted Dir.
    """
    hq_dir.mkdir(parents=True, exist_ok=True)
    (hq_dir.parent / 'kek.bin').write_bytes(os.urandom(32))
    from tools.tests._support.harness import identity
    cert_der = hq_dir / "cert-0.der"
    identity("cert-ed25519", cert_der, hq_dir / "key.der", "localhost", 10, "-", "-", "DNS:localhost", "DNS:server")
    return hashlib.sha256(cert_der.read_bytes()).hexdigest()


def _deterministic_payload(seed: str, size: int) -> bytes:
    out = bytearray()
    counter = 0
    while len(out) < size:
        out.extend(hashlib.sha256(f'{seed}:{counter}'.encode()).digest())
        counter += 1
    return bytes(out[:size])


def run_loopback_qualification(
    compiler: Path,
    h3_dir: Path,
    quic_dir: Path,
    bitpack_dir: Path,
    out_dir: Path,
) -> dict[str, dict]:
    """Qualify the HTTP/0.9 endpoint and live `runner.serve_edge_h3` over loopback UDP.

    Each case depends only on the endpoints it runs: its server and the HQ client. A failed
    build fails exactly those cases, and every other case still runs.
    """
    www = out_dir / 'www'
    downloads = out_dir / 'downloads'
    hq = out_dir / 'hq'
    www.mkdir(parents=True, exist_ok=True)
    downloads.mkdir(parents=True, exist_ok=True)
    pin = _generate_der_cert_and_key(hq)

    hq_local_grants = [
        '--grant', 'Clock', '--grant', 'Random', '--grant', 'Stdout',
        '--grant', 'Net=UdpBind 127.0.0.0/8 0-65535;UdpSend 127.0.0.0/8 0-65535',
        '--dir', str(www), '--dir', str(downloads), '--dir', str(hq),
    ]
    h3_local_grants = [
        '--grant', 'Clock', '--grant', 'Random', '--grant', 'Stdout', '--grant', 'Stderr',
        '--grant', 'Tasks',
        '--grant', 'Net=UdpBind 127.0.0.0/8 0-65535;UdpSend 127.0.0.0/8 0-65535',
        '--dir', str(www), '--dir', str(hq),
        '--grant', f'Secret:kek=file:{out_dir / "kek.bin"} wrap',
    ]
    endpoints: dict[str, Path | GateFailure] = {}
    for key, build in (
        ('hq', lambda: _build_hq_binary(compiler, h3_dir, quic_dir, bitpack_dir, out_dir,
                                        grants=hq_local_grants, output_name='endpoint-hq-local')),
        ('h3', lambda: _build_runner_h3_binary(compiler, out_dir,
                                               grants=h3_local_grants, output_name='endpoint-h3-local')),
    ):
        try:
            endpoints[key] = build()
        except GateFailure as failure:
            endpoints[key] = failure

    fixtures: dict[str, bytes] = {
        'hs-1k.bin': _deterministic_payload('hs', 1024),
        'tx-a.bin': _deterministic_payload('tx-a', 128 * 1024),
        'tx-b.bin': _deterministic_payload('tx-b', 256 * 1024),
        'tx-c.bin': _deterministic_payload('tx-c', 512 * 1024),
        'retry-10k.bin': _deterministic_payload('retry', 10 * 1024),
        'resume-4k.bin': _deterministic_payload('resume', 4 * 1024),
        'early-a.bin': _deterministic_payload('early-a', 8 * 1024),
        'early-b.bin': _deterministic_payload('early-b', 32 * 1024),
        'h3-5k.bin': _deterministic_payload('h3-5k', 5 * 1024),
        'h3-10k.bin': _deterministic_payload('h3-10k', 10 * 1024),
        'h3-500k.bin': _deterministic_payload('h3-500k', 500 * 1024),
    }
    mux_names = [f'mux-{i:03d}.bin' for i in range(140)]
    for name in mux_names:
        fixtures[name] = _deterministic_payload(name, 64)
    for name, data in fixtures.items():
        (www / name).write_bytes(data)

    case_plans: list[tuple[str, str, tuple[str, ...], list[str], list[str]]] = [
        ('handshake', 'hq', ('server-local', 'handshake', '1'), ['hs-1k.bin'], []),
        ('transfer', 'hq', ('server-local', 'transfer', '1'), ['tx-a.bin', 'tx-b.bin', 'tx-c.bin'], []),
        ('multiplexing', 'hq', ('server-local', 'multiplexing', '1'), mux_names, []),
        ('retry', 'hq', ('server-local', 'retry', '1'), ['retry-10k.bin'], []),
        ('resumption', 'hq', ('server-local', 'resumption', '1'), ['hs-1k.bin', 'resume-4k.bin'], []),
        ('zerortt', 'hq', ('server-local', 'zerortt', '1'), ['hs-1k.bin', 'early-a.bin', 'early-b.bin'], []),
        # The runner.serve_edge_h3 Edge Front serving path (5 KB, 10 KB, 500 KB + 404).
        ('http3', 'h3', ('server-local', '1'), ['h3-5k.bin', 'h3-10k.bin', 'h3-500k.bin'], ['missing-404.bin']),
    ]

    results: dict[str, dict] = {}
    for tc, server, server_args, expected_files, missing_files in case_plans:
        built = [endpoints[key] for key in dict.fromkeys((server, 'hq'))]
        failure = next((item for item in built if isinstance(item, GateFailure)), None)
        try:
            if failure is not None:
                raise failure
            results[tc] = _run_case(tc, endpoints[server], server_args, endpoints['hq'], pin, downloads,
                                    fixtures, expected_files, missing_files)
        except (GateFailure, subprocess.TimeoutExpired) as failed:
            results[tc] = {'status': 'fail', 'cause': str(failed)}
            print(f'QNS GATE {tc}: FAILED\n{failed}', flush=True)
    return results


def _run_case(
    tc: str, server_bin: Path, server_args: tuple[str, ...], ep_hq: Path, pin: str, downloads: Path,
    fixtures: dict[str, bytes], expected_files: list[str], missing_files: list[str],
) -> dict:
    for existing in downloads.iterdir():
        existing.unlink()
    with tempfile.TemporaryFile() as server_err:
        try:
            proc, port = start_listening(server_bin, *server_args, stderr=server_err)
        except (AssertionError, OSError, queue.Empty) as failure:
            server_err.seek(0)
            raise GateFailure(
                f'QNS GATE {tc}: FAILED (server did not start: {failure!r})\n'
                f'server:\n{server_err.read().decode("utf-8", errors="replace")[-12000:]}'
            ) from failure
        try:
            client_cmd = [str(ep_hq), 'client-local', tc, str(port), pin, *expected_files, *missing_files]
            run = subprocess.run(client_cmd, capture_output=True, text=True, timeout=60)
        finally:
            stop_process(proc)
            server_stdout = proc.communicate()[0].decode('utf-8', errors='replace')
            server_err.seek(0)
            server_stderr = server_err.read().decode('utf-8', errors='replace')
    if run.returncode != 0:
        raise GateFailure(
            f'QNS GATE {tc}: FAILED (client exit {run.returncode})\n'
            f'client:\n{run.stdout}{run.stderr}\nserver:\n{server_stdout}{server_stderr}'
        )

    total_bytes = 0
    for name in expected_files:
        got_path = downloads / name
        if not got_path.is_file():
            raise GateFailure(
                f'QNS GATE case {tc}: missing downloaded file {name}\n'
                f'client stdout:\n{run.stdout}\nserver stderr:\n{server_stderr}'
            )
        got = got_path.read_bytes()
        if hashlib.sha256(got).digest() != hashlib.sha256(fixtures[name]).digest():
            raise GateFailure(f'QNS GATE case {tc}: SHA-256 mismatch for {name}')
        total_bytes += len(got)
    for name in missing_files:
        if (downloads / name).exists():
            raise GateFailure(f'QNS GATE case {tc}: unexpected file written for 404 {name}')
        if f'status {name} 404' not in run.stdout:
            raise GateFailure(f'QNS GATE case {tc}: expected 404 for {name}, stdout={run.stdout!r}')
    backend_label = 'runner.serve_edge_h3' if tc == 'http3' else 'quic-hq-interop'
    result = {
        'status': 'pass',
        'server': backend_label,
        'files': len(expected_files),
        'bytes': total_bytes,
    }
    client_lines = run.stdout.splitlines()
    if tc == 'resumption':
        evidence = 'resumption: resumed=true'
        if evidence not in client_lines:
            raise GateFailure(f'QNS GATE {tc}: missing negotiated PSK evidence\n{run.stdout}')
        result['resumed'] = True
        print(evidence, flush=True)
    if tc == 'zerortt':
        early_names = expected_files[1:]
        early_bytes = sum(len(f'GET /{name}\r\n'.encode()) for name in early_names)
        evidence = f'zerortt: resumed=true early_data_accepted=true early_data_bytes={early_bytes}'
        early_gets = sorted(line for line in server_stdout.splitlines() if line.startswith('early GET '))
        if evidence not in client_lines or early_gets != sorted(f'early GET {name}' for name in early_names):
            raise GateFailure(f'QNS GATE {tc}: missing early-data proof\n{run.stdout}\n{server_stdout}')
        result.update(resumed=True, early_data_accepted=True, early_data_bytes=early_bytes)
        print(evidence, flush=True)
    print(f'QNS GATE {tc} ({backend_label}): PASS ({len(expected_files)} files, {total_bytes} bytes)', flush=True)
    return result


def run_docker_build(context: Path, tag: str, target: str = 'full') -> None:
    res = subprocess.run(
        ['docker', 'build', '--target', target, '-t', tag, str(context)], capture_output=True, text=True
    )
    if res.returncode != 0:
        print(res.stdout + res.stderr)
        raise SystemExit(f'QNS GATE docker build ({tag}): FAILED')
    print(f'QNS GATE docker image built: {tag}', flush=True)


def build_external_image(args: argparse.Namespace, out: Path) -> None:
    context = out / 'context'
    context.mkdir()
    _build_runner_h3_binary(
        args.compiler.resolve(), context,
        grants=H3_GRANTS, output_name='endpoint-h3',
    )
    for name in ('Dockerfile', 'run_endpoint.sh'):
        shutil.copy2(QNS_DIR / name, context / name)
    run_docker_build(context, args.image_tag, target='http3')


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--runtime', type=Path, help=argparse.SUPPRESS)
    parser.add_argument('--h3-src', type=Path, default=os.environ.get('HIRSEL_QNS_H3_SRC'))
    parser.add_argument('--quic-src', type=Path, default=os.environ.get('HIRSEL_QNS_QUIC_SRC'))
    parser.add_argument('--bitpack-src', type=Path, default=os.environ.get('HIRSEL_QNS_BITPACK_SRC'))
    parser.add_argument('--mode', choices=['prep', 'image', 'interop'], default='prep')
    parser.add_argument('--image-tag', default='hirsel-qns-h3:local')
    parser.add_argument('--qns-runner', type=Path)
    parser.add_argument('--peers', default='quiche,quinn')
    parser.add_argument('--cases', choices=['http3', 'goaway'], default='http3')
    parser.add_argument('--json-out', type=Path)
    args = parser.parse_args()

    if args.mode == 'interop':
        from qns_external import PEER_IMAGES, qualify

        if args.qns_runner is None or args.json_out is None:
            parser.error('interop requires --qns-runner and --json-out')
        peers = args.peers.split(',')
        if set(peers) - PEER_IMAGES.keys() or len(set(peers)) != len(peers):
            parser.error('select quiche, quinn, or both with --peers')
        with tempfile.TemporaryDirectory(prefix='qns-external-') as tmp:
            return qualify(args, peers, Path(tmp), build_external_image)

    if args.h3_src is None or args.quic_src is None:
        parser.error('pass --h3-src and --quic-src (or set HIRSEL_QNS_H3_SRC / HIRSEL_QNS_QUIC_SRC)')
    if args.bitpack_src is None:
        parser.error('pass --bitpack-src or set HIRSEL_QNS_BITPACK_SRC')

    h3_dir = Path(args.h3_src).resolve()
    quic_dir = Path(args.quic_src).resolve()
    bitpack_dir = args.bitpack_src.resolve()

    verify_case_dispatch()

    with tempfile.TemporaryDirectory(prefix='qns-gate-') as tmp:
        out = Path(tmp)
        context, build_failures = stage_docker_context(
            args.compiler.resolve(), h3_dir, quic_dir, bitpack_dir, out,
        )
        results = run_loopback_qualification(
            args.compiler.resolve(), h3_dir, quic_dir, bitpack_dir, out,
        )
        failed = sorted(tc for tc, result in results.items() if result.get('status') == 'fail')
        if args.mode == 'image' and not build_failures:
            run_docker_build(context, args.image_tag)

        summary = {
            'mode': args.mode,
            'h3_rev': H3_REV,
            'quic_rev': QUIC_REV,
            'http3_server': 'runner.serve_edge_h3',
            'build_failures': build_failures,
            'cases': results,
        }
        if args.json_out:
            args.json_out.parent.mkdir(parents=True, exist_ok=True)
            args.json_out.write_text(json.dumps(summary, indent=2) + '\n')

    for name, failure in build_failures.items():
        print(f'QNS GATE {name}: BUILD FAILED\n{failure}', flush=True)
    if failed or build_failures:
        print(f'QNS GATE: FAIL ({len(results) - len(failed)}/{len(results)} cases passed; failed: '
              f'{", ".join(failed) or "none"}; unbuilt: {", ".join(build_failures) or "none"})', flush=True)
        return 1
    print(
        f'QNS GATE: PASS ({len(ACTIVE_CASES)}/{len(QNS_CASES)} active verified incl. live runner.serve_edge_h3, '
        'client and unknown cases exit 127)',
        flush=True,
    )
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
