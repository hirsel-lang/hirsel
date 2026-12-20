#!/usr/bin/env python3
"""Make this checkout ready for Buck2: every pinned tool, the generated build
files, and the execution configuration.

    prepare.py           the remote-execution pool, or fail saying why
    prepare.py --local   every action on this host (`hirsel.execution = local`)
    prepare.py --stage-sim   bind the Linux Sim shell after preparing the bootstrap CLI
    prepare.py --native-only   stage the pinned host CLI and helpers and print HIRSEL_BIN

Stages the native CLI from a local seed or a pinned download on a fresh
Linux x86-64 runner, provisions the exporter before the client,
then configures remote execution and generates config projections
and stale build files on RE before installing LLVM. Each step runs only when
its own fingerprint says it is stale: the pinned tools' receipts, the
generated build inputs' stamp (generated.py) and the projections' stamp
(project_config.Stamp), so a current checkout sends nothing to RE. The remote-execution
hook is the executable named by `$HIRSEL_BUCK2_REMOTE_CONFIG`, or
`~/.config/hirsel/buck2-remote-config` when that exists, called with the
checkout's root. The hook writes the gitignored `.buckconfig.local` for a
private pool: its endpoint, credentials and the platform properties its workers
match (`hirsel.remote_properties`), rewriting the file only when its content
changes. When the hook is missing or fails, an existing remote
`.buckconfig.local` is kept; with no remote configuration at all, prepare.py
fails. A changed `.buckconfig.local` stops the checkout's running Buck2 daemon:
a daemon builds its remote-execution client once, at start, so one started
before the file was written would send every action to no engine. Running
everything on this host requires `--local`.

Buck2 itself is installed at `.buck2/bin/buck2`, not on PATH; on success
prepare.py prints that path and an example invocation.
"""
from pathlib import Path
import hashlib
import json
import os
import re
import subprocess
import sys
import tarfile
import tempfile

import bootstrap_client as bootstrap
import bootstrap_config_exporter
import bootstrap_store
import generated
import merging
import project_config
import remote_prepare
import rust_environment

ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / 'tools/buck2'
sys.path.insert(0, str(ROOT))
LOCAL_CONFIG = ('# Every action runs on this host (tools/buck2/prepare.py --local).\n'
                '[hirsel]\nexecution = local\n')


NATIVE_HELPERS = ('pack_host', 'hirsel-fault-laws')
NATIVE_SEEDS = {
    ('linux', 'x86_64'): {
        'url': 'https://github.com/hirsel-lang/hirsel/releases/download/bootstrap-22e1f2f2/hirsel-seed-x86_64-unknown-linux-gnu.tar.gz',
        'archive_sha256': 'd7799502aa38cf92df50cda8c1a94be6c7a1aba6e94146b4d8270ef8656556d1',
        'executable_sha256': 'a4043883cdd665dc0a3c8024ffffe7099ca1e64961c21c5df58c019dd9f6b3bb',
    },
}


