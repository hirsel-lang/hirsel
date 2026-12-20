#!/usr/bin/env python3
"""Collect release notices from the shipped files and native pins.

    notices.py --write [--bundle DIR]   rewrite every Linux host's record (NOTICES.md, NOTICES-aarch64.md)
    notices.py --check                 check the declared shipped files and each host's record
    notices.py --check-native           verify native texts against each Linux host record

No SPDX-to-text substitution: retain the actual upstream texts, including nested
C/assembly notices. Paths in the result are relative and timestamps are absent.
"""
import difflib
import fnmatch
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import sys
import tarfile
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
try:
    from tools.lib import hcfg
    from tools.lib.hashutil import sha256_file as sha256
except ModuleNotFoundError:
    sys.path.insert(0, str(ROOT))
    from tools.lib import hcfg
    from tools.lib.hashutil import sha256_file as sha256
SOURCES = Path(__file__).with_name('notice-sources.json')
LICENSE_NAME = re.compile(r'^(licen[cs]e|copying|copyright|notice)([._-].*)?$', re.I)
NOTICES = 'NOTICES.md'
NATIVE_SKIP = {'test', 'tests', 'unittests', 'docs', 'utils'}
# Written only by a PGO-use build, or when the signed offline docs sidecar is bundled.
OPTIONAL_ENTRIES = {'hirsel.profdata', 'share'}


class NoticeRefusal(ValueError):
    """A notice policy violation in declared or checksum-verified inputs."""


def notice_sources(target=None):
    sources = json.loads(SOURCES.read_text())
    product = hcfg.product(SOURCES.with_name('product.hcfg'))
    if target is None:
        target = host_target()
    llvm = product['hosts'][target]['llvm_library']
    files = sources['files']
    files[llvm] = files.pop('@llvm_library@')
    if host := sources['host_overrides'].get(target):
        sources['notice_record'] = host['notice_record']
        sources['host_runtimes'].update(host['host_runtimes'])
        components = sources['native']
        for entry in files.values():
            if name := entry.get('native'):
                pin = name + host['native_suffix']
                components[pin] = components[name] | host['components'].get(name, {})
                entry['native'] = pin
    return sources, llvm


def record_hosts():
    """The Linux hosts, each with a committed record: NOTICES.md or its `host_overrides` notice_record."""
    hosts = hcfg.product(SOURCES.with_name('product.hcfg'))['hosts']
    return [target for target, host in hosts.items() if host['platform'].startswith('Linux-')]


def host_target():
    from product import host_target
    return host_target(hcfg.product(SOURCES.with_name('product.hcfg'))['hosts'])


def file_inventory(bundle):
    return {p.relative_to(bundle).as_posix(): sha256(p)
            for p in sorted(bundle.rglob('*'))
            if p.is_file() and 'notices' not in p.relative_to(bundle).parts
            and p.name != 'hirsel-build.json'}


def lock_records(path):
    """llvm-23.lock: one record per line, `key field...`; `#` starts a comment."""
    records = {}
    for line in path.read_text().splitlines():
        fields = line.split('#', 1)[0].split()
        if fields:
            records.setdefault(fields[0], []).append(fields[1:])
    return records


def native_texts(archive, sources):
    """The rule in notice-sources.json `native_text_rule`, over the locked source archive."""
    components = sources['native'].values()
    directories = {d for component in components for d in component['source_dirs']}
    named = {path for component in components for path in component['licenses']}
    texts = {}
    with tarfile.open(archive) as source:
        for member in source:
            parts = PurePosixPath(member.name).parts[1:]
            if not member.isfile() or not parts or '..' in parts:
                continue
            relative = '/'.join(parts)
            if relative in named:
                texts[relative] = source.extractfile(member).read()
            if not any(relative.startswith(d + '/') for d in directories) or NATIVE_SKIP & set(parts[:-1]):
                continue
            data = source.extractfile(member).read()
            if LICENSE_NAME.fullmatch(parts[-1]) or (b'\0' not in data and re.search(rb'copyright', data, re.I)):
                texts[relative] = data
    if named - texts.keys():
        raise ValueError(f'source archive lacks license texts: {sorted(named - texts.keys())}')
    return texts


