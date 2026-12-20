"""LangArena port inputs, grants and the pinned upstream Rust control."""
import hashlib
from pathlib import Path
from std_native import library_sources

ROOT = Path(__file__).resolve().parents[2]


RUST_REVISION = '3c9f84ddaeec834c0631747cb789e8cfd602f993'
RUST_SHA256 = '07c8fc535e888d4737bcb9e2ac6e96f3c67a9d0b297b5aab295a75c0d579ae96'


def rust_control(root):
    digest = hashlib.sha256()
    files = {}
    for path in [root / 'Cargo.toml', root / 'Cargo.lock', *sorted((root / 'src').rglob('*'))]:
        if path.is_dir():
            continue
        name = path.relative_to(root).as_posix()
        data = path.read_bytes()
        digest.update(name.encode() + b'\0' + hashlib.sha256(data).digest())
        files[name] = data
    if digest.hexdigest() != RUST_SHA256:
        raise ValueError(f'{root}: expected LangArena {RUST_REVISION} Rust SHA-256 {RUST_SHA256}')
    return files


def inputs(root, module, source=None):
    core = {'name': 'core', 'version': '1'}
    std = {'name': 'std', 'version': '1'}
    app = {'name': 'langarena', 'version': '1'}
    def files(directory):
        return [{'file': str(p.resolve()), 'modules': list(p.relative_to(directory).with_suffix('').parts),
                 'signatures': directory.name in ('core', 'std')}
                for p in sorted(directory.rglob('*.hirsel')) if 'tests' not in p.relative_to(directory).parts or directory.name == 'langarena']
    libraries = library_sources(root / 'core/std', True)
    ports = files(root / 'core/langarena')
    if module == 'layout/numeric/pack':
        ports = [p for p in ports if p['modules'] in (['helper'], ['harness'], module.split('/'))]
    if source:
        next(p for p in ports if p['modules'] == module.split('/'))['file'] = str(source)
    return {'core': core, 'packages': [
        {'package': core, 'sources': library_sources(root / 'core/core', True), 'dependencies': []},
        {'package': std, 'sources': libraries, 'dependencies': [core]},
        {'package': app, 'sources': ports, 'dependencies': [core, std]}]}


def grant_args(module, directory):
    grants = ['--grant', 'Stdout', '--dir', str(directory)]
    if module in ('suite', 'matmul', 'tests/waiting'):
        grants.extend(['--grant', 'Tasks'])
    return grants
