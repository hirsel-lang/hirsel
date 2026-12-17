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


def snapshot(ctx, binding, collection):
    kit, state = Path(binding['kit']), Path(binding['state'])
    group = binding['group']
    if (not kit.is_absolute() or not state.is_absolute() or not re.fullmatch(r'group:[^@]+@[1-9][0-9]*', group)
            or binding['collection'] != 'effects'):
        raise ValueError('expected an absolute kit and state, pinned group and effects collection')

    def read(verb, *args):
        argv = [kit / 'hirsel', 'store', verb, group, *args, '--state', state]
        if verb == 'rows':
            argv.append('--json')
        result = ctx.exec(HOST, argv, 10)
        if result.returncode:
            raise RuntimeError(f'holder Store read failed (exit {result.returncode})')
        return result.stdout

    def head():
        match = re.fullmatch(r'store ([0-9a-f]{32}) head ([0-9]+)', read('inspect').splitlines()[0])
        if not match:
            raise ValueError('missing holder Store identity')
        return dict(store=match[1], revision=int(match[2]))

    # Hosted rows pin latest but omit its revision. Only a stable head identifies the read.
    pin = head()
    page = json.loads(read('rows', collection))['result']
    if page.get('next') is not None or not isinstance(page['rows'], list):
        raise ValueError('incomplete holder Store snapshot')
    if pin != head():
        return None
    return dict(collection=collection, **pin), page['rows']


def work_rows(decisions, effects):
    work = {}
    for row in decisions:
        key, value = row['key'], row['value']
        require_strings(row, 'key')
        require_strings(value, 'attempt', 'work', 'outcome')
        if key in work or value['outcome'] not in ('accepted', 'refused', 'no_effect'):
            raise ValueError('invalid terminal holder decision')
        work[key] = value
    rows = []
    for row in effects:
        key, value = row['key'], row['value']
        if not re.fullmatch(r'[1-9][0-9]*', key) or (rows and int(key) <= rows[-1]['sequence']):
            raise ValueError('holder effect sequence must be unique and increasing')
        require_strings(value, 'attempt', 'effect', 'work')
        rows.append(dict(value, sequence=int(key)))
    return work, rows


def client_records(ctx):
    path = ctx.log('client')
    if not path.exists():
        return
    with path.open('rb') as stream:
        for line in stream:
            tag, _, payload = line.partition(b' ')
            if tag not in (b'client-attempt', b'client-answer') or not line.endswith(b'\n'):
                continue
            value = json.loads(payload)
            require_strings(value, 'attempt', 'work')
            fields = {'operation', 'attempt', 'work'}
            if tag == b'client-answer':
                fields.add('outcome')
                if value.get('outcome') not in ('accepted', 'refused', 'no_effect'):
                    raise ValueError('invalid client outcome')
            if set(value) != fields or value['operation'] != 'work':
                raise ValueError('invalid client work record')
            yield dict(observation='effects', kind='identity', host='client', grant=None,
                       outcome=value.get('outcome'), attempt=value['attempt'],
                       detail=dict(event=tag.decode(), work=value['work']))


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
            if answer['operation'] not in ('session', 'reconnect'):
                raise ValueError('only the decisions table records work')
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