def llvm_archive(pins, component=None):
    if component is None:
        url, digest = pins['source_url'][0][0], pins['source_sha256'][0][0]
        given = os.environ.get('HIRSEL_LLVM_SOURCE_ARCHIVE')
    else:
        (digest, _, asset), = pins[component]
        url = f"{pins['asset_pool'][0][0]}/{asset}"
        given = None
    cache = Path(os.environ.get('XDG_CACHE_HOME') or Path.home() / '.cache') / 'hirsel/llvm-source'
    path = Path(given) if given else cache / (digest + '.tar.xz')
    if not path.exists():
        cache.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=cache, delete=False) as partial, urllib.request.urlopen(url) as response:
            shutil.copyfileobj(response, partial)
        if sha256(Path(partial.name)) != digest:
            os.unlink(partial.name)
            raise ValueError(f'{url} does not have the locked SHA-256')
        os.replace(partial.name, path)
    if sha256(path) != digest:
        raise ValueError(f'{path} does not have the locked SHA-256')
    return path


def inventory(root, sources, recorded=None, texts=None):
    """Derive the installation inventory, reusing text hashes only for the same LLVM source."""
    recorded = recorded or {}
    files = sources['files']
    pins = lock_records(root / sources['llvm_lock'])
    source = dict(url=pins['source_url'][0][0], sha256=pins['source_sha256'][0][0])
    old_native = {row['path']: row for row in recorded.get('native', [])}
    native = []
    for pattern, entry in sorted(files.items()):
        if 'native' not in entry:
            continue
        component = sources['native'][entry['native']]
        (digest, size, asset), = pins[entry['native']]
        if texts is None:
            old = old_native.get(pattern, {})
            kept = old.get('texts') if old.get('source') == source else None
        else:
            kept = [dict(path=path, sha256=hashlib.sha256(data).hexdigest()) for path, data in sorted(texts.items())
                    if path in component['licenses'] or any(path.startswith(d + '/') for d in component['source_dirs'])]
        native.append(dict(path=pattern, lock=entry['native'], sha256=digest, size=int(size), asset=asset,
                           source=source, static=component['static'], note=component['static_note'], texts=kept))
    runtimes = {name: dict({k: v for k, v in runtime.items() if k != 'texts'},
                           texts=[dict(path=path, upstream=upstream, sha256=sha256(root / path))
                                  for path, upstream in sorted(runtime['texts'].items())])
                for name, runtime in sorted(sources['host_runtimes'].items())}
    return dict(schema=1, files=[dict(path=pattern, **entry) for pattern, entry in files.items()],
                native=native, host_runtimes=runtimes, external=sources['external'])


def render(recorded, darwin_scope=None):
    """NOTICES.md: tables for readers, then the inventory they are rendered from."""
    intro = darwin_scope or (
        'Generated by `tools/toolchain-dist/notices.py --write` from `tools/toolchain-dist/notice-sources.json`, '
        '`tools/native-toolchain/llvm-23.lock` and the locked LLVM sources. '
        'Release packaging checks the installed files and retains the license texts under `notices/`.')
    out = ['# Distribution notices', '', intro, '',
           'Code Hirsel adapts into its own sources is listed in [licenses/NOTICES.md](licenses/NOTICES.md). '
           'Hirsel itself is under [LICENSE](LICENSE).', '',
           '## Shipped files', '', '| Path | Contents | Notices |', '|---|---|---|']
    for entry in recorded['files']:
        if 'native' in entry:
            notices = f'native component `{entry["native"]}`, below'
        elif 'runtimes' in entry:
            notices = ', '.join(f'`{name}`' for name in entry['runtimes'])
        elif 'notice_dir' in entry:
            notices = f'LLVM licenses under `{entry["notice_dir"]}/`'
        else:
            notices = 'Hirsel'
        out.append(f'| `{entry["path"]}` | {entry["contents"]} | {notices} |')
    out += ['', '## Native components', '']
    for row in recorded['native']:
        out += [f'### `{row["path"]}`', '',
                f'llvm-23.lock `{row["lock"]}`: `{row["asset"]}`, {row["size"]} bytes, SHA-256 `{row["sha256"]}`. '
                f'Built from {row["source"]["url"]} (SHA-256 `{row["source"]["sha256"]}`), whose notices follow. '
                f'Runtimes linked statically: {", ".join(row["static"])}. {row["note"]}', '',
                '| Source file | SHA-256 |', '|---|---|']
        out += [f'| `{text["path"]}` | `{text["sha256"]}` |' for text in row['texts'] or []]
        out.append('')
    out += ['## C and C++ runtime notices', '']
    for name, runtime in recorded['host_runtimes'].items():
        out += [f'### {name}', '', f'{runtime["distribution"]} {runtime["package"]} {runtime["version"]}. {runtime["source"]}', '',
                '| Text | From | SHA-256 |', '|---|---|---|']
        out += [f'| [`{t["path"]}`]({t["path"]}) | `{t["upstream"]}` | `{t["sha256"]}` |' for t in runtime['texts']]
        out.append('')
    out += ['## Not shipped', '']
    out += [f'- {item["component"]}: {item["status"]}' for item in recorded['external']]
    out += ['', '## Inventory', '', '```json', json.dumps(recorded, indent=1, sort_keys=True), '```', '']
    return '\n'.join(out)


