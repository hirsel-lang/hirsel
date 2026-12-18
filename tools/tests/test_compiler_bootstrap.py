"""Faults in otherwise matching stage evidence must prevent qualification."""

import copy
import hashlib
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'self-hosting'))
from bootstrap_evidence import check_receipt
from bootstrap_release import check_predecessor


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fixture(work):
    workers = ['libexec/hirsel/' + name for name in
               ('pack_host', 'pin_reader', 'store_tool', 'fleet_link', 'certs_host')]
    required = ['hirsel', *workers, 'core-packages/images/core', 'core-packages/images/std']
    stdin = work / 'stdin'
    stdin.write_bytes(b'compiler')
    inputs = dict(stdin=str(stdin), sha256=sha(b'compiler'), producer=dict(pin='first', objects=[]),
                  target=dict(pin='fixed', objects=[]))

    def observed(name, ran, rc):
        store = work / name
        store.mkdir()
        return dict(stage=name, ran=ran, rc=rc, producer='fixed', target='fixed', peak_bytes=1024,
                    qualified=True, isolated=True, network_hits=[], forbidden_hits=[],
                    observed_files=['/program'], observed_execs=[dict(path='/program', sha256=ran)])

    stages = []
    previous = sha(b'initial')
    for name in ('c1', 'c2', 'c3', 'c3-again'):
        row = observed(name, previous, 0)
        if name == 'c1':
            row['producer'] = 'first'
        compiler = b'first' if name == 'c1' else b'final'
        for file in required:
            path = work / name / 'payload' / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(compiler if file == 'hirsel' else file.encode())
            if file == 'hirsel' or file in workers:
                path.chmod(0o555)
        previous = sha(compiler)
        stages.append(dict(row, produced=previous, bytes=len(compiler)))

    programs = {'bad': {'refused': 'stage bad: exit 65: main:1:16: literal out of range for u8'}}
    for name, code in [('good', 42), ('pipe', 3), ('wrong-error', 4)]:
        row = observed(name, previous, 0)
        out = work / name / 'out'
        out.write_bytes(name.encode())
        run = observed(name + '-run', sha(name.encode()), code)
        for file in ('out', 'stderr'):
            (work / run['stage'] / file).touch()
        programs[name] = dict(row, bytes=len(name), produced=sha(name.encode()), run=run)
    programs['wrong-error']['refused'] = (
        'program wrong-error: a write error other than Closed on a closed standard output (exit 4)')
    return dict(seed=dict(sha256=sha(b'initial')), input=inputs, stages=stages, qualified=True,
                programs=programs, compared={'c2 = c3': True, 'c3 = c3-again': True}), inputs, required


