"""Read the synthetic holder's answers and its append-only effect log independently."""
import hashlib
import json
from pathlib import Path
import re

from observers import RUNTIME, SR

HOST = 'hub-a'
EFFECTS = ('effects', 'pre_withdrawal_once', 'delayed_delivery_after_withdrawal', 'surviving_sibling')
BINDING = ('attempt', 'grant', 'holder', 'session')


def opened(name, reason, **detail):
    return dict(observation=name, kind='open', outcome='open', attempt=None, grant=None,
                host=HOST, detail=dict(reason=reason, **detail))


def require_strings(value, *names):
    if not isinstance(value, dict) or any(not isinstance(value.get(k), str) or not value[k] for k in names):
        raise ValueError(f'holder evidence requires nonempty strings for {names}')


def kit_identity(kit):
    """Check the files the desk uses against the sealed inventory, independently of other hooks."""
    inventory = (kit.parent / 'kit.sha256').read_bytes()
    expected = json.loads((kit.parent / 'receipt.json').read_bytes())['inventory_sha256']
    digest = hashlib.sha256(inventory).hexdigest()
    if digest != expected:
        raise ValueError('sealed kit inventory changed')
    lines = inventory.splitlines()
    for name in ('hirsel', 'libexec/hirsel/store_desk'):
        with (kit / name).open('rb') as binary:
            actual = hashlib.file_digest(binary, 'sha256').hexdigest()
        if lines.count(f'{actual}  {name}'.encode()) != 1:
            raise ValueError(f'{name} does not match the sealed kit')
    return digest


def snapshot(ctx, binding):
    """One served Store pin. Do not combine pages from separate invocations."""
    kit, state = Path(binding['kit']), Path(binding['state'])
    group, collection = binding['group'], binding['collection']
    if (not kit.is_absolute() or not state.is_absolute() or not re.fullmatch(r'group:[^@]+@[1-9][0-9]*', group)
            or not collection or collection.startswith('-')):
        raise ValueError('expected an absolute kit and state, pinned group and effect collection')
    result = ctx.exec(HOST, [kit / 'hirsel', 'store', 'rows', group, collection, '--state', state, '--json'], 10)
    if result.returncode:
        raise RuntimeError(f'holder Store read failed (exit {result.returncode})')
    page = json.loads(result.stdout)['result']
    if page.get('next') is not None or not isinstance(page['rows'], list):
        raise ValueError('incomplete holder Store snapshot')
    rows = []
    for row in page['rows']:
        key, value = row['key'], row['value']
        if not re.fullmatch(r'0|[1-9][0-9]*', key) or (rows and int(key) <= rows[-1]['sequence']):
            raise ValueError('holder effect sequence must be unique and increasing')
        require_strings(value, *BINDING, 'effect', 'work')
        rows.append(dict(sequence=int(key), **{k: value[k] for k in (*BINDING, 'effect', 'work')}))
    return rows


def answers(ctx, phase):
    """Only complete terminal answers from the receiving Hub count, never client requests."""
    log = ctx.log(HOST)
    if not log.exists():
        return []
    events = []
    with log.open('rb') as stream:
        for line in stream:
            if not line.startswith(b'holder-answer '):
                continue
            if not line.endswith(b'\n'):
                if phase == 'collect':
                    raise ValueError('truncated holder answer')
                break
            answer = json.loads(line.removeprefix(b'holder-answer '))
            require_strings(answer, *BINDING, 'operation', 'outcome')
            events.append(answer)
    return events


def decision(answer, phase, withdrawn, restarted):
    operation, outcome = answer['operation'], answer['outcome']
    if outcome not in ('accepted', 'refused', 'no_effect'):
        raise ValueError('unknown holder decision')
    detail = dict(holder=answer['holder'], session=answer['session'])
    kind = 'decision'
    if operation == 'session':
        # A session has no Store write obligation.
        name, kind = 'effects', 'identity'
        detail.update(effect='session')
    elif operation == 'work':
        require_strings(answer, 'work')
        name = 'pre_withdrawal_once'
        detail.update(work=answer['work'])
    elif operation == 'reconnect':
        if outcome != 'accepted':
            require_strings(answer, 'reason')
        if (withdrawn and answer['grant'] != withdrawn['grant']) or phase != (
                'reconnect_after' if restarted else 'reconnect_before'):
            raise ValueError('reconnect does not match withdrawal and launcher lifetime')
        name = 'reconnect_refused'
        detail.update(after_restart=restarted, reason=answer.get('reason', ''))
    else:
        raise ValueError('unknown holder operation')
    return dict(observation=name, kind=kind, outcome=outcome, attempt=answer['attempt'],
                grant=answer['grant'], host=HOST, detail=detail)