def prepare_native_cli(state, *, native_only=False):
    from tools.compiler_cycle import cache as cc_cache

    host = (sys.platform, os.uname().machine)
    variable = f'HIRSEL_SEED_{host[0]}_{host[1]}'.upper()
    supplied = os.environ.get(variable)
    # A cached development CLI can predate the current launcher source layout.
    if not supplied and not native_only and (
            os.environ.get('HIRSEL_BIN') or (cc_cache.native_cli_dir(ROOT) / 'record.json').is_file()
            or host not in NATIVE_SEEDS):
        if cc_cache.stage_native_cli(ROOT) is not None:
            return
    pin = json.loads(supplied) if supplied else NATIVE_SEEDS.get(host)
    if not isinstance(pin, dict) or not isinstance(pin.get('url'), str) or not pin['url'] or not all(
            isinstance(pin.get(key), str) and re.fullmatch('[a-f0-9]{64}', pin[key]) for key in ('archive_sha256', 'executable_sha256')):
        raise ValueError(f'no pinned native Hirsel seed for {host}. Set {variable} to the host seed pin.')

    def fetch(tree):
        tree.mkdir()
        bootstrap_store.fetch_verified(pin['url'], tree / 'seed.tar.gz', sha256=pin['archive_sha256'])

    def staged_mode(member, destination):
        # The launcher requires a private toolchain directory even under umask 0002.
        if not (member.isdir() or member.isfile()):
            raise ValueError(f'unexpected native seed member: {member.name}')
        return tarfile.data_filter(member, destination).replace(mode=member.mode & 0o700)

    with tempfile.TemporaryDirectory(prefix='native-', dir=state) as work:
        tree = Path(work) / 'download'
        if not bootstrap_store.materialize(ROOT, 'hirsel-seed', pin, fetch, tree, private=True):
            fetch(tree)
        archive = tree / 'seed.tar.gz'
        if archive.is_symlink() or bootstrap.digest(archive) != pin['archive_sha256']:
            raise ValueError('native Hirsel seed archive checksum mismatch')
        with tarfile.open(archive) as source:
            source.extractall(work, filter=staged_mode)
        seed = Path(work) / 'hirsel'
        if seed.is_symlink() or bootstrap.digest(seed) != pin['executable_sha256']:
            raise ValueError('native Hirsel executable checksum mismatch')
        destination = cc_cache.native_cli_dir(ROOT)
        helpers = seed.parent / 'toolchain/libexec/hirsel'
        for name in NATIVE_HELPERS:
            path = helpers / name
            if not path.is_file() or not os.access(path, os.X_OK):
                raise ValueError(f'{variable} archive lacks executable toolchain/libexec/hirsel/{name}')
        tasks = None
        if host == ('linux', 'x86_64'):
            tasks = (seed.parent / 'toolchain/tasks-shell').read_bytes()
        try:
            cc_cache.stage_hirsel(destination, root=ROOT, refresh_units=False, tasks_shell=tasks, seed=seed)
        except cc_cache.Refused as error:
            raise ValueError(str(error)) from error
        staged = destination / 'hirsel'
        if not staged.is_file() or not os.access(staged, os.X_OK) or not (destination / 'toolchain/launcher-shell').is_file():
            raise ValueError(f'incomplete native CLI stage in {destination}')
        output = destination / 'libexec/hirsel'
        output.mkdir(parents=True, exist_ok=True)
        for name in NATIVE_HELPERS:
            os.replace(helpers / name, output / name)
        return staged


def desktop_sdk(state):
    supplied = os.environ.get('HIRSEL_ZIG_TBD') or os.environ.get('LIBSYSTEM_TBD')
    if supplied:
        return Path(supplied).resolve(strict=True)
    pin = json.loads((ROOT / 'tools/native-toolchain/native.lock.json').read_text())['link_kit']['libSystem-tbd']
    cache = Path(os.environ.get('XDG_CACHE_HOME') or Path.home() / '.cache')
    for path in (state / 'libSystem.tbd', cache / 'hirsel' / (pin['sha256'] + '.libSystem.tbd')):
        if path.is_file():
            return path
    return None


def helper_inputs(native, sdk):
    sources = [
        'runtime', 'core/core', 'core/std', 'core/programs/store', 'core/programs/claim_rule',
        'core/programs/platform/store-tool-publication.hirsel', 'tools/hirsel-precompile',
        'tools/buck2/stage-helpers.sh', 'tools/self-hosting/bootstrap_zero_rust.sh', 'tools/self-hosting/build_helpers.sh',
        *('compiler/hirsel-' + name for name in ('compiler', 'source', 'read-source', 'code-admission', 'runtime-build',
                                                'macho-input', 'unicode-text', 'guest-eval', 'registry-check',
                                                'native-archive')),
    ]
    if sdk:
        sources.extend(['tools/prof', 'core/hosts/prof_image', 'tools/buck2/native-toolchain/link_kit.py',
                        'tools/native-toolchain/darwin', 'tools/native-toolchain/system-libraries.json',
                        'tools/buck2/apple_records.py', 'tools/native-toolchain/apple-targets.json'])
    files = subprocess.check_output(['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', *sources],
                                    cwd=ROOT).decode().split('\0')
    digest = hashlib.sha256()

    def include(name, path):
        digest.update(name.encode() + b'\0' + bytes.fromhex(bootstrap.digest(path)))

    for name in sorted(filter(None, files)):
        if (ROOT / name).is_file():
            include(name, ROOT / name)
    receiver = has_bootstrap()
    if receiver:
        compiler = bootstrap_compiler().resolve(strict=True)
        include('bootstrap', compiler)
        libraries = os.environ.get('HIRSEL_BOOTSTRAP_LIBRARIES')
        if not libraries:
            package = json.loads((compiler.parent / 'hirsel-core-toolchain.json').read_text())['products']['core']
            libraries = compiler.parent / package / 'sources/core'
        for path in sorted(Path(libraries).rglob('*')):
            if path.is_file():
                include(str(path.relative_to(libraries)), path)
    if sdk:
        include('libSystem.tbd', sdk)
    record = json.loads((native / 'record.json').read_text())
    return dict(compiler=record['driver_digest'], cli=record['digest'], sources=digest.hexdigest(), cross=bool(sdk),
                receiver=receiver)


