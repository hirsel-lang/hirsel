"""Successive power cuts on one writable Directory recovery."""
import json
import struct

import fault_disk as disk
from history import require
from recover import verify_copy

SLOTS = ('MANIFEST.a', 'MANIFEST.b')
CONTINUATION = (10, 17)  # Both read and replace the same keys as the timed-out op 3.


def slots(path):
    return [(path / name).read_bytes() for name in SLOTS]


def generation(raw):
    require(len(raw) >= 72 and raw[16:24] == b'HIRSTORE' and raw[28] == 1, 'invalid manifest header')
    return struct.unpack_from('<Q', raw, 56)[0]


def check_seed(path, split, native):
    a, b = slots(path)
    terminal = max(int(p.name[2:]) for p in path.glob('j-*') if p.name[2:].isdigit())
    if split:
        older, newer = sorted((a, b), key=generation)
        require(generation(newer) == generation(older) + 1 and older[32:48] == newer[32:48],
                'expected consecutive manifest generations of one Store')
        return terminal, SLOTS[(a, b).index(older)], newer
    journal = path / f'j-{terminal}'
    raw = journal.read_bytes()
    end = struct.unpack_from('<Q', journal.with_suffix('.end').read_bytes(), 88)[0]
    start = native['valid_end']
    kind, flags, length = struct.unpack_from('<HHI', raw, start)
    require(a == b and terminal == native['segment'] and 72 <= end == native['covered'] <= start and
            kind in (0x11, 0x14) and flags == 1 and start + 16 + length == native['frame_end'] == len(raw) + 1,
            'missing torn commit beyond END')
    return terminal, None, a


def check_barriers(events, terminal, sibling):
    completed = [disk.Event(**e) for e in events]
    require(all(e.phase == disk.AFTER and not e.errno and e.result == e.offered for e in completed),
            'failed or partial native recovery operation')

    def find(operation, name, start=0):
        for i in range(start, len(completed)):
            e = completed[i]
            if e.operation == operation and e.name == name:
                return i
        raise ValueError(f'missing recovery operation {operation} on {name}')

    synced = find(disk.DATA_SYNC, f'j-{terminal}')
    successor = find(disk.WRITE, f'j-{terminal + 1}')
    require(synced < successor and completed[successor].offset == 0, 'successor before terminal sync')
    find(disk.DIR_SYNC, '.', successor + 1)
    if sibling:
        written = find(disk.WRITE, 'MANIFEST.tmp')
        flushed = find(disk.DATA_SYNC, 'MANIFEST.tmp', written + 1)
        renamed = find(disk.RENAME, sibling, flushed + 1)
        published = find(disk.DIR_SYNC, '.', renamed + 1)
        require(find(disk.DIR_SYNC, '.') < written and published < successor and
                completed[written].inode == completed[flushed].inode == completed[renamed].inode,
                'missing ordered manifest barriers on the mirrored inode')


def check_published(path, terminal, winner, tear):
    require(slots(path) == [winner, winner], 'durable manifest mirror missing before reopen')
    successor = path / f'j-{terminal + 1}'
    require(successor.is_file() and successor.with_suffix('.end').is_file(),
            'recovery successor pair missing before reopen')
    if tear:
        require(struct.unpack_from('<Q', successor.read_bytes(), 64)[0] == tear['valid_end'],
                'recovery successor names the wrong torn-tail boundary')


def exercise(call, history, root, hirsel, split, emit):
    seed = call('seed', split)
    verify_copy(seed['image'], root, hirsel)
    terminal, sibling, winner = check_seed(root, split, seed['native'])
    replied = history.branch(root.with_suffix('.history'))
    first = replied.observe(call('recover'))
    require(first['recovered'] == (3 if split else 2), 'wrong first recovery of controlled seed')
    call('observed')
    continued = replied.branch(root.with_suffix('.continued'))
    for op in CONTINUATION:
        continued.invoke(op)
    for op, reply in zip(CONTINUATION, call('continuation', *CONTINUATION), strict=True):
        require(any(line.startswith('ACK ') for line in reply.splitlines()), f'missing continuation ACK {op}')
        continued.returned(op, reply)
    capture = call('finish_recovery')
    root.with_suffix('.capture').write_text(json.dumps(dict(seed=seed['native'], **capture)))
    check_barriers(capture['events'], terminal, sibling)
    parents = dict(during=history, replied=replied, continued=continued)
    cuts = capture['cases']
    require(any(c['phase'] == 'during' and c['variant'] == 'barrier' for c in cuts) and
            [c['phase'] for c in cuts if c['phase'] != 'during'] == ['replied', 'continued'],
            'missing recovery cut')
    for i, cut in enumerate(cuts):
        target = root.with_name(f'{root.name}-{i}')
        branch = parents[cut['phase']].branch(target.with_suffix('.history'))
        verify_copy(call('image', cut), target, hirsel)
        if cut['phase'] != 'during':
            check_published(target, terminal, winner, None if split else seed['native'])
        oracle = branch.observe(call('dump'))
        emit('pass', recovery=root.name, native=cut, history=branch.path.name, **oracle)