def observe(ctx, phase):
    binding = getattr(ctx, 'holder_store', None)
    if hasattr(ctx, '_holder_binding') and binding != ctx._holder_binding:
        raise ValueError('holder Store binding changed')
    if not binding:
        if phase != 'collect':
            return []
        return [opened(name, 'holder Store not configured')
                for name in (*EFFECTS, 'reconnect_refused', 'receipt_identity')]
    if not hasattr(ctx, '_holder_binding'):
        ctx._holder_kit = kit_identity(Path(binding['kit']))
        ctx._holder_binding = dict(binding)
    if phase == 'launch':
        return []

    runtime = [r for r in ctx.records if r['source'] == RUNTIME and r['kind'] != 'open']
    grants = {r['grant']: r['detail'] for r in runtime if r['observation'] == 'grant'}
    withdrawn = next((r for r in runtime if r['observation'] == 'live_withdrawal'
                      and r['detail'].get('confirmed') and r['detail'].get('session_open')), None)
    restarted = any(r['source'] == 'harness' and r['host'] == HOST and r['phase'] == 'restart'
                    and r['kind'] == 'process' and r['outcome'] == 'stopped' for r in ctx.records)
    prior = [r for r in ctx.records if r['source'] == SR]
    seen = [r for r in prior if r['kind'] in ('identity', 'decision')]
    previous = [r['detail']['row'] for r in prior if r['kind'] == 'delivery']
    rows = snapshot(ctx, binding)
    if rows[:len(previous)] != previous or (phase == 'session' and rows):
        raise ValueError('holder Store is not a fresh append-only history')
    terminal = answers(ctx, phase)
    if len(terminal) < len(seen) or any(
            decision(a, r['phase'], withdrawn, r['detail'].get('after_restart', False))
            != {k: r[k] for k in ('observation', 'kind', 'outcome', 'attempt', 'grant', 'host', 'detail')}
            for a, r in zip(terminal, seen)):
        raise ValueError('holder answer history changed')
    by_attempt = {a['attempt']: a for a in terminal}
    if len(by_attempt) != len(terminal):
        raise ValueError('duplicate terminal holder answer')
    records = [decision(a, phase, withdrawn, restarted) for a in terminal[len(seen):]]
    for index, row in enumerate(rows):
        answer = by_attempt.get(row['attempt'])
        if answer and (any(row[k] != answer[k] for k in BINDING)
                       or (answer['operation'] == 'work' and row['work'] != answer['work'])):
            raise ValueError('holder answer and effect differ')
        grant = grants.get(row['grant'])
        if grant and grant['holder'] != row['holder']:
            raise ValueError('effect at a different holder')
        if index < len(previous):
            continue
        detail = dict(holder=row['holder'], effect=row['effect'], row=row)
        name = 'effects'
        if (withdrawn and grant and grant['sibling_of'] == withdrawn['grant']
                and row['grant'] != withdrawn['grant']):
            name = 'surviving_sibling'
            detail.update(sibling=row['grant'])
        records.append(dict(observation=name, kind='delivery', outcome='delivered',
                            attempt=row['attempt'], grant=row['grant'], host=HOST, detail=detail))

    if phase == 'collect':
        sessions = {(a['grant'], a['session']) for a in terminal
                    if a['operation'] == 'session' and a['outcome'] == 'accepted'}
        if not sessions or (withdrawn and (withdrawn['grant'], withdrawn['detail']['session']) not in sessions):
            records.extend(opened(name, 'missing holder session') for name in EFFECTS)
        if not any(a['operation'] == 'work' for a in terminal) or any(row['attempt'] not in by_attempt for row in rows):
            records.extend(opened(name, 'missing terminal holder answers') for name in EFFECTS)
        if withdrawn and not any(a['operation'] == 'work' and a['grant'] == withdrawn['grant']
                                 and a['session'] == withdrawn['detail']['session'] and a['outcome'] == 'accepted'
                                 and r['seq'] < withdrawn['seq'] for a, r in zip(terminal, seen)):
            records.append(opened('pre_withdrawal_once', 'missing work on the withdrawn session'))
        if not grants or any(row['grant'] not in grants for row in rows):
            records.extend(opened(name, 'missing runtime grants') for name in EFFECTS)
        if not withdrawn or not any(g['sibling_of'] == withdrawn['grant'] for g in grants.values()):
            records.append(opened('surviving_sibling', 'missing sibling grant'))
        if not withdrawn or not restarted or {r['detail']['after_restart'] for r in seen
                             if r['observation'] == 'reconnect_refused'} != {False, True}:
            records.append(opened('reconnect_refused', 'missing restart or reconnect evidence'))
        if kit_identity(Path(binding['kit'])) != ctx._holder_kit:
            raise ValueError('holder kit changed')
        records.append(opened('receipt_identity', 'receipt field pending', kit=ctx._holder_kit))
    return records
