import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
try:
    from tools.lib import hdata
except ModuleNotFoundError:
    sys.path.insert(0, str(ROOT))
    from tools.lib import hdata

REALTIME = ROOT / 'core/programs/realtime_cohort'

# Store content omits tests, vectors and runners. These commits supply them, subject to
# reproducing the cohort's library roots with the same v7 bindings as core/vendor.
REALTIME_SOURCE = ('https://github.com/hirsel-lang/realtime', 'b77fc5fd668b9357e8e7326083a6a187469fde38')
QUIC_SOURCE = ('https://github.com/hirsel-lang/quic', '0fa779e0a0fe9ab83d7ae131b49a0fd1dd874133')


def verify_vendor(vendor, root):
    digest = root.removeprefix('sha256:')
    path = vendor / digest[:2] / digest[2:]
    identity = hashlib.sha256()
    for data in (b'hirsel.library-root.v1', path.read_bytes()):
        identity.update(len(data).to_bytes(8, 'little'))
        identity.update(data)
    if identity.hexdigest() != digest:
        raise ValueError(f'{path}: vendored content does not match {root}')


def repositories(pinset, compiler):
    groups = {}
    package = hdata.read(pinset / 'hirsel.hdata', 'pkg_v1.Package', compiler)
    for alias, binding in package['dependencies']:
        if binding['case'] == 'Toolchain':
            continue
        pin = binding['fields']
        if binding['case'] != 'Published' or not re.fullmatch(r'sha256:[0-9a-f]{64}', pin.get('root', '')):
            raise ValueError(f'{pinset}: {alias} needs an exact published root')
        locator = pin['locator']
        if locator['case'] == 'Store':
            if pin['package'] != f'hirsel.ai/{alias}' or not re.fullmatch(r'[a-z][a-z0-9_]*', alias):
                raise ValueError(f'{pinset}: {alias} does not match {pin["package"]}')
            verify_vendor(pinset.parents[1] / 'vendor', pin['root'])
            url, rev = QUIC_SOURCE if alias == 'quic' else REALTIME_SOURCE
            member = None if alias == 'quic' else alias
        elif locator['case'] == 'Git':
            fields = locator['fields']
            url, rev = fields['url'], fields['rev']
            if not re.fullmatch(r'[0-9a-f]{40}', rev) or hdata.option(fields['reference']) is not None:
                raise ValueError(f'{pinset}: {alias} must name a full commit without a reference')
            member = hdata.option(fields['dir'])
        else:
            raise ValueError(f'{pinset}: {alias} is not an exact Git or Store binding')
        revision = f'git:{url}#{rev}' + (f'/{member}' if member is not None else '')
        groups.setdefault((url, rev, locator['case']), {})[alias] = {
            'package': f'{pin["package"]}@{pin["major"]}',
            'root': pin['root'],
            'revision': revision,
            'member': member or '.',
        }
    return groups


def checkout_revision(stage, url, rev, *, env=None):
    if not re.fullmatch(r'[0-9a-f]{40}', rev):
        raise ValueError(f'{url}: {rev!r} is not a full commit')
    stage.mkdir(parents=True)
    git = ['git', '-C', str(stage), '-c', 'advice.detachedHead=false']
    for command in (['init', '--quiet'], ['fetch', '--quiet', '--depth', '1', url, rev],
                    ['checkout', '--quiet', '--detach', 'FETCH_HEAD']):
        subprocess.run(git + command, check=True, env=env)
    if (head := subprocess.check_output(git + ['rev-parse', 'HEAD'], text=True, env=env).strip()) != rev:
        raise ValueError(f'{url}: fetched {head}, but the pinset binds {rev}')
    if not (stage / 'hirsel.lock').is_file():
        raise ValueError(f'{url}#{rev}: the workspace has no lock')


def store_manifests(pinset, stage, members, compiler):
    lock = hdata.read(pinset.parent / 'hirsel.lock', 'pkg_v1.Lock', compiler)
    rows = {key: row['kind']['fields'] for key, row in lock['packages'] if row['kind']['case'] == 'Published'}
    roots = {key: row['root'] for key, row in rows.items()}

    def binding(match):
        # The lock may bind a later major than the pinned commit names.
        keys = [key for key in roots if key.rpartition('@')[0] == match[2]]
        if len(keys) != 1:
            raise ValueError(f'{pinset}: the lock binds {match[2]} {len(keys)} times')
        major = keys[0].rpartition('@')[2]
        return f'{match[1]}{major}{match[3]}root: "{roots[keys[0]]}", locator: Store, authority:'

    for source in members.values():
        if roots.get(source['package']) != source['root']:
            raise ValueError(f'{pinset}: {source["package"]} does not match the locked root')
        path = stage / source['member'] / 'hirsel.hdata'
        text = path.read_text().replace('min_hirsel: "0.5.0"', 'min_hirsel: "0.6.0"')
        # The cohort takes a repository's root package without the workspace around it.
        text = re.sub(r'\Apkg_v1\.Workspace\(.*?root_package: Some\((Package\(.*\))\)\s*\)\s*\Z', r'pkg_v1.\1\n', text,
                      flags=re.S)
        text = re.sub(r'(Published\(\s*package: "([^"]+)",\s*major: )\d+(,\s*)'
                      r'root: "sha256:[0-9a-f]{64}",\s*locator: .*?authority:', binding, text, flags=re.S)
        # A package rebuilt on new roots has its own version, and the version is part of its root.
        text = re.sub(r'(\bversion: )"[^"]+"', rf'\1"{rows[source["package"]]["version"]}"', text, count=1)
        path.write_text(text)