def bootstrap_compiler():
    return Path(os.environ.get('HIRSEL_BOOTSTRAP') or Path.home() / '.hirsel/bin/hirsel')


def has_bootstrap():
    # Only the Store receiver still needs an external compiler; an explicit HIRSEL_BOOTSTRAP must exist.
    return 'HIRSEL_BOOTSTRAP' in os.environ or bootstrap_compiler().exists()


def stage_desktop_helpers(state):
    if (sys.platform, os.uname().machine) != ('linux', 'x86_64'):
        return
    tools = ROOT / 'tools/buck2/toolchains'
    destination = tools / 'hirsel-helpers'
    sdk = desktop_sdk(state)
    identity = helper_inputs(tools / 'hirsel-native', sdk)
    targets = ['linux-x86_64', 'linux-arm64', 'darwin-arm64'] if sdk else ['linux-x86_64']
    programs = ['hirsel-exec-helper', 'libexec/hirsel/hirsel-precompile']
    if identity['receiver']:
        programs.append('libexec/hirsel/store_retain')
    else:
        print(f'prepare: no {bootstrap_compiler()}; skipping the Store receiver', file=sys.stderr)
    if sdk:
        programs.append('libexec/hirsel/prof')

    def complete(tree):
        pin = tree / 'compiler'
        return (pin.is_file() and pin.read_text().strip() == identity['compiler']
                and all((tree / target / name).is_file() and os.access(tree / target / name, os.X_OK)
                        for target in targets for name in programs))

    def build(tree):
        subprocess.run(['bash', 'tools/buck2/stage-helpers.sh', sdk or '', tree], cwd=ROOT,
                       stdout=sys.stderr, check=True)
        if not complete(tree):
            raise ValueError('incomplete desktop helpers or compiler identity mismatch')

    stamp = state / 'hirsel-helpers.key'
    key = bootstrap_store.entry_name('hirsel-helpers', identity)
    if stamp.is_file() and stamp.read_text() == key and complete(destination):
        return
    with tempfile.TemporaryDirectory(dir=state) as work:
        tree = Path(work) / 'helpers'
        if not bootstrap_store.materialize(ROOT, 'hirsel-helpers', identity, build, tree, private=True):
            build(tree)
        if destination.exists():
            destination.rename(Path(work) / 'previous')
        tree.rename(destination)
        # Buck can miss replacements inside an entire renamed toolchain tree.
        if (state / 'bin/buck2').is_file():
            subprocess.run([state / 'bin/buck2', 'kill'], cwd=ROOT, capture_output=True)
        stamp.write_text(key)


def remote_hook():
    configured = os.environ.get('HIRSEL_BUCK2_REMOTE_CONFIG')
    if configured:
        return Path(configured)
    default = Path.home() / '.config/hirsel/buck2-remote-config'
    return default if default.is_file() else None


def is_remote(config):
    """Whether a `.buckconfig.local` configures a remote-execution client."""
    if not config.is_file():
        return False
    text = config.read_text()
    return '[buck2_re_client]' in text and 'execution = local' not in text


def test_executor_setting(root):
    return f'v2_test_executor = {root.resolve() / "tools/buck2/test_executor.py"}\n'


