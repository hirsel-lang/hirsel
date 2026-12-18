"""Check the compiler harness's fresh observations and deterministic payloads."""

import hashlib
from pathlib import PurePosixPath
import stat

import bootstrap
from bootstrap_seed import decode, require

CHAIN = ('c1', 'c2', 'c3', 'c3-again')
UNITS = 'core-packages/images/units.json'
WORKER_DIR = 'libexec/hirsel/'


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


def worker_input(directory, group, frozen, units, shell):
    path = directory / 'worker-inputs' / ('published-' + group)
    require(frozen['stdin'] == str(path) and not path.is_symlink() and bootstrap.sha256(path) == frozen['sha256'],
            f'{group}: changed worker input')
    require(units and units[-1]['unit'] == 'main', f'{group}: missing worker units')
    specs = [f"{u['unit']}:{u['bytes']}" for u in units]
    require(frozen['args'] == ['standalone', '--shell', str(shell['bytes']), '--descriptor', shell['descriptor'], *specs],
            f'{group}: changed worker arguments')
    with path.open('rb') as stream:
        require(hashlib.sha256(stream.read(shell['bytes'])).hexdigest() == shell['sha256'],
                f'{group}: changed worker shell')
        for unit in units:
            size = unit['bytes']
            require(type(size) is int and 0 < size <= path.stat().st_size, f'{group}: invalid unit length')
            data = stream.read(size)
            require(len(data) == size and hashlib.sha256(data).hexdigest() == unit['sha256'],
                    f'{group}: changed worker unit')
        require(not stream.read(1), f'{group}: undeclared worker input')


def payloads(work, stages, required, target, shell, *, c1_producer=None):
    groups = {name.removeprefix(WORKER_DIR) for name in required if name.startswith(WORKER_DIR)}
    require('graph' in groups and UNITS in required, 'missing Direct worker or unit inventory')
    previous = None
    for stage in stages:
        root = work / stage['stage'] / 'payload'
        digest, files = inventory(root)
        require(set(stage['workers']) == groups, 'missing or unexpected worker observations')
        require(UNITS in files, 'missing worker unit inventory')
        units = decode((root / UNITS).read_bytes())
        require(set(units) == groups, 'missing or unexpected worker units')
        w_producer = c1_producer if stage['stage'] == 'c1' and c1_producer is not None else target
        for group in groups:
            name = WORKER_DIR + group
            worker = stage['workers'][group]
            observed(worker, 'worker-' + group, stage['produced'], 0, w_producer)
            worker_input(root.parent, group, worker['input'], units[group], shell)
            require(worker['producer'] == w_producer['pin'] and worker['target'] == target['pin'],
                    f'{name}: changed worker kit')
            require(name in files and files[name][0] & 0o111 and files[name][1],
                    f'omitted worker: {name}')
            require(files[name][1:] == (worker['bytes'], worker['produced']), f'changed worker: {name}')
        require(set(files) == set(required) and files[UNITS][1], f'incomplete or undeclared payload in {root}')
        require(files['hirsel'][0] & 0o111 and files['hirsel'][1:] == (stage['bytes'], stage['produced']),
                'payload compiler differs from producer output')
        if stage['stage'] == 'c1':
            continue
        if previous:
            other, prior = previous
            for name, row in files.items():
                require(row == prior[name] and bootstrap.identical(other / name, root / name),
                        f'no fixed point: {root / name}')
        previous = root, files
    return digest


def observed(row, name, producer, rc, binding, *, seed_lock=None):
    require(row['stage'] == name and row['qualified'] is True and not row.get('unqualified'),
            f'unqualified stage: {name}')
    require(type(row['rc']) is int and row['rc'] == rc, f'{name}: expected exit {rc}')
    require(row['ran'] == producer, f'wrong predecessor: {name}')
    if seed_lock is not None:
        tools = {'/kit/' + path: sha for path, sha in seed_lock['seed_tools'].items()}
        tools['/kit/hirsel'] = producer
        execs = row['observed_execs']
        require(execs and execs[0]['path'] == '/kit/hirsel'
                and all(e['path'] in tools and e['sha256'] == tools[e['path']] for e in execs),
                'c1: missing signed CLI or undeclared tool')
        runtime = {'/lib64/' + n if n.startswith('ld-') else '/lib/x86_64-linux-gnu/' + n
                   for n in seed_lock['runtime']}
        for file in row['observed_files']:
            path = PurePosixPath(file)
            require(file in runtime or (path.is_absolute() and '..' not in path.parts
                    and path.parts[1:2] in (('kit',), ('source',), ('work',), ('proc',), ('dev',))),
                    f'c1: undeclared file input: {file}')
        require({'/kit/hirsel', '/source/hirsel-compiler/hirsel.hcfg', '/source/hirsel.lock'}
                <= set(row['observed_files']), 'c1: missing signed CLI or locked package read')
    else:
        require(row['observed_execs'] == [{'path': '/program', 'sha256': producer}],
                f'{name}: missing producer or undeclared tool')
        allowed = {'/program', *(obj['path'] for obj in binding['objects'])}
        require('/program' in row['observed_files'] and set(row['observed_files']) <= allowed,
                f'{name}: undeclared file input')
    require(row['network_hits'] == [] and row['forbidden_hits'] == [] and row['isolated'] is True,
            f'{name}: missing isolation or forbidden input')
    require(type(row['peak_bytes']) is int and 0 < row['peak_bytes'] <= 2 << 30,
            f'{name}: missing or excessive memory peak')


def check_receipt(receipt, work, seed, inputs, lock):
    require(receipt['seed']['sha256'] == seed, 'seed substitution')
    require(receipt['input'] == inputs, 'changed frozen input')
    require(bootstrap.sha256(inputs['stdin']) == inputs['sha256'], 'changed compiler input')
    for role in ('producer', 'target'):
        for obj in inputs[role]['objects']:
            require(bootstrap.sha256(obj['frozen']) == obj['sha256'], 'changed runtime input')
    stages = receipt['stages']
    require([s['stage'] for s in stages] == list(CHAIN), 'missing or repeated bootstrap stage')
    target = inputs['target']['pin']
    p_pin = inputs['producer']['pin']
    cross = isinstance(p_pin, dict) and isinstance(target, dict) and p_pin.get('abi') != target.get('abi')
    prior = seed
    for stage in stages:
        name = stage['stage']
        binding = inputs['producer' if name == 'c1' or (name == 'c2' and cross) else 'target']
        observed(stage, name, prior, 0, binding, seed_lock=lock if name == 'c1' else None)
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
    observed(programs['bad'], 'bad', prior, 65, inputs['target'])
    require((work / 'bad/out').stat().st_size == 0, 'bad source produced output')
    require(programs['bad']['refused'] == 'stage bad: ' + bootstrap.BAD[2], 'missing source refusal')
    shell = receipt['shell']
    require(shell['sha256'] == lock['shell_sha256'] and shell['descriptor'] == lock['shell_descriptor'],
            'changed registered shell')
    return payloads(work, stages, lock['payload'], inputs['target'], shell,
                    c1_producer=inputs['producer'] if cross else None)
