"""Select formatter cases and their parse modes from the declaring package manifests."""
from contextlib import contextmanager
import hashlib
from pathlib import Path
import re
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from tools.lib import hcfg


SUFFIXES = ('.hirsel', '.hcfg')
SOURCE_ROOTS = ('core/core', 'core/std', 'core/front/cases', 'core/programs', 'core/langarena')
FIXTURE_EXPECTATION = re.compile(r'^\s*//\s*expect:\s*(refuse|gap|resource)\b', re.MULTILINE)
HEX64 = re.compile('[0-9a-f]{64}')
PRODUCER = 'tools/self-hosting/config_export.py corpus'


def under(path, *roots):
    return any(path == root or path.startswith(root + '/') for root in roots)


def expectation(data):
    """The fixture's original-byte contract line: refusal, gap and resource fixtures keep their bytes."""
    text = data.decode(errors='replace') if isinstance(data, bytes) else data
    if match := FIXTURE_EXPECTATION.search(text):
        return match.group(1), text[match.start():].strip().splitlines()[0]
    return None


@contextmanager
def declared_projection(path, sha256):
    """Read manifest projections only from the pinned offline corpus projection file."""
    if not isinstance(sha256, str) or not HEX64.fullmatch(sha256):
        raise ValueError('invalid config projections digest')
    raw = Path(path).read_bytes()
    if hashlib.sha256(raw).hexdigest() != sha256:
        raise ValueError(f'{path}: config projections differ from pin')
    with tempfile.TemporaryDirectory(prefix='hirsel-projections-') as scratch:
        private = Path(scratch) / 'config-projections.json'
        private.write_bytes(raw)
        private.chmod(0o400)

        def project(manifest, data=None):
            try:
                return hcfg.projected(ROOT / manifest, projections=private, input_bytes=data)
            except hcfg.ProjectionUnavailable as error:
                raise ValueError(f'{manifest}: stale config projections {path}; run `{PRODUCER}`') from error
        yield project


@contextmanager
def development_projection():
    """Project the corpus with the exporter the shared development producer builds from this checkout."""
    sys.path.insert(0, str(ROOT / 'tools/self-hosting'))
    import config_export

    with tempfile.TemporaryDirectory(prefix='hirsel-corpus-') as scratch:
        work = Path(scratch).resolve()
        try:
            config_export.build_development(work / 'exporter')
            binding = work / 'exporter/binding.json'
            digest, _ = config_export.project_corpus(binding, hashlib.sha256(binding.read_bytes()).hexdigest(),
                                                     work / 'projections.json', root=ROOT)
        except config_export.bootstrap.Refused as error:
            raise ValueError(f'config projections: {error}') from error
        with declared_projection(work / 'projections.json', digest) as project:
            yield project


def declared_foreign_sources(manifests, project):
    """Every source file its package manifest declares as a foreign module."""
    foreign = set()
    for manifest in manifests:
        projection = project(manifest)
        document = projection['value']
        if projection['root'] == 'pkg_v1.Workspace':
            document = hcfg.option(document['root_package'])
        if not document:
            continue
        for module, _ in hcfg.option(document['foreign']) or []:
            matches = [source for source, declared in document['sources'] if declared == module]
            if len(matches) == 1:
                foreign.add(str(Path(manifest).parent / matches[0]))
    return foreign


def case_mode(path, foreign):
    if Path(path).suffix == '.hcfg':
        return 'data'
    if path in foreign:
        return 'foreign'
    if under(path, 'core/core') and not under(path, 'core/core/tests'):
        return 'signatures'
    return 'source'


def corpus(paths, read, project):
    """Every Hirsel and HCFG path with its mode and any original-byte contract."""
    paths = [path for path in paths if path.endswith(SUFFIXES)]
    foreign = declared_foreign_sources([p for p in paths if Path(p).name == 'hirsel.hcfg'], project)
    return {path: (case_mode(path, foreign), expectation(read(path))) for path in paths}


def checked(paths, read, project, manifests):
    """The changed or whole-tree cases the source check formats, all with formattable bytes."""
    candidates = [path for path in paths if path.endswith(SUFFIXES)]
    if not candidates:
        return {}
    foreign = declared_foreign_sources([p for p in manifests if Path(p).name == 'hirsel.hcfg'], project)
    return {path: case_mode(path, foreign) for path in candidates
            if (Path(path).suffix == '.hcfg' or under(path, *SOURCE_ROOTS) or path in foreign)
            and 'reports' not in Path(path).parts
            and not expectation(read(path))}