def receipt_identity(ctx, pins):
    """Share the reviewed launch key only. Read the historical row again on hub-a."""
    kit = ctx._holder_kit
    if kit_identity(Path(ctx.holder_store['kit'])) != kit:
        raise ValueError('holder kit changed')
    inputs = getattr(ctx, '_receipt_inputs', None)
    wake = getattr(ctx, '_holder_identity', None)
    if inputs is None or wake is None:
        return opened('receipt_identity', 'missing receipt inputs or holder wake', kit=kit)
    reader, digest, inventory, key = inputs
    release, store = wake
    if (inventory != kit or ctx.holder_store['group'] != 'group:holder@1'
            or any(pin['store'] != store for pin in pins)):
        raise ValueError('receipt does not match the woken holder')
    if not reader.is_file():
        return opened('receipt_identity', 'missing receipt reader', kit=kit)
    with reader.open('rb') as binary:
        if hashlib.file_digest(binary, 'sha256').hexdigest() != digest:
            raise ValueError('holder receipt reader changed')
    _, client, _ = ctx._runtime_launch
    primary = client[2]
    result = ctx.exec(HOST, [reader, *key, primary, release], 15)
    if result.returncode:
        raise RuntimeError(f'holder Catalog receipt lookup failed (exit {result.returncode})')
    if result.stdout == 'absent\n':
        return opened('receipt_identity', 'Catalog has no matching receipt', kit=kit)
    if not re.fullmatch(r'[0-9a-f]{64}\n', result.stdout):
        raise RuntimeError('invalid holder receipt response')
    return dict(observation='receipt_identity', kind='identity', outcome=None, attempt=None,
                grant=None, host=HOST, detail=dict(receipt=result.stdout[:-1], kit=kit))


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
    seen = [r for r in prior if r['detail'].get('effect') == 'session' or
            (r['kind'] == 'decision' and r['observation'] == 'reconnect_refused')]
    previous = [r['detail']['row'] for r in prior if r['kind'] == 'delivery']
    known = {r['attempt']: r['detail']['row'] for r in prior if r['kind'] == 'decision'
             and r['observation'] == 'pre_withdrawal_once'}
    effects = snapshot(ctx, binding, binding['collection'])
    decisions = snapshot(ctx, binding, 'decisions')
    pins = [read[0] for read in (effects, decisions) if read is not None]
    stores = {r['detail']['store'] for r in prior if 'collection' in r['detail']}
    if len(stores | {pin['store'] for pin in pins}) > 1:
        raise ValueError('holder Store identity changed')
    records = [dict(observation='effects', kind='identity', outcome=None, attempt=None,
                    grant=None, host=HOST, detail=pin) for pin in pins]
    if effects is None or decisions is None:
        records.extend(opened(name, 'Store changed during the read') for name in
                       (*EFFECTS, 'reconnect_refused'))
        if phase == 'collect':
            records.append(receipt_identity(ctx, pins))
        return records
    work, rows = work_rows(decisions[1], effects[1])
    if (rows[:len(previous)] != previous or (phase == 'session' and (rows or work))
            or any(work.get(key) != row for key, row in known.items())):
        raise ValueError('holder Store is not a fresh append-only history')
    terminal = answers(ctx, phase)
    if len(terminal) < len(seen) or any(
            decision(a, r['phase'], withdrawn, r['detail'].get('after_restart', False))
            != {k: r[k] for k in ('observation', 'kind', 'outcome', 'attempt', 'grant', 'host', 'detail')}
            for a, r in zip(terminal, seen)):
        raise ValueError('holder answer history changed')
    if len({a['attempt'] for a in terminal} | work.keys()) != len(terminal) + len(work):
        raise ValueError('duplicate terminal holder answer')
    records.extend(decision(a, phase, withdrawn, restarted) for a in terminal[len(seen):])
    for key, row in work.items():
        if key not in known:
            records.append(dict(observation='pre_withdrawal_once', kind='decision', outcome=row['outcome'],
                                attempt=key, grant=row.get('grant'), host=HOST, detail=dict(work=row['work'], row=row)))
    for row in rows[len(previous):]:
        grant = grants.get(row.get('grant'))
        if grant and grant['holder'] != row.get('holder'):
            raise ValueError('effect at a different holder')
        detail = dict(effect=row['effect'], row=row)
        if 'holder' in row:
            detail.update(holder=row['holder'])
        name = 'effects'
        if (withdrawn and grant and grant['sibling_of'] == withdrawn['grant']
                and row['grant'] != withdrawn['grant']):
            name = 'surviving_sibling'
            detail.update(sibling=row['grant'])
        records.append(dict(observation=name, kind='delivery', outcome='delivered',
                            attempt=row['attempt'], grant=row.get('grant'), host=HOST, detail=detail))

    if phase == 'collect':
        records.extend(client_records(ctx))
        sessions = {(a['grant'], a['session']) for a in terminal
                    if a['operation'] == 'session' and a['outcome'] == 'accepted'}
        if not sessions or (withdrawn and (withdrawn['grant'], withdrawn['detail']['session']) not in sessions):
            records.extend(opened(name, 'missing holder session') for name in EFFECTS)
        if not work or not grants or any(row.get('grant') not in grants or not row.get('session')
                                         or row.get('holder') != grants[row['grant']]['holder']
                                         for row in [*work.values(), *rows]):
            records.extend(opened(name, 'missing scoped work binding') for name in EFFECTS)
        if withdrawn and not any(r['kind'] == 'decision' and r['observation'] == 'pre_withdrawal_once'
                                 and r['grant'] == withdrawn['grant'] and r['outcome'] == 'accepted'
                                 and r['detail']['row'].get('session') == withdrawn['detail']['session']
                                 and r['seq'] < withdrawn['seq'] for r in prior):
            records.append(opened('pre_withdrawal_once', 'missing work on the withdrawn session'))
        if not withdrawn or not any(g['sibling_of'] == withdrawn['grant'] for g in grants.values()):
            records.append(opened('surviving_sibling', 'missing sibling grant'))
        if not withdrawn or not restarted or {r['detail']['after_restart'] for r in seen
                             if r['observation'] == 'reconnect_refused'} != {False, True}:
            records.append(opened('reconnect_refused', 'missing restart or reconnect evidence'))
        records.append(receipt_identity(ctx, pins))
    return records


def check_work(records):
    """Compare final independent snapshots with the client's intents and terminal replies."""
    pins = {r['detail']['collection']: r['detail']['revision'] for r in records
            if r['source'] == SR and r.get('phase') == 'collect' and 'collection' in r['detail']}
    failures, missing = set(), set()
    if not {'effects', 'decisions'} <= pins.keys():
        return failures, missing

    requested, answered, decided, delivered = {}, {}, {}, {}
    for r in records:
        if r['source'] != SR or not r.get('attempt'):
            continue
        key, detail = r['attempt'], r['detail']
        if r['host'] == 'client':
            table = requested if detail['event'] == 'client-attempt' else answered
            if key in table or (table is answered and key not in requested):
                failures.add(key)
            table[key] = r
        elif r['kind'] == 'decision' and r['observation'] == 'pre_withdrawal_once':
            decided[key] = detail['row']
        elif r['kind'] == 'delivery':
            if key in delivered:
                failures.add(key)
            delivered[key] = detail['row']

    for key in requested.keys() | answered.keys() | decided.keys() | delivered.keys():
        intent, reply, decision, effect = requested.get(key), answered.get(key), decided.get(key), delivered.get(key)
        if not intent:
            failures.add(key)
        if not reply:
            missing.add(RUNTIME)
        if not decision:
            if effect or reply:
                failures.add(key)
            else:
                missing.add(SR)
            continue
        if (key != decision['attempt'] or (intent and intent['detail']['work'] != decision['work'])
                or (reply and (reply['outcome'] != decision['outcome'] or reply['detail']['work'] != decision['work']))):
            failures.add(key)
        if effect:
            if decision['outcome'] != 'accepted' or any(effect.get(k) != decision.get(k) for k in (*BINDING, 'work')):
                failures.add(key)
        elif decision['outcome'] == 'accepted':
            if pins['effects'] < pins['decisions']:
                missing.add(SR)
            else:
                failures.add(key)
    return failures, missing
