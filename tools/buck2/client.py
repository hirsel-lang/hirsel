#!/usr/bin/env python3
"""Guard build/test entry before handing the original arguments to pinned Buck2.

A build or test run with HIRSEL_BUCK2_DETACH=1 (a long kit build whose waiter an agent tool may
kill on its wall clock) runs under a supervisor in its own session. The supervisor writes the output
under `buck-out/client-runs/<run>/`, one directory per invocation that nothing else writes or removes
while the run is live, and records the exit status in `status.json`. This process relays the output
and exits with that status. If this process is killed, the client keeps running, so the daemon does
not cancel in-flight actions, and `buck2 reattach <run>` waits for that exact run again, live or
finished, and exits with its status. Every other invocation, including those from watched or capped
wrappers and CI, execs the pinned client in its own process.
"""
import fcntl
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
# Buck's universal options may precede the command. Values can themselves be
# command names (notably --isolation-dir test); never scan subcommand arguments.
VALUE_OPTIONS = {'--isolation-dir', '-v', '--verbose', '--oncall', '--client-metadata',
                 '--setting', '--agent-context'}
TOOLCHAIN_TARGETS = {'//:hirsel-toolchain', 'root//:hirsel-toolchain', ':hirsel-toolchain'}
RECOVERY_TARGETS = {'//:core-sdk-recovery', 'root//:core-sdk-recovery', ':core-sdk-recovery'}
HEX_LOWER = set('0123456789abcdef')
# The installed Kiln executor's manifest, as the remote-execution hook finds it first.
KILN_MANIFEST = '/opt/kiln-executor/current/manifest.env'
DETACH_ENV = 'HIRSEL_BUCK2_DETACH'
RUN_NAME = re.compile(r'[0-9]{8}-[0-9]{6}-[0-9]+-[0-9a-f]{8}')
# Under buck-out, which Buck2's file watcher ignores.
RUNS = 'buck-out/client-runs'
RUN_RETENTION_SECONDS = 24 * 3600
POLL_SECONDS = 0.2


def command_position(arguments):
    index = 0
    while index < len(arguments):
        argument = arguments[index]
        if argument in VALUE_OPTIONS:
            index += 2
        elif not argument.startswith('-'):
            return index, argument
        else:
            index += 1
    return None, None


def command(arguments):
    return command_position(arguments)[1]


def stage_recovery_shell(arguments, installation, executable, offline):
    if installation is None or sys.platform != 'linux' or os.uname().machine != 'x86_64':
        return
    position, _ = command_position(arguments)
    options = arguments[position + 1:]
    if '--' in options:
        options = options[:options.index('--')]
    if not any(arg.removesuffix('[inputs]') in RECOVERY_TARGETS for arg in options):
        return
    # Direct checks the shell pin compiled into the CLI. A test-time environment
    # variable cannot supply it after Buck has projected the installation.
    record = installation / 'record.json'
    if record.is_file() and json.loads(record.read_bytes()).get('tasks_shell_digest'):
        return
    import prepare

    prepare.stage_sim(ROOT / '.buck2', buck=executable, offline=offline)


def git_head_commit(root):
    dot_git = root / '.git'
    if dot_git.is_file():
        line = dot_git.read_text(encoding='utf-8').strip()
        if not line.startswith('gitdir:'):
            return None
        git_dir = Path(line.split(':', 1)[1].strip())
        if not git_dir.is_absolute():
            git_dir = (root / git_dir).resolve()
    elif dot_git.is_dir():
        git_dir = dot_git
    else:
        return None
    head_path = git_dir / 'HEAD'
    if not head_path.is_file():
        return None
    head = head_path.read_text(encoding='utf-8').strip()
    if head.startswith('ref:'):
        ref = head.split(':', 1)[1].strip()
        common = git_dir
        commondir = git_dir / 'commondir'
        if commondir.is_file():
            rel = commondir.read_text(encoding='utf-8').strip()
            common = (git_dir / rel).resolve() if not Path(rel).is_absolute() else Path(rel)
        sha = None
        for base in (git_dir, common):
            ref_file = base / ref
            if ref_file.is_file():
                sha = ref_file.read_text(encoding='utf-8').strip()
                break
        if sha is None:
            packed = common / 'packed-refs'
            if packed.is_file():
                for line in packed.read_text(encoding='utf-8').splitlines():
                    if not line or line.startswith(('#', '^')):
                        continue
                    parts = line.split(' ', 1)
                    if len(parts) == 2 and parts[1].strip() == ref:
                        sha = parts[0].strip()
                        break
    else:
        sha = head
    if sha and len(sha) == 40 and all(ch in HEX_LOWER for ch in sha):
        return sha
    return None


