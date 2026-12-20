#!/usr/bin/env bash
set -euo pipefail
out=$(realpath "${1:?profile output directory}/private-faults/linux-x86_64")
cd "$(dirname "$0")/../../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
for profile in disk w2; do
    cc -Wall -Wextra -Werror -pie runtime/private-faults/tests/entry.c "$out/$profile.a" -pthread -o "$work/$profile"
    nm -g "$out/$profile.shell" >"$work/globals"
    grep -q " T hirsel_core_fault_$profile$" "$work/globals"
done
python3 -B - "$work" <<'PY'
from pathlib import Path
import os
import subprocess
import sys
import tempfile

sys.path[:0] = ['core/tools', 'tools/store-chaos']
from fault_fixture import run_fixture
import fault_disk as disk

work = Path(sys.argv[1])
w2 = work / 'w2'
for args, expected in [(['count'], 6), (['0'], 0), (['0', '0', '42'], 0)]:
    result = run_fixture([w2, 'probe', *args], cwd=work, stdout=subprocess.PIPE, check=True)
    assert result.stdout == f'cuts {expected}\n'.encode(), result
    assert not (work / 'MANIFEST.a').exists()
snapshot = work / 'snapshot'
run_fixture([w2, 'probe', 'count'], env=dict(os.environ, HIRSEL_W2_DUMP_DIR=str(snapshot)), check=True)
assert (snapshot / 'fs' / 'MANIFEST.a').read_bytes() == b'abc'
run_fixture([w2, 'probe', 'count'], env=dict(os.environ, HIRSEL_W2_LOAD_DIR=str(snapshot)), check=True)
result = run_fixture([w2, 'genesis', 'false-ack'], capture_output=True, text=True)
assert result.returncode == 33 and result.stderr.endswith(
    "W2 false ack: no durable creation, requiring new\nstore phase read: status 33\n"), result
assert run_fixture([w2, 'probe', 'bad']).returncode == 120
assert subprocess.run([w2, 'probe', 'count']).returncode == 120

image = work / 'disk'
for rule in [disk.OBSERVE, disk.MANIFEST_WRITE, disk.RENAME_SLOT, disk.CUT_BEFORE, disk.CUT_AFTER]:
    with tempfile.TemporaryDirectory(dir=work) as path:
        root = Path(path)
        deferred = rule == disk.RENAME_SLOT
        with disk.Controller(image, root, rule, int(rule != disk.OBSERVE), deferred, lambda e: e.name) as peer:
            if deferred:
                peer.arm()
            with subprocess.Popen([image, peer.argument(), 'disk'], cwd=root, pass_fds=(peer.peer.fileno(),),
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
                peer.start()
                output, _ = proc.communicate(b'x')
                assert proc.returncode == (86 if rule in (disk.CUT_BEFORE, disk.CUT_AFTER) else 0)
            peer.finish()
            name = 'MANIFEST.tmp' if rule == disk.CUT_BEFORE else 'MANIFEST.a'
            assert (root / name).read_bytes() == b'abc'
            if proc.returncode == 0:
                assert output == b'DONE'
                completed = [e for e in peer.events if e.phase == disk.AFTER]
                assert [(e.operation, e.result) for e in completed] == [
                    (disk.WRITE, 3), (disk.DATA_SYNC, 0), (disk.RENAME, 0), (disk.DIR_SYNC, 0)]
                assert completed[0].inode == completed[1].inode == completed[2].inode == (root / name).stat().st_ino
with tempfile.TemporaryDirectory(dir=work) as path:
    root = Path(path)
    with disk.Controller(image, root, disk.JOURNAL_POSITIONED, 1, True, lambda e: e.offset) as peer:
        peer.arm()
        with subprocess.Popen([image, peer.argument(), 'journal'], cwd=root, pass_fds=(peer.peer.fileno(),)) as proc:
            peer.start()
            assert proc.wait() == 0
        peer.finish()
        assert peer.filler == 4096 and peer.selected.ordinal == 2
        assert (root / 'j-17').read_bytes() == b'abc' + bytes(4093) + b'abc'
for wrong_image in (True, False):
    with tempfile.TemporaryDirectory(dir=work) as path:
        root = Path(path)
        with disk.Controller(w2 if wrong_image else image, root if wrong_image else work) as peer:
            result = subprocess.run([image, peer.argument(), 'disk'], cwd=root, pass_fds=(peer.peer.fileno(),))
            assert result.returncode == 120 and not os.listdir(root)
with tempfile.TemporaryDirectory(dir=work) as path:
    assert subprocess.check_output([image, 'disk'], cwd=path, input=b'x') == b'DONE'
print('W2 recovery, disk receipts, holds, cuts and launch refusals passed')
PY