def configure_test_executor(root):
    """Pin the executor to this checkout after either setup entry point.

    Do not create a local config: its absence tells callers to install their
    remote configuration, and sync must not silently select local execution.
    """
    local = root / '.buckconfig.local'
    if not local.is_file():
        return False
    before = local.read_text()
    text = re.sub(r'(?m)^[ \t]*v2_test_executor\s*=.*\n?', '', before)
    setting = test_executor_setting(root)
    if re.search(r'(?m)^\[test\][ \t]*(?:\n|$)', text):
        text = re.sub(r'(?m)^\[test\][ \t]*(?:\n|$)', lambda m: '[test]\n' + setting, text, count=1)
    else:
        text += '\n[test]\n' + setting
    if text == before:
        return False
    local.write_text(text)
    return True


def stage_sim(state, *, buck=None, offline=False):
    from tools.compiler_cycle import cache as cc_cache

    # The shell's runtime needs the bootstrap CLI for the decode component.
    # Resolve it before taking the preparation lock shared with the Buck client.
    label = '//tools/target-shell:sim-shells[x86_64-unknown-linux-gnu]'
    command = [buck or state / 'bin/buck2', 'build', '--show-simple-output']
    if offline:
        command.extend(['--local-only', '--no-remote-cache'])
    shell = subprocess.check_output([*command, label], cwd=ROOT, text=True).strip()
    key = 'HIRSEL_TARGET_SHELL_X86_64'
    previous = os.environ.get(key)
    try:
        os.environ[key] = str(ROOT / shell)
        with bootstrap.preparation_lock(state):
            if cc_cache.stage_native_cli(ROOT) is None:
                raise ValueError('prepare the native CLI before staging the Linux Sim shell')
    except cc_cache.Refused as error:
        raise ValueError(str(error)) from error
    finally:
        if previous is None:
            del os.environ[key]
        else:
            os.environ[key] = previous


def main(arguments=None, *, projection_output=None):
    arguments = sys.argv[1:] if arguments is None else arguments
    if arguments not in ([], ['--local'], ['--native-only'], ['--stage-sim']):
        print(__doc__, file=sys.stderr)
        return 2
    state = ROOT / '.buck2'
    try:
        if arguments == ['--stage-sim']:
            stage_sim(state)
            return 0
        with bootstrap.preparation_lock(state) as lock_fd:
            if arguments == ['--native-only']:
                cli = prepare_native_cli(state, native_only=True)
                stage_desktop_helpers(state)
                print(cli)
                return 0
            configure(state, lock_fd, bool(arguments), projection_output)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(f'prepare: {error}', file=sys.stderr)
        return 1
    if projection_output is None:
        buck = state / 'bin/buck2'
        print(f'prepare: ready; Buck2 is {buck} (not on PATH), e.g. `{buck.relative_to(ROOT)} build //:hirsel-repro --show-full-output`',
              file=sys.stderr)
    return 0


def configure(state, lock_fd, local_execution, projection_output):
    from tools.compiler_cycle import cache as cc_cache
    if (ROOT / 'tools/self-hosting/prepared_cli.hirsel').is_file():
        prepare_native_cli(state)
        stage_desktop_helpers(state)
    exporter = bootstrap_config_exporter.prepare_exporter()
    if (ROOT / 'compiler/hirsel-core-diag').is_dir():
        cc_cache.stage_diag_catalogue(ROOT)
    if (ROOT / 'compiler/hirsel-read-source').is_dir():
        cc_cache.stage_source_tools(ROOT)
    full = projection_output is None
    env = rust_environment.environment(ROOT) if full else dict(os.environ)
    env.pop('HIRSEL_CONFIG_EXPORTER', None)
    executable = bootstrap.prepare_client(state, lock_fd)
    local = ROOT / '.buckconfig.local'
    before = local.read_bytes() if local.is_file() else None
    configure_execution(local, local_execution, env)
    configure_test_executor(ROOT)
    prelude_replaced = bootstrap.prepare_prelude(executable, lock_fd)
    if local.read_bytes() != before or prelude_replaced:
        subprocess.run([executable, 'kill'], cwd=ROOT, capture_output=True)

    destination = ROOT / project_config.PROJECTIONS if full else projection_output
    if full:
        rust_replaced = bootstrap.prepare_tool('bootstrap_rust_toolchain.py', lock_fd, env)
        bootstrap.prepare_tool('bootstrap_reindeer.py', lock_fd, env)
        if local_execution:
            import supply_chain

            supply_chain.install(ROOT, bootstrap_store.host_pin(bootstrap.PINS, 'cargo-deny'))
    needs_sync = project(executable, env, exporter, destination, local_execution, full=full)
    if not full:
        return
    env['HIRSEL_CONFIG_PROJECTIONS'] = str(destination)
    llvm_replaced = bootstrap.prepare_tool('bootstrap_llvm.py', lock_fd, env)
    if local_execution and needs_sync:
        subprocess.run([sys.executable, str(HERE / 'sync.py'), '--if-stale'], check=True, cwd=ROOT,
                       env=env, pass_fds=(lock_fd,))
    if rust_replaced or llvm_replaced:
        # A daemon's watcher can miss files in a replaced toolchain tree.
        subprocess.run([executable, 'kill'], cwd=ROOT, capture_output=True)
    merging.install(ROOT)