def with_toolchain_commit(arguments):
    position, cmd = command_position(arguments)
    if cmd != 'build':
        return arguments
    tail = arguments[position + 1:]
    if '--' in tail:
        tail = tail[:tail.index('--')]
    has_commit = False
    targets_toolchain = False
    index = 0
    while index < len(tail):
        arg = tail[index]
        if arg in ('-c', '--config'):
            if index + 1 < len(tail) and tail[index + 1].startswith('hirsel.commit='):
                has_commit = True
            index += 2
            continue
        if arg.startswith('--config=hirsel.commit=') or arg.startswith('-chirsel.commit='):
            has_commit = True
        elif arg in TOOLCHAIN_TARGETS:
            targets_toolchain = True
        index += 1
    if not targets_toolchain or has_commit:
        return arguments
    sha = git_head_commit(ROOT)
    if not sha:
        return arguments
    return [*arguments[:position + 1], '-c', f'hirsel.commit={sha}', *arguments[position + 1:]]


def explain_llvm_bootstrap_failure(llvm, output, wanted):
    receipt = output / llvm.RECEIPT
    try:
        installed = json.loads(receipt.read_text(encoding='utf-8'))
    except (json.JSONDecodeError, UnicodeError):
        return f'malformed LLVM receipt {receipt}'
    if not isinstance(installed, dict) or installed.keys() != wanted.keys():
        return f'malformed LLVM receipt {receipt} (expected fields: {", ".join(wanted)})'
    for field, expected in wanted.items():
        actual = installed[field]
        if actual != expected:
            shown = ascii(actual)[1:-1] if isinstance(actual, str) else repr(actual)
            return f'LLVM receipt {receipt}: {field} mismatch (expected {expected}, actual {shown})'
    for path in llvm.required(wanted['target']):
        required = output / path
        if not required.exists():
            return f'missing required LLVM path {required}'
    return f'LLVM tree {output} failed the private-inode check'


def kiln_runtimes(root):
    """(configured, installed): the Kiln runtime fingerprint `.buckconfig.local` asks workers for and
    the one the installed executor manifest names, or None when this checkout or host has none."""
    manifest = Path(os.environ.get('KILN_EXECUTOR_MANIFEST') or KILN_MANIFEST)
    try:
        config = (root / '.buckconfig.local').read_text()
        installed = re.search(r'(?m)^RUNTIME_FINGERPRINT=(\S+)$', manifest.read_text())
    except (OSError, UnicodeError):
        return None
    configured = re.search(r'\bkiln_executor_runtime=([^\s,]+)', config)
    return (configured[1], installed[1]) if configured and installed else None