def check_members(stage, members, compiler):
    for source in members.values():
        source['directory'] = stage / source['member']
        manifest = source['manifest'] = hdata.package(source['directory'], compiler)
        found = f'{manifest["name"]}@{manifest["version"].split(".")[0]}'
        if found != source['package']:
            raise ValueError(f'{source["revision"]} holds {found}, but the pinset binds {source["package"]}')


def verify_store(work, members, compiler):
    lock = hdata.read(work / 'hirsel.lock', 'pkg_v1.Lock', compiler)
    rows = {key: row['kind']['fields'] for key, row in lock['packages'] if row['kind']['case'] == 'Member'}
    for source in members.values():
        row = rows.get(source['package'])
        if (not row or row['dir'] != str(Path('source') / source['member'])
                or hdata.option(row['exact_root']) != source['root']):
            raise ValueError(f'{source["revision"]} did not reproduce {source["package"]} at {source["root"]}')


def hirsel(compiler, command, workspace, *arguments, package='.', env=None):
    """Run `hirsel COMMAND PACKAGE` from WORKSPACE: the native CLI takes a package path only
    relative to, and inside, its working directory."""
    subprocess.run([Path(compiler).absolute(), command, package, *arguments], cwd=workspace, check=True,
                   env=env, stdout=sys.stderr)


def stage_members(pinset, stage, revision, members, compiler, *, fetch=False, env=None, package_store=None):
    url, rev, locator = revision
    stage = stage.absolute()
    options = ['--package-store', Path(package_store).absolute()] if package_store else []
    if locator == 'Git':
        checkout_revision(stage, url, rev, env=env)
        check_members(stage, members, compiler)
        if fetch:
            fetch_workspace(compiler, stage, *options, env=env)
        return

    stage.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=stage.parent) as scratch:
        work = Path(scratch)
        source = work / 'source'
        checkout_revision(source, url, rev, env=env)
        if (url, rev) == REALTIME_SOURCE:
            # Distinguish RoomIn.PartEnd from std.http.MultipartEvent.PartEnd until the
            # realtime source pin includes the qualified pattern used by the vendored SFU.
            # The vendored moq and webrtc_sfu also pass these arguments without `take`.
            # PUBLISH_DONE may wait for send room under the pinned QUIC, which moq's law must allow.
            subprocess.run(['git', 'apply', REALTIME / 'room_part_end.patch', REALTIME / 'argument_modes.patch',
                            REALTIME / 'send_room_law.patch'], cwd=source, check=True, env=env)
        store_manifests(pinset, source, members, compiler)
        check_members(source, members, compiler)
        if (url, rev) == REALTIME_SOURCE:
            (source / 'hirsel.hdata').unlink()

        # Resolve the source members alongside the exact published bindings. The
        # resolver computes each member's canonical root before coalescing them.
        shutil.copytree(pinset, work / 'pins')
        shutil.copytree(pinset.parents[1] / 'vendor', work / 'store')
        paths = [str(Path('source') / item['member']) for item in members.values()]
        hdata.workspace(work, ['pins', *paths])
        offline = ['--offline', '--package-store', work / 'store']
        hirsel(compiler, 'lock', work, *offline, env=env)
        verify_store(work, members, compiler)

        (work / 'hirsel.hdata').unlink()
        if (url, rev) == REALTIME_SOURCE:
            hdata.workspace(source, members)
        hirsel(compiler, 'lock', source, *offline, env=env)
        # A test-only binding needs a separate hirsel.test.lock for frozen consumers.
        for item in members.values():
            if item['manifest']['tests']['dependencies']:
                hirsel(compiler, 'check', source, *offline, package=item['member'], env=env)
                break
        if fetch:
            fetch_workspace(compiler, source, '--frozen', *options, env=env)
        source.rename(stage)
        for item in members.values():
            item['directory'] = stage / item['member']


def fetch_workspace(compiler, checkout, *options, env=None):
    hirsel(compiler, 'fetch', checkout, *options, env=env)


def stage(pinset, stage, compiler=None, *, fetch=False, env=None, package_store=None):
    sources = {}
    for index, (revision, members) in enumerate(repositories(pinset, compiler).items()):
        checkout = stage / str(index)
        stage_members(pinset, checkout, revision, members, compiler, fetch=fetch, env=env,
                      package_store=package_store)
        for alias, source in members.items():
            member = source['member']
            key = alias if member == '.' else member
            if key in sources:
                raise ValueError(f'{pinset}: multiple packages stage as {key}')
            sources[key] = source
    return sources


def stage_repository(directory, compiler, name, alias, cohort):
    matches = [(revision, members) for revision, members in repositories(cohort, compiler).items()
               if alias in members]
    if not matches:
        raise ValueError(f'{cohort}: missing {alias} pin')
    (revision, members), = matches
    member = members[alias]['member']
    checkout = directory / (name if revision[2] == 'Store' else f'{name}-{revision[1]}')
    directory.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f'{name}-', dir=directory) as scratch:
        staged = Path(scratch) / 'source'
        stage_members(cohort, staged, revision, members, compiler, fetch=True)
        if checkout.exists():
            checkout = Path(scratch).with_suffix('.ready')
        staged.rename(checkout)
    return checkout, checkout / member


def realtime(directory, compiler, cohort=REALTIME):
    checkout, _ = stage_repository(directory, compiler, 'realtime', 'dtls', cohort)
    return checkout


def quic(directory, compiler, cohort=REALTIME):
    _, package = stage_repository(directory, compiler, 'quic', 'quic', cohort)
    return package