def project(executable, env, exporter, destination, local_execution, *, full=False):
    identity = remote_prepare.projection_identity(exporter, local_execution)
    projections = project_config.Stamp(ROOT, destination, identity)
    current = projections.current()
    needs_sync = full and (not current or not generated.current(ROOT))
    if needs_sync or not current:
        if local_execution:
            bootstrap_config_exporter.write_projections(destination, exporter)
        else:
            remote_prepare.run(executable, env, exporter, destination=destination,
                               sync=['--if-stale'] if needs_sync else None)
        if (bootstrap_config_exporter.prepare_exporter() != exporter
                or remote_prepare.projection_identity(exporter, local_execution) != identity):
            raise ValueError('config projection inputs changed during preparation. Run prepare.py again.')
        projections.record()
    return needs_sync


def refresh_projections(*, offline=False):
    """Called under the preparation lock, only for the default prepared checkout."""
    if any(os.environ.get(key) for key in ('CI', 'HIRSEL_CONFIG_PROJECTIONS')):
        return
    destination = ROOT / project_config.PROJECTIONS
    if not (ROOT / project_config.STAMP).is_file():
        return
    local = ROOT / '.buckconfig.local'
    executable = ROOT / '.buck2/bin' / ('buck2-' + bootstrap.PIN['executable_sha256'])
    if not local.is_file() or not executable.is_file():
        raise ValueError('incomplete Buck2 setup. Run python3 tools/buck2/prepare.py.')
    remote = is_remote(local)
    exporter = bootstrap_config_exporter.prepare_exporter()
    identity = remote_prepare.projection_identity(exporter, not remote)
    if project_config.Stamp(ROOT, destination, identity).current():
        return
    if remote and (offline or generated.offline()):
        raise ValueError('stale config projections in offline mode. Run python3 tools/buck2/project_config.py.')
    if not remote and 'execution = local' not in local.read_text():
        raise ValueError('unknown Buck2 execution configuration. Run python3 tools/buck2/prepare.py.')
    route = 'on the configured RE pool' if remote else 'locally'
    print(f'buck2: refreshing stale config projections {route}', file=sys.stderr, flush=True)
    project(executable, {}, exporter, destination, not remote)


def configure_execution(local, local_execution, env):
    if local_execution:
        generated.write(local, LOCAL_CONFIG + '\n[test]\n' + test_executor_setting(ROOT))
        print('prepare: every action runs on this host (--local)', file=sys.stderr)
        return
    hook = remote_hook()
    reason = ('no remote-execution hook ($HIRSEL_BUCK2_REMOTE_CONFIG or '
              '~/.config/hirsel/buck2-remote-config)')
    if hook:
        remote = subprocess.run([str(hook), str(ROOT)], cwd=ROOT, capture_output=True, text=True, env=env)
        if remote.returncode == 0 and is_remote(local):
            return
        reason = f'{hook} exited {remote.returncode}' + (f': {remote.stderr.strip()}' if remote.stderr.strip() else '')
    if is_remote(local):
        print(f'prepare: kept {local.name}; {reason}', file=sys.stderr)
        return
    raise ValueError(f'no remote-execution configuration: {reason}')


if __name__ == '__main__':
    sys.exit(main())