class BootstrapEvidence(unittest.TestCase):
    def test_a_republished_binary_does_not_authorize_an_old_record(self):
        lock = dict(record_digest=sha(b'new'), seed_binary_sha256=sha(b'same'), archive_sha256=sha(b'kit'))
        with self.assertRaisesRegex(ValueError, 'stale_predecessor: expected record_digest'):
            check_predecessor(lock, dict(lock, record_digest=sha(b'old')))

    def test_only_the_observed_chain_can_qualify(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            receipt, inputs, required = fixture(work)

            def verify(row):
                return check_receipt(row, work, sha(b'initial'), inputs, required)

            verify(receipt)
            for reason, path, value in [
                ('seed substitution', ('seed', 'sha256'), sha(b'local')),
                ('wrong predecessor', ('stages', 1, 'ran'), sha(b'initial')),
                ('unqualified stage', ('stages', 3, 'qualified'), False),
                ('unqualified pipe', ('programs', 'pipe', 'qualified'), False),
                ('undeclared tool', ('stages', 2, 'observed_execs'),
                 [dict(path='/program', sha256=sha(b'final')), dict(path='/bin/sh', sha256=sha(b'sh'))]),
                ('undeclared file', ('programs', 'good', 'observed_files'), ['/program', '/cache/answer']),
                ('missing isolation', ('programs', 'good', 'run', 'network_hits'), ['connect']),
                ('changed frozen input', ('input', 'sha256'), sha(b'changed')),
                ('expected exit 42', ('programs', 'good', 'run', 'rc'), 0),
                ('no fixed point', ('compared', 'c2 = c3'), False),
            ]:
                with self.subTest(reason=reason):
                    altered = copy.deepcopy(receipt)
                    dest = altered
                    for part in path[:-1]:
                        dest = dest[part]
                    dest[path[-1]] = value
                    with self.assertRaisesRegex(ValueError, reason):
                        verify(altered)
            receipt['stages'].pop()
            with self.assertRaisesRegex(ValueError, 'missing or repeated bootstrap stage'):
                verify(receipt)

    def test_equal_compilers_do_not_mask_changed_products(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            receipt, inputs, required = fixture(work)
            for stage, name, reason in [('c2', 'core-packages/images/std', 'no fixed point'),
                                        ('c3-again', 'libexec/hirsel/pack_host', 'omitted worker'),
                                        ('good', 'out', 'changed consumer'),
                                        ('', 'stdin', 'changed compiler input')]:
                with self.subTest(stage=stage):
                    path = work / stage / ('payload' if stage.startswith('c') else '') / name
                    data = path.read_bytes()
                    mode = path.stat().st_mode
                    path.unlink()
                    if stage != 'c3-again':
                        path.write_bytes(bytes([data[0] ^ 1]) + data[1:])
                    with self.assertRaisesRegex(ValueError, reason):
                        check_receipt(receipt, work, sha(b'initial'), inputs, required)
                    path.write_bytes(data)
                    path.chmod(mode)


PROBE = r"""
static long call(long number, long a, long b, long c) {
    long result;
    __asm__ volatile ("syscall" : "=a"(result) : "a"(number), "D"(a), "S"(b), "d"(c)
                      : "rcx", "r11", "memory");
    return result;
}

void _start(void) {
    char input[4096];
    long n = call(0, 0, (long)input, sizeof input);
    if (!n) call(60, 42, 0, 0);
    if (input[0] == 't') call(59, (long)"/bin/sh", 0, 0);
    if (input[0] == 'n') call(41, 2, 1, 0);
    if (input[0] == 'f' && input[1] == 'i') call(2, (long)"/cache/answer", 0, 0);
    if (input[0] == 's') {
        if (call(57, 0, 0, 0) == 0) {
            call(2, (long)"/cache/child", 0, 0);
            call(60, 0, 0, 0);
        }
        call(61, -1, 0, 0);
    }
    long fd = call(2, (long)"/program", 0, 0);
    while ((n = call(0, fd, (long)input, sizeof input)) > 0) call(1, 1, (long)input, n);
    call(60, 0, 0, 0);
}
"""


class BootstrapExecution(unittest.TestCase):
    def setUp(self):
        import subprocess

        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.program = self.root / 'program'
        subprocess.run(['cc', '-static', '-nostdlib', '-fno-stack-protector', '-x', 'c', '-o', self.program, '-'],
                       input=PROBE.encode(), check=True)

    def test_only_declared_inputs_even_when_the_program_ignores_failure(self):
        import bootstrap
        import bootstrap_observe

        def run(name, **kwargs):
            store = self.root / name
            store.mkdir()
            (store / 'in').write_text(name)
            with (store / 'in').open('rb') as src, (store / 'out').open('wb') as out:
                row = bootstrap_observe.run(store, name, self.program, [], src, out, out, [], **kwargs)
            self.assertEqual(row['rc'], 0)
            self.assertEqual((store / 'out').read_bytes(), self.program.read_bytes())
            return row

        record = run('copy')
        self.assertEqual(record['observed_files'], ['/program'])
        self.assertEqual(record['observed_execs'], [dict(path='/program', sha256=sha(self.program.read_bytes()))])
        for name, reason in [('file', 'undeclared file'), ('tool', 'undeclared tool'),
                              ('spawn', 'undeclared file'), ('network', 'network')]:
            with self.subTest(attempt=name), self.assertRaisesRegex(bootstrap.Refused, reason):
                run(name)
        with self.assertRaisesRegex(bootstrap.Refused, 'changed executable'):
            run('wrong-pin', tools={'/program': sha(b'another program')})
        with self.assertRaisesRegex(bootstrap.Refused, 'overlapping mount'):
            run('shadow', writable=[(self.root, '/program')])


if __name__ == '__main__':
    unittest.main()
