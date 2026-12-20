"""Run the native recovery oracle and verify preserved offline images."""
import base64
import gzip
import json
from pathlib import Path
import subprocess


def require(condition, why):
    if not condition:
        raise ValueError(why)


def chaos(tool, directory, *args, data=''):
    proc = subprocess.run([tool, *map(str, args)], cwd=directory, input=data, capture_output=True, text=True)
    require(proc.returncode == 0, proc.stderr.strip() or f'Store oracle exited {proc.returncode}')
    return json.loads(proc.stdout)


class History:
    def __init__(self, path, base, *, tool):
        self.tool = tool
        self.path = path
        self.command('base', base)

    def command(self, name, *args, data=''):
        return chaos(self.tool, self.path.parent, name, self.path.name, *args, data=data)

    def invoke(self, op):
        self.command('invoke', op)

    def returned(self, op, lines):
        self.command('reply', op, data=lines)

    def verify(self, dump):
        return self.command('verify', data=dump)


def verify_copy(files, target, hirsel, release=None):
    target.mkdir()
    for name, packed in files.items():
        if name in ('', '.', '..') or Path(name).name != name:
            raise ValueError('invalid Store filename')
        (target / name).write_bytes(gzip.decompress(base64.b64decode(packed, validate=True)))
    cmd = [hirsel, 'store', 'verify', target]
    if release:
        cmd.extend(['--release', release])
    result = subprocess.run(cmd, capture_output=True, text=True)
    (target.parent / (target.name + '.verify')).write_text(result.stdout + result.stderr)
    if result.returncode:
        raise ValueError(f'offline verification failed ({result.returncode}) at {target}')