def recorded(root, name=NOTICES):
    text = (root / name).read_text()
    match = re.search(r'\n```json\n(.*)\n```\n$', text, re.S)
    if not match:
        raise ValueError(f'{NOTICES} has no inventory')
    return json.loads(match[1]), text


def stale_diff(current, written, text):
    """The unified diff from committed NOTICES.md to a current inventory, or None when fresh."""
    if current == written and render(written) == text:
        return None
    return ''.join(difflib.unified_diff(
        text.splitlines(keepends=True), render(current).splitlines(keepends=True),
        fromfile='committed ' + NOTICES, tofile='rendered ' + NOTICES))


def classify(path, sources):
    """The one `files` class that covers the shipped `path`."""
    if PurePosixPath(path).name == '.budget':
        raise ValueError(f'{path}: cache-size estimate is runtime state, not shipped content')
    classes = [p for p in sources['files'] if fnmatch.fnmatchcase(path, p)]
    if len(classes) != 1:
        raise NoticeRefusal(f'{path}: {"no notice covers this shipped file" if not classes else "classified twice: " + str(classes)}')
    return classes[0]


def declared_files(product, digest='0' * 64):
    """The libexec/hirsel paths of a Linux installation, from the declarations that put
    them there, without building it: the helpers product.hcfg names
    and the Darwin foreign kit.
    `digest` stands for each helper's build ID in its detached debug file's name."""
    import darwin_foreign
    from product import direct_installed_paths
    import hcfg
    helpers = set()
    for name, helper in product['helpers'].items():
        if helper.get('embedded'):
            continue
        helpers.add(f'libexec/hirsel/{name}')
        if name != 'store_retain':
            helpers.add(f'libexec/hirsel/.hirsel-debug/{digest}.debug')
            if source := helper.get('source_package'):
                program = hcfg.package(ROOT / 'core' / source)['program']
                helpers.update(direct_installed_paths(grant['fields'][0] for grant in program.get('grants') or []
                                                       if grant['case'] == 'InstalledDir'))
    registry = json.loads((ROOT / 'tools/native-toolchain/system-libraries.json').read_text())
    libraries = [f'{library}.tbd' for library in registry['apple_runtime']]
    return [*product['host_payload']['serving-pack'],
            *sorted(helpers),
            *('libexec/hirsel/darwin-foreign/' + path for path in darwin_foreign.installed(libraries))]


def check_declared(product=None, hosts=None):
    """Each declared shipped file of every Linux host is in exactly one `files` class (check_bundle's rule)."""
    from product import load
    product = product or load()
    files = declared_files(product)
    for target in hosts or record_hosts():
        sources, _ = notice_sources(target)
        for path in files:
            classify(path, sources)
    return files


def check_records():
    """Check pins, shipped classes and vendored texts without downloading LLVM."""
    records = []
    for target in record_hosts():
        sources, _ = notice_sources(target)
        name = sources.get('notice_record', NOTICES)
        written, text = recorded(ROOT, name)
        if diff := stale_diff(inventory(ROOT, sources, written), written, text):
            print(diff, end='')
            records.append(name)
    if records:
        raise NoticeRefusal(f'the checked-in notice records are stale: {", ".join(records)}; '
                            'run tools/toolchain-dist/notices.py --write')


