#!/usr/bin/env python3
"""Off-guest Linux controller: give it an SSH command that starts linux_guest.py."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from recover import require, verify_copy

FAULTS = ('log-writes', 'flakey-drop', 'flakey-eio', 'space-journal', 'space-pack',
          'space-manifest', 'space-rename', 'ring', 'dust-pack', 'dust-journal', 'damage-D6')


def qualify(call, fs, fault, directory, hirsel):
    name = fs + '-' + fault
    results = directory / 'linux.ndjson'
    emitted = []

    def emit(status, **fields):
        emitted.append((status, fields.get('reason', '')))
        with results.open('a') as out:
            print(json.dumps(dict(law='D6' if fault == 'damage-D6' else 'N1',
                                  row=name, scheduled=fault, status=status, **fields)), file=out, flush=True)

    tool = Path(os.environ.get('HIRSEL_CHAOS_TOOL', Path(__file__).resolve().parents[2] / 'target/store-chaos'))
    try:
        with (tempfile.TemporaryFile(mode='w+') as errors,
              subprocess.Popen([tool.resolve(), 'linux', fs, fault], cwd=directory, text=True,
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors) as oracle):
            done = False
            for line in oracle.stdout:
                action, *args = json.loads(line)
                if action == 'done':
                    done = True
                    break
                if action == 'row':
                    status, fields = args
                    emit(status, **fields)
                    continue
                if action in ('seed', 'image'):
                    target, cut = args
                    require(target not in ('', '.', '..') and Path(target).name == target, 'invalid image name')
                    result = call(action, cut)
                    files = result['image'] if action == 'seed' else result
                    verify_copy(files, directory / target, hirsel)
                    result = result['native'] if action == 'seed' else None
                else:
                    result = call(action, *args)
                oracle.stdin.write(json.dumps(result, allow_nan=False, separators=(',', ':')) + '\n')
                oracle.stdin.flush()
            oracle.stdin.close()
            if oracle.wait() or not done:
                errors.seek(0)
                raise ValueError(errors.read().strip() or 'Linux qualification stopped before completion')
        incomplete = [reason or 'missing native witness' for status, reason in emitted if status != 'pass']
        if not emitted or incomplete:
            return 'incomplete', '; '.join(incomplete) or 'no results emitted'
        return 'pass', ''
    except Exception as e:
        emit('fail', reason=str(e))
        raise
    finally:
        call('close')


def main():
    directory = Path(os.environ['HIRSEL_CHAOS_RECEIPTS']).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    hirsel = Path(os.environ['HIRSEL_CHAOS_DRIVER']).resolve()
    filesystems = os.getenv('HIRSEL_CHAOS_FILESYSTEMS', 'delalloc nodelalloc xfs').split()
    faults = os.getenv('HIRSEL_CHAOS_FAULTS', ' '.join(FAULTS)).split()
    if not filesystems or not faults:
        print('linux chaos: empty filesystem or fault selection', file=sys.stderr)
        return 2
    with subprocess.Popen(sys.argv[1:], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        def call(*args):
            p.stdin.write(json.dumps(args) + '\n')
            p.stdin.flush()
            line = p.stdout.readline()
            if not line:
                raise RuntimeError('Linux guest disconnected')
            reply = json.loads(line)
            if 'error' in reply:
                raise ValueError(reply['error'])
            return reply['ok']
        failures = []
        incompletes = []
        try:
            for fs in filesystems:
                for fault in faults:
                    try:
                        status, reason = qualify(call, fs, fault, directory, hirsel)
                        if status != 'pass':
                            incompletes.append((fs, fault, reason))
                    except Exception as e:
                        failures.append((fs, fault, str(e)))
        finally:
            p.stdin.close()
        require(p.wait() == 0, 'guest command failed')
        for failure in failures:
            print('fail', *failure, file=sys.stderr)
        for incomplete in incompletes:
            print('incomplete', *incomplete, file=sys.stderr)
        if failures:
            return 1
        # Every requested (fs, fault) row must qualify with a native witness; any incomplete row fails the gate.
        if incompletes:
            return 2
        return 0


if __name__ == '__main__':
    sys.exit(main())