def refresh_stale_runtime(root):
    """Re-prepare a checkout whose remote configuration names a Kiln runtime the installed executor
    no longer runs: its actions would match no worker. prepare.py reruns the hook and restarts the
    daemon when the configuration changes. A checkout being prepared right now is left to that run."""
    runtimes = kiln_runtimes(root)
    if not runtimes or runtimes[0] == runtimes[1]:
        return
    try:
        descriptor = os.open(root / '.buck2/prepare.lock', os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    except OSError:
        return
    try:
        fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        os.close(descriptor)
        return
    os.close(descriptor)
    print(f'buck2: .buckconfig.local names Kiln runtime {runtimes[0]}, the executor runs {runtimes[1]}; '
          'running tools/buck2/prepare.py', file=sys.stderr, flush=True)
    subprocess.run([sys.executable, str(root / 'tools/buck2/prepare.py')], cwd=root, stdout=sys.stderr)
    runtimes = kiln_runtimes(root)
    if runtimes and runtimes[0] != runtimes[1]:
        print(f'buck2: .buckconfig.local still names Kiln runtime {runtimes[0]}; remote actions may match no worker',
              file=sys.stderr, flush=True)


def detaches(arguments, environ):
    """Whether this invocation runs under a detached supervisor (see the module docstring)."""
    return command(arguments) in ('build', 'test') and environ.get(DETACH_ENV) == '1'


def run_live(run):
    """True while the run's supervisor holds its lock: it exits only after recording the status."""
    try:
        descriptor = os.open(run / 'lock', os.O_RDONLY)
    except OSError:
        return False
    try:
        fcntl.flock(descriptor, fcntl.LOCK_SH | fcntl.LOCK_NB)
        return False
    except OSError:
        return True
    finally:
        os.close(descriptor)


def write_json(path, value):
    temporary = path.with_name(path.name + '.tmp')
    temporary.write_text(json.dumps(value) + '\n')
    os.replace(temporary, path)


def prune_runs(runs, now):
    """Remove finished runs older than the retention; a live run's directory is never touched."""
    for run in runs.iterdir():
        try:
            if (RUN_NAME.fullmatch(run.name) and (run / 'status.json').is_file() and not run_live(run)
                    and now - (run / 'status.json').stat().st_mtime > RUN_RETENTION_SECONDS):
                shutil.rmtree(run, ignore_errors=True)
        except OSError:
            pass


def supervise(run, argv, lock, out, err):
    """The detached grandchild: run the client, forward a requested cancel to that child (which it
    alone has not yet reaped, so the pid cannot be stale), record its status, and exit."""
    # Hold none of the caller's descriptors, so its pipes reach EOF when the waiter exits.
    for name in os.listdir('/proc/self/fd') if os.path.isdir('/proc/self/fd') else map(str, range(3, 1024)):
        if int(name) > 2 and int(name) not in (lock, out, err):
            try:
                os.close(int(name))
            except OSError:
                pass
    devnull = os.open(os.devnull, os.O_RDWR)
    os.dup2(devnull, 0)
    os.dup2(out, 1)
    os.dup2(err, 2)
    try:
        child = subprocess.Popen(argv, stdin=devnull, stdout=out, stderr=err)
    except OSError as error:
        os.write(err, f'buck2: cannot start {argv[0]}: {error}\n'.encode())
        code = 127
    else:
        cancelled = False
        while True:
            try:
                code = child.wait(timeout=POLL_SECONDS)
                break
            except subprocess.TimeoutExpired:
                if not cancelled and (run / 'cancel').exists():
                    child.send_signal(signal.SIGINT)
                    cancelled = True
    write_json(run / 'status.json', {'returncode': code, 'ended': time.time()})
    os.close(lock)


def start_run(runs, argv):
    """Start a run in a directory of its own, which no other invocation creates or removes."""
    runs.mkdir(parents=True, exist_ok=True)
    prune_runs(runs, time.time())
    run = runs / f'{time.strftime("%Y%m%d-%H%M%S")}-{os.getpid()}-{os.urandom(4).hex()}'
    run.mkdir()
    write_json(run / 'request.json', {'argv': argv, 'cwd': os.getcwd(), 'started': time.time()})
    lock = os.open(run / 'lock', os.O_CREAT | os.O_RDWR, 0o600)
    fcntl.flock(lock, fcntl.LOCK_EX)
    out, err = (os.open(run / name, os.O_CREAT | os.O_WRONLY | os.O_APPEND, 0o600) for name in ('stdout', 'stderr'))
    sys.stdout.flush()
    sys.stderr.flush()
    intermediate = os.fork()
    if intermediate == 0:
        # Its own session and a reparented grandchild: neither a process-group signal nor a kill of
        # the caller's process tree reaches the client.
        try:
            os.setsid()
            if os.fork() == 0:
                supervise(run, argv, lock, out, err)
        finally:
            os._exit(0)
    os.waitpid(intermediate, 0)
    for descriptor in (lock, out, err):
        os.close(descriptor)
    return run


def wait_run(run):
    """Relay the run's output from its start and return its recorded exit status. An interrupt asks
    the supervisor to cancel; this process being killed leaves the run to finish and record."""
    signal.signal(signal.SIGINT, lambda _signum, _frame: (run / 'cancel').touch())
    offsets = {'stdout': 0, 'stderr': 0}

    def relay():
        for name, target in (('stdout', sys.stdout.buffer), ('stderr', sys.stderr.buffer)):
            with open(run / name, 'rb') as source:
                source.seek(offsets[name])
                while chunk := source.read(1 << 16):
                    offsets[name] += len(chunk)
                    target.write(chunk)
            target.flush()

    while True:
        done = not run_live(run)
        try:
            relay()
        except BrokenPipeError:
            return 1
        if done:
            break
        time.sleep(POLL_SECONDS)
    try:
        code = json.loads((run / 'status.json').read_text())['returncode']
    except (OSError, ValueError, KeyError):
        print(f'buck2: run {run.name} ended without recording an exit status (its supervisor was killed)',
              file=sys.stderr, flush=True)
        return 1
    return 128 - code if code < 0 else code


def reattach(arguments):
    if len(arguments) != 2 or not RUN_NAME.fullmatch(arguments[1]):
        return 'usage: buck2 reattach <run>, with the run name a detached build printed'
    run = ROOT / RUNS / arguments[1]
    if not (run / 'request.json').is_file():
        return f'buck2: no detached run {arguments[1]} in {ROOT / RUNS}'
    return wait_run(run)


def llvm_bootstrap(offline):
    from tools.lib import hcfg

    try:
        import bootstrap_llvm
    except hcfg.ProjectionUnavailable:
        if os.environ.get('CI') or os.environ.get('HIRSEL_CONFIG_PROJECTIONS'):
            raise
        import prepare

        with prepare.bootstrap.preparation_lock(ROOT / '.buck2'):
            prepare.refresh_projections(offline=offline)
        import bootstrap_llvm
    return bootstrap_llvm


def stage_fma():
    """Only copy the pinned native output. Its producer never runs from this client."""
    from tools.compiler_cycle.cache import fma_object, read_fma
    from tools.lib.atomic import atomic_write_bytes

    dest = ROOT / 'tools/buck2/toolchains/baseline-fma.o'
    digest = dest.with_suffix('.sha256').read_text().strip()
    source = fma_object(digest)
    if dest.is_symlink():
        raise ValueError('symlinked baseline FMA object')
    if not source.exists() and not source.is_symlink() and not dest.exists():
        return  # The graph refuses only targets which require the missing object.
    data = read_fma(digest)
    if not dest.exists() or dest.read_bytes() != data:
        atomic_write_bytes(dest, data, mode=0o444)


def main():
    if sys.argv[1:2] == ['reattach']:
        sys.exit(reattach(sys.argv[1:]))
    import bootstrap_store
    pins = json.loads((ROOT / 'tools/buck2/pins.json').read_text())
    pin = bootstrap_store.host_pin(pins, 'buck2')['executable_sha256']
    executable = ROOT / f'.buck2/bin/buck2-{pin}'
    if not executable.is_file():
        sys.exit('buck2: the pinned Buck2 release is not installed; run python3 tools/buck2/prepare.py')
    if command(sys.argv[1:]) in ('build', 'test'):
        import generated
        from tools.compiler_cycle import Refused

        try:
            stage_fma()
        except (OSError, Refused, ValueError) as error:
            sys.exit(f'buck2: {error}')
        installation = None
        if (ROOT / 'tools/self-hosting/prepared_cli.hirsel').is_file():
            from tools.compiler_cycle import cache as cc_cache
            try:
                installation = cc_cache.stage_native_cli(ROOT)
            except (OSError, Refused, ValueError, SystemExit) as error:
                sys.exit(f'buck2: {error}')
        if (ROOT / 'compiler/hirsel-core-diag').is_dir():
            from tools.compiler_cycle import cache as cc_cache
            try:
                cc_cache.stage_diag_catalogue(ROOT)
            except (OSError, Refused, ValueError, SystemExit) as error:
                sys.exit(f'buck2: {error}')
        if (ROOT / 'compiler/hirsel-read-source').is_dir():
            from tools.compiler_cycle import cache as cc_cache
            try:
                cc_cache.stage_source_tools(ROOT)
            except (OSError, Refused, ValueError, SystemExit) as error:
                sys.exit(f'buck2: {error}')
        if (ROOT / 'crates/hirsel-config-schema/schemas').is_dir() and (ROOT / 'tools/buck2/bootstrap_config_exporter.py').is_file():
            try:
                import bootstrap_config_exporter

                bootstrap_config_exporter.stage_sources()
            except (OSError, Refused, ValueError, SystemExit) as error:
                sys.exit(f'buck2: {error}')
        generated.for_build(ROOT, sys.argv[1:])
        offline = generated.offline(sys.argv[1:])
        try:
            bootstrap_llvm = llvm_bootstrap(offline)
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            sys.exit(f'buck2: {error}')
        problem = None
        try:
            for output, wanted in bootstrap_llvm.trees(bootstrap_llvm.DEFAULT_OUTPUT):
                if not bootstrap_llvm.current(output, wanted):
                    problem = explain_llvm_bootstrap_failure(bootstrap_llvm, output, wanted)
                    break
        except FileNotFoundError as error:
            problem = f'missing LLVM bootstrap path {error.filename}'
        except OSError as error:
            problem = f'cannot verify LLVM bootstrap path {error.filename}: {error.strerror}'
        except UnicodeError:
            problem = f'malformed LLVM receipt {bootstrap_llvm.DEFAULT_OUTPUT / bootstrap_llvm.RECEIPT}'
        if problem:
            sys.exit(f'buck2: {problem}; run python3 tools/buck2/prepare.py')
        if not offline:
            refresh_stale_runtime(ROOT)
        try:
            stage_recovery_shell(sys.argv[1:], installation, executable, offline)
        except (OSError, Refused, ValueError, subprocess.CalledProcessError) as error:
            sys.exit(f'buck2: {error}')
    argv = [str(executable), *with_toolchain_commit(sys.argv[1:])]
    if detaches(sys.argv[1:], os.environ):
        try:
            run = start_run(ROOT / RUNS, argv)
        except OSError as error:
            print(f'buck2: cannot detach the run ({error}); running attached', file=sys.stderr, flush=True)
        else:
            print(f'buck2: detached run {run.name}; if this wait ends early, `.buck2/bin/buck2 reattach '
                  f'{run.name}` waits for that run and exits with its status', file=sys.stderr, flush=True)
            sys.exit(wait_run(run))
    os.execv(executable, argv)


if __name__ == '__main__':
    main()