def check_shipped(files, product=None):
    """Each declared file of a Linux installation is among the shipped `files`: a bundle
    rule that leaves one out (v0.4.4-pre shipped no Darwin foreign kit) refuses here."""
    from product import load
    declared = declared_files(product or load(), '[0-9a-f]' * 64)
    missing = sorted({path for path in declared if not any(fnmatch.fnmatchcase(file, path) for file in files)})
    if missing:
        raise ValueError(f'declared files the bundle does not ship: {missing}')


def check_bundle(bundle, sources, inventory, llvm_tree=None):
    """Every shipped file is in exactly one `files` class, and each native file is its pin."""
    allowed = set(sources['bundle_entries']) | OPTIONAL_ENTRIES | {'notices', 'hirsel-build.json', 'hirsel-host.json', 'compute'}
    present = {p.name for p in bundle.iterdir()}
    if present - allowed:
        raise ValueError(f'uninventoried bundle entries: {sorted(present - allowed)}')
    if set(sources['bundle_entries']) - present - OPTIONAL_ENTRIES:
        raise ValueError(f'missing bundle entries: {sorted(set(sources["bundle_entries"]) - present - OPTIONAL_ENTRIES)}')
    files = file_inventory(bundle)
    for path in files:
        classify(path, sources)
    tools = {}
    for row in inventory['native']:
        if row['lock'] in ('bootstrap_llvm', 'bootstrap_llvm_aarch64'):
            if not tools:
                archive = llvm_archive(lock_records(ROOT / sources['llvm_lock']), row['lock'])
                if archive.stat().st_size != row['size']:
                    raise NoticeRefusal('wrong LLVM archive size')
                with tarfile.open(archive) as source:
                    for member in source:
                        path = PurePosixPath(member.name).as_posix()
                        if path in ('bin/llvm-ar', 'bin/llvm-objcopy') and member.isfile():
                            tools[path] = hashlib.file_digest(source.extractfile(member), 'sha256').hexdigest(), member.size
            digest, size = tools.get(row['path'], (None, None))
        elif llvm_tree is not None:
            pinned = llvm_tree / row['path']
            digest, size = sha256(pinned), pinned.stat().st_size
        else:
            digest, size = row['sha256'], row['size']
        if files.get(row['path']) != digest or (bundle / row['path']).stat().st_size != size:
            raise ValueError(f'{row["path"]} is not the llvm-23.lock {row["lock"]} pin its notices cover')
    for pattern, entry in sources['files'].items():
        if entry.get('required') and not any(fnmatch.fnmatchcase(path, pattern) for path in files):
            raise ValueError(f'no shipped file matches {pattern}')
    return files


