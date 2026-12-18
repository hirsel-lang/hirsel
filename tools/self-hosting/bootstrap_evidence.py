"""Check the compiler harness's fresh observations and deterministic payloads."""

import hashlib
import stat

import bootstrap
from bootstrap_seed import require

CHAIN = ('c1', 'c2', 'c3', 'c3-again')
WORKERS = ('hirsel', 'libexec/hirsel/pack_host', 'libexec/hirsel/pin_reader',
           'libexec/hirsel/store_tool', 'libexec/hirsel/fleet_link', 'libexec/hirsel/certs_host')


def inventory(root):
    require(root.is_dir() and not root.is_symlink(), f'missing inventory: {root}')
    rows = {}
    digest = hashlib.sha256()
    for path in sorted(root.rglob('*')):
        name = path.relative_to(root).as_posix()
        info = path.lstat()
        if stat.S_ISDIR(info.st_mode):
            continue
        require(stat.S_ISREG(info.st_mode), f'non-regular input: {path}')
        mode = stat.S_IMODE(info.st_mode)
        size = info.st_size
        sha = bootstrap.sha256(path)
        rows[name] = (mode, size, sha)
        digest.update(f'{name}\0{mode:04o}\0{size}\0{sha}\n'.encode())
    require(rows, f'empty inventory: {root}')
    return digest.hexdigest(), rows


def payloads(work, stages, required):
    previous = None
    for stage in stages:
        root = work / stage['stage'] / 'payload'
        digest, files = inventory(root)
        for name in WORKERS:
            require(name in files and files[name][0] & 0o111 and files[name][1],
                    f'omitted worker: {name}')
        require(files['hirsel'][1:] == (stage['bytes'], stage['produced']),
                'payload compiler differs from producer output')
        if stage['stage'] == 'c1':
            continue
        require(set(files) == set(required), f'incomplete or undeclared payload in {root}')
        if previous:
            other, prior = previous
            for name, row in files.items():
                require(row == prior[name] and bootstrap.identical(other / name, root / name),
                        f'no fixed point: {root / name}')
        previous = root, files
    return digest


def observed(row, name, producer, rc, binding):
    require(row['stage'] == name and row['qualified'] is True and not row.get('unqualified'),
            f'unqualified stage: {name}')
    require(type(row['rc']) is int and row['rc'] == rc, f'{name}: expected exit {rc}')
    require(row['ran'] == producer, f'wrong predecessor: {name}')
    require(row['observed_execs'] == [{'path': '/program', 'sha256': producer}],
            f'{name}: missing producer or undeclared tool')
    allowed = {'/program', *(obj['path'] for obj in binding['objects'])}
    require('/program' in row['observed_files'] and set(row['observed_files']) <= allowed,
            f'{name}: undeclared file input')
    require(row['network_hits'] == [] and row['forbidden_hits'] == [] and row['isolated'] is True,
            f'{name}: missing isolation or forbidden input')
    require(type(row['peak_bytes']) is int and 0 < row['peak_bytes'] <= 2 << 30,
            f'{name}: missing or excessive memory peak')


def check_receipt(receipt, work, seed, inputs, required):
    require(receipt['seed']['sha256'] == seed, 'seed substitution')
    require(receipt['input'] == inputs, 'changed frozen input')
    require(bootstrap.sha256(inputs['stdin']) == inputs['sha256'], 'changed compiler input')
    for role in ('producer', 'target'):
        for obj in inputs[role]['objects']:
            require(bootstrap.sha256(obj['frozen']) == obj['sha256'], 'changed runtime input')
    stages = receipt['stages']
    require([s['stage'] for s in stages] == list(CHAIN), 'missing or repeated bootstrap stage')
    target = inputs['target']['pin']
    prior = seed
    for stage in stages:
        name = stage['stage']
        binding = inputs['producer' if name == 'c1' else 'target']
        observed(stage, name, prior, 0, binding)
        require(stage['producer'] == binding['pin'] and stage['target'] == target, f'{name}: changed kit')
        require(stage['bytes'] > 0 and stage['produced'], f'{name}: cached no-op')
        prior = stage['produced']
    for pair in ('c2 = c3', 'c3 = c3-again'):
        require(receipt['compared'][pair] is True, f'no fixed point: {pair}')
    require(len({s['produced'] for s in stages[1:]}) == 1, 'no fixed point: compiler')
    programs = receipt['programs']
    require(programs['pipe']['qualified'] is True and not programs['pipe'].get('unqualified'),
            'unqualified pipe')
    require(receipt['qualified'] is True, 'unqualified bootstrap')
    for name, _, code in (bootstrap.GOOD, bootstrap.PIPE, bootstrap.WRONG_ERROR):
        build = programs[name]
        observed(build, name, prior, 0, inputs['target'])
        run = build['run']
        observed(run, name + '-run', build['produced'], code, inputs['target'])
        out = work / name / 'out'
        require(out.is_file() and not out.is_symlink() and out.stat().st_size == build['bytes'] > 0
                and bootstrap.sha256(out) == build['produced'], f'{name}: changed consumer')
        require(build['producer'] == build['target'] == run['producer'] == target,
                f'{name}: changed consumer kit')
        for stream in ('out', 'stderr'):
            require((work / run['stage'] / stream).stat().st_size == 0, f'{name}: unexpected {stream}')
    require(programs['wrong-error']['refused'] ==
            'program wrong-error: a write error other than Closed on a closed standard output (exit 4)',
            'missing wrong-error refusal')
    require(programs['bad']['refused'] == 'stage bad: ' + bootstrap.BAD[2], 'missing source refusal')
    return payloads(work, stages, required)