def generate(bundle, sources, *, llvm_tree=None):
    """Only add notices after checking the shipped files and native pins."""
    if llvm_tree is None:
        written, text = recorded(ROOT, sources.get('notice_record', NOTICES))
        checked = inventory(ROOT, sources, written)
    else:
        checked = inventory(ROOT, sources)
    before = check_bundle(bundle, sources, checked, llvm_tree)
    if llvm_tree is None:
        check_shipped(before)
    if not before or 'hirsel' not in before:
        raise ValueError('bundle has no compiler')
    pins = lock_records(ROOT / sources['llvm_lock'])
    native = native_texts(llvm_archive(pins), sources)
    current = inventory(ROOT, sources, texts=native)
    if llvm_tree is not None:
        text = render(current, darwin_scope=sources['scope'])
    else:
        stale = stale_diff(current, written, text)
        if stale:
            raise ValueError(f"{sources.get('notice_record', NOTICES)} is stale: run tools/toolchain-dist/notices.py --write\n{stale}")
    destination = bundle / 'notices'
    if destination.exists():
        raise ValueError('notices already exists; use a fresh bundle')
    manifest = dict(schema=1, scope=sources['scope'], components=[],
                    external=sources['external'], files=before,
                    inputs={})
    with tempfile.TemporaryDirectory(prefix='.notices-', dir=bundle.parent) as raw:
        stage = Path(raw)

        def retain(name, data):
            path = stage / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            return dict(path=name, sha256=hashlib.sha256(data).hexdigest())

        for row in current['native']:
            manifest['components'].append(dict(
                name=row['path'], lock=row['lock'], sha256=row['sha256'], source=row['source'], static=row['static'],
                selection=sources['native_text_rule'],
                texts=[dict(upstream=t['path'], **retain('native/llvm-project/' + t['path'], native[t['path']]))
                       for t in row['texts']]))
        for name, runtime in current['host_runtimes'].items():
            manifest['components'].append(dict(
                name=name, package=runtime['package'], version=runtime['version'], source=runtime['source'],
                texts=[dict(upstream=t['upstream'], **retain(f'native/{name}/' + PurePosixPath(t['path']).name,
                                                            (ROOT / t['path']).read_bytes()))
                       for t in runtime['texts']]))

        for name in sources['adapted_source_notices']:
            retain('adapted-source/' + name, (ROOT / name).read_bytes())
        retain('HIRSEL-LICENSE', (ROOT / 'LICENSE').read_bytes())
        retain(NOTICES, text.encode())
        for name in [sources['llvm_lock'], 'tools/toolchain-dist/notice-sources.json',
                     'tools/toolchain-dist/notices.py',
                     *[pin for component in sources['external'] for pin in component.get('pins', [])]]:
            manifest['inputs'][name] = sha256(ROOT / name)
        manifest['notice_files'] = {p.relative_to(stage).as_posix(): sha256(p) for p in sorted(stage.rglob('*')) if p.is_file()}
        (stage / 'manifest.json').write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')
        if file_inventory(bundle) != before:
            raise ValueError('bundle changed while collecting notices')
        shutil.copytree(stage, destination)
    return manifest


def collect(bundle, target):
    return generate(bundle, notice_sources(target)[0])


def collect_darwin(bundle, llvm_tree):
    from darwin_host import TARGET

    sources, llvm = notice_sources(TARGET)
    files = sources['files']
    del files['libexec/hirsel/.hirsel-debug/*.debug']
    del files['link/kit/*-linux-gnu/*'], files['link/kit/aarch64-apple-ios*/*.tbd'], files['hirsel.profdata']
    files['bin/ld.lld'] = dict(native='darwin_llvm', contents='the Mach-O linker')
    for path in ('bin/llvm-ar', 'bin/llvm-objcopy'):
        if (llvm_tree / path).is_file():
            files[path]['native'] = 'darwin_llvm'
        else:
            del files[path]
    files[llvm] = dict(native='darwin_llvm', contents="the compiler's LLVM library")
    files['libexec/hirsel/*.dSYM/*'] = dict(contents='detached debug information for the platform executables')
    sources.update(
        scope='Apple Silicon macOS installation prefix. The runtime and Exec helper are built from Hirsel sources.',
        host_runtimes={},
        external=[dict(component='macOS libSystem, CoreFoundation, Security, libiconv, libc++ and libz',
                       status='System dependencies. The bundle supplies Hirsel-generated link stubs for programs.')])
    return generate(bundle, sources, llvm_tree=llvm_tree)


def native_records(write, bundle=None):
    """Open the verified LLVM archive once for both host inventories."""
    texts = None
    stale = False
    for target in record_hosts():
        sources, _ = notice_sources(target)
        if texts is None:
            texts = native_texts(llvm_archive(lock_records(ROOT / sources['llvm_lock'])), sources)
        current = inventory(ROOT, sources, texts=texts)
        name = sources.get('notice_record', NOTICES)
        if write:
            if bundle is not None and target == host_target():
                check_bundle(bundle, sources, current)
            (ROOT / name).write_text(render(current))
        elif diff := stale_diff(current, *recorded(ROOT, name)):
            print(diff, end='')
            stale = True
    if stale:
        raise NoticeRefusal('the checked-in notice records are stale')


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument('--write', action='store_true')
    action.add_argument('--check', action='store_true')
    action.add_argument('--check-native', action='store_true')
    parser.add_argument('--bundle', type=Path, help='check this installation before writing')
    args = parser.parse_args()
    if args.bundle is not None and not args.write:
        parser.error('--bundle requires --write')
    try:
        if args.check:
            check_declared()
            check_records()
        else:
            native_records(args.write, args.bundle)
    except NoticeRefusal as error:
        parser.exit(2, f'notices: {error}\n')
