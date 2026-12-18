"""Faults in otherwise matching stage evidence must prevent qualification."""

import copy
import hashlib
import inspect
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'self-hosting'))
import bootstrap
from bootstrap_evidence import check_receipt
import bootstrap_kit
from bootstrap_release import check_inputs, check_predecessor, host_projection, package_projection
import config_export
from tools.lib import hcfg


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fixture(work):
    workers = ['libexec/hirsel/graph', 'libexec/hirsel/dns']
    required = ['hirsel', *workers, 'core-packages/images/units.json']
    shell = dict(sha256=sha(b'shell'), descriptor=sha(b'descriptor'), bytes=5)
    lock = dict(payload=required, seed_tools={'bin/ld.lld': sha(b'linker')}, runtime={},
                shell_sha256=shell['sha256'], shell_descriptor=shell['descriptor'])
    stdin = work / 'stdin'
    stdin.write_bytes(b'compiler')
    inputs = dict(stdin=str(stdin), sha256=sha(b'compiler'), producer=dict(pin='first', objects=[]),
                  target=dict(pin='fixed', objects=[]))

    def observed(name, ran, rc):
        store = work / name
        if not name.startswith('worker-'):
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
            row['observed_execs'] = [dict(path='/kit/hirsel', sha256=previous),
                                     dict(path='/kit/bin/ld.lld', sha256=sha(b'linker'))]
            row['observed_files'] = ['/kit/hirsel', '/kit/bin/ld.lld', '/source/hirsel-compiler/hirsel.hcfg',
                                     '/source/hirsel.lock']
        compiler = b'first' if name == 'c1' else b'final'
        for file in required:
            path = work / name / 'payload' / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(compiler if file == 'hirsel' else file.encode())
            if file == 'hirsel' or file in workers:
                path.chmod(0o555)
        previous = sha(compiler)
        built, units = {}, {}
        directory = work / name / 'worker-inputs'
        directory.mkdir()
        for file in workers:
            group = Path(file).name
            units[group] = [dict(unit='main', bytes=len(group), sha256=sha(group.encode()))]
            frozen = directory / ('published-' + group)
            frozen.write_bytes(b'shell' + group.encode())
            args = ['standalone', '--shell', '5', '--descriptor', shell['descriptor'], f'main:{len(group)}']
            built[group] = dict(observed('worker-' + group, previous, 0), produced=sha(file.encode()), bytes=len(file),
                                input=dict(stdin=str(frozen), sha256=sha(frozen.read_bytes()), args=args))
        (work / name / 'payload/core-packages/images/units.json').write_text(json.dumps(units) + '\n')
        stages.append(dict(row, produced=previous, bytes=len(compiler), workers=built))

    bad = observed('bad', previous, 65)
    (work / 'bad/out').touch()
    programs = {'bad': dict(bad, refused='stage bad: exit 65: main:1:16: literal out of range for u8')}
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
    return dict(seed=dict(sha256=sha(b'initial')), shell=shell, input=inputs, stages=stages, qualified=True,
                programs=programs, compared={'c2 = c3': True, 'c3 = c3-again': True}), inputs, lock


class BootstrapEvidence(unittest.TestCase):
    def test_only_the_offline_package_projection_matches_the_release_lock(self):
        with tempfile.TemporaryDirectory() as tmp:
            inputs = Path(tmp)
            root = inputs / 'package-projection'
            path = root / 'binding.json'
            files = {}
            for name in ('exporter/out', 'runtime/ld-linux-x86-64.so.2', 'runtime/libc.so.6',
                         'runtime/libdl.so.2', 'runtime/libpthread.so.0'):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_bytes(name.encode())
                files[name] = sha(name.encode())

            def binding(producer):
                return (json.dumps(dict(files=files, version=1, producer_sha256=sha(producer)),
                                   sort_keys=True) + '\n').encode()

            raw = binding(b'producer')
            path.write_bytes(raw)
            lock = dict(package_projection_sha256=sha(raw), projection_sha256=sha(b'host'))
            with patch.dict(os.environ, HIRSEL_BOOTSTRAP_PROJECTION=str(path),
                            HIRSEL_BOOTSTRAP_PROJECTION_SHA256=sha(raw)):
                with self.assertRaisesRegex(ValueError, 'missing package projection digest'):
                    package_projection(inputs, dict(projection_sha256=sha(raw)))
                with self.assertRaisesRegex(ValueError, 'missing or redirected'):
                    package_projection(inputs / 'absent', lock)
            with self.assertRaisesRegex(bootstrap.Refused, 'binding differs'):
                package_projection(inputs, dict(lock, package_projection_sha256=lock['projection_sha256']))
            for name in files:
                with self.subTest(swapped=name):
                    (root / name).write_bytes(b'substituted')
                    with self.assertRaisesRegex(bootstrap.Refused, 'changed bootstrap projection input'):
                        package_projection(inputs, lock)
                    (root / name).write_bytes(name.encode())
            path.write_bytes(binding(b'different receipt'))
            with self.assertRaisesRegex(bootstrap.Refused, 'binding differs'):
                package_projection(inputs, lock)
            path.write_bytes(raw)
            with patch.dict(os.environ, HIRSEL_BOOTSTRAP_PROJECTION='/absent',
                            HIRSEL_BOOTSTRAP_PROJECTION_SHA256=sha(b'wrong')):
                self.assertEqual(package_projection(inputs, lock), (path, sha(raw)))

    def test_host_projection_rejects_buck2_and_missing_or_altered_inputs(self):
        self.assertEqual(bootstrap_kit.data_member.__module__, 'tools.lib.deb_unpack')
        self.assertNotIn('tools/buck2', Path(inspect.getfile(bootstrap_kit.data_member)).as_posix())
        with self.assertRaisesRegex(ValueError, 'missing host projection'):
            bootstrap_kit.host_abi(None)
        with self.assertRaisesRegex(ValueError, 'missing or redirected host projection'):
            bootstrap_kit.host_abi(Path('host-projection.json'))
        with self.assertRaisesRegex(ValueError, 'missing host projection'):
            bootstrap_kit.load(SimpleNamespace())
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            inventory = bootstrap.ROOT / config_export.HOST
            doc = dict(
                root=config_export.HOST_ROOT,
                schema_digest=sha(b'schema'),
                value=dict(hosts=[[bootstrap_kit.TRIPLE, dict(fields=[dict(
                    glibc='2.28', interpreter=bootstrap_kit.LOADER,
                    shared_libraries=list(bootstrap_kit.LIBRARIES))])]]),
                version=1,
            )
            key = hcfg.projection_key(config_export.HOST_ROOT, inventory.read_bytes())
            row = dict(status=0, stderr='', stdout=json.dumps(doc, sort_keys=True) + '\n')
            raw = (json.dumps({key: row}, sort_keys=True) + '\n').encode()
            inputs = root / 'inputs'
            inputs.mkdir()
            proj = inputs / 'host-projection.json'
            proj.write_bytes(raw)
            with patch.dict(os.environ, HIRSEL_CONFIG_PROJECTIONS='/nonexistent'):
                floor = bootstrap_kit.host_abi(proj)
            self.assertEqual(floor['glibc'], '2.28')
            stale_inv = root / 'stale.hcfg'
            stale_inv.write_bytes(inventory.read_bytes() + b'\n')
            with self.assertRaisesRegex(hcfg.ProjectionUnavailable, 'stale config projections'):
                bootstrap_kit.host_abi(proj, inventory=stale_inv)
            with self.assertRaisesRegex(bootstrap.Refused, 'differs from pin'):
                bootstrap_kit.load(SimpleNamespace(host_projection=proj, host_projection_sha256='0' * 64))
            pair = (inputs / 'package-projection/binding.json', sha(b'binding'))
            lock = dict(projection_sha256=sha(raw), package_projection_sha256=pair[1])
            with self.assertRaisesRegex(ValueError, 'missing host projection digest'):
                host_projection(inputs, dict(package_projection_sha256=sha(raw)), pair)
            with self.assertRaisesRegex(bootstrap.Refused, 'differs from pin'):
                host_projection(inputs, dict(lock, projection_sha256=pair[1]), pair)
            # An ambient .buck2/config-projections.json cannot satisfy a missing offline host-projection.json.
            fake_repo = root / 'repo'
            (fake_repo / '.buck2').mkdir(parents=True)
            (fake_repo / '.buck2/config-projections.json').write_bytes(raw)
            proj.unlink()
            with patch('bootstrap_release.ROOT', fake_repo), \
                    self.assertRaisesRegex(ValueError, 'missing or redirected host projection'):
                check_inputs(lock, inputs, pair)
            link_target = root / 'elsewhere.json'
            link_target.write_bytes(raw)
            proj.symlink_to(link_target)
            with self.assertRaisesRegex(ValueError, 'missing or redirected host projection'):
                host_projection(inputs, lock, pair)
            with self.assertRaisesRegex(ValueError, 'missing or redirected host projection'):
                bootstrap_kit.host_abi(proj)
            proj.unlink()
            for label, content, reason in [
                ('non-canonical', raw[:-1] + b' \n', 'invalid host projection'),
                ('stale-key', (json.dumps({hcfg.projection_key(config_export.HOST_ROOT, b'old'): row},
                                          sort_keys=True) + '\n').encode(), 'does not match'),
                ('extra-key', (json.dumps({key: row, hcfg.projection_key(config_export.HOST_ROOT, b'x'): row},
                                          sort_keys=True) + '\n').encode(), 'does not match'),
            ]:
                with self.subTest(case=label):
                    proj.write_bytes(content)
                    with self.assertRaisesRegex(bootstrap.Refused, reason):
                        host_projection(inputs, dict(lock, projection_sha256=sha(content)), pair)

    def test_abi_profiles_are_strict_and_never_inferred(self):
        static = bootstrap._exit_zero_elf()
        bootstrap_kit.check_abi(static, 'static', 'seed')
        for bad in (True, False, None, 'auto', 'dynamic', ''):
            with self.subTest(profile=bad), self.assertRaisesRegex(ValueError, 'unknown ABI profile'):
                bootstrap_kit.check_abi(static, bad, 'seed')
        for profile in ('empty', 'full'):
            with self.subTest(mismatch=profile), self.assertRaisesRegex(ValueError, f'expected {profile} profile'):
                bootstrap_kit.check_abi(static, profile, 'seed')
        with self.assertRaisesRegex(ValueError, 'unknown ABI profile'):
            bootstrap_kit.Binding('o', 'i', 'static', {}, abi='auto')
        with tempfile.TemporaryDirectory() as tmp:
            frozen = bootstrap_kit.Binding('o', 'i', 'static', {}, abi='static').freeze(Path(tmp) / 'b')
            self.assertEqual(frozen['pin']['abi'], 'static')
        with self.assertRaisesRegex(ValueError, 'invalid shell descriptor'):
            bootstrap_kit.shell_abi(static, 'not-hex')
        with self.assertRaisesRegex(ValueError, 'invalid section headers|missing .hirsel_host_names'):
            bootstrap_kit.shell_abi(static, '0' * 64)
        # Cross-profile receipt (full -> empty): c1 workers and c2 use producer; c3/c3-again use target.
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            receipt, inputs, lock = fixture(work)
            inputs['producer']['pin'] = dict(triple='x86_64-unknown-linux-gnu', origin='p', abi='full')
            inputs['target']['pin'] = dict(triple='x86_64-unknown-linux-gnu', origin='t', abi='empty')
            p_pin, t_pin = inputs['producer']['pin'], inputs['target']['pin']
            for i, stage in enumerate(receipt['stages']):
                stage['producer'] = p_pin if i in (0, 1) else t_pin
                stage['target'] = t_pin
                for w in stage['workers'].values():
                    w['producer'] = p_pin if i == 0 else t_pin
                    w['target'] = t_pin
            for name in ('good', 'pipe', 'wrong-error'):
                receipt['programs'][name]['producer'] = t_pin
                receipt['programs'][name]['target'] = t_pin
                receipt['programs'][name]['run']['producer'] = t_pin
            receipt['programs']['bad']['producer'] = t_pin
            receipt['programs']['bad']['target'] = t_pin
            check_receipt(receipt, work, sha(b'initial'), inputs, lock)
            bad_c2 = copy.deepcopy(receipt)
            bad_c2['stages'][1]['producer'] = t_pin
            with self.assertRaisesRegex(ValueError, 'c2: changed kit'):
                check_receipt(bad_c2, work, sha(b'initial'), inputs, lock)
            bad_c3 = copy.deepcopy(receipt)
            bad_c3['stages'][2]['producer'] = p_pin
            with self.assertRaisesRegex(ValueError, 'c3: changed kit'):
                check_receipt(bad_c3, work, sha(b'initial'), inputs, lock)

    def test_release_without_verified_inputs_cannot_run_a_standalone_seed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            seed = root / 'seed'
            seed.write_bytes(bootstrap._exit_zero_elf())
            with self.assertRaisesRegex(bootstrap.Refused, 'missing signed release inputs'):
                bootstrap.bootstrap(seed, sha(seed.read_bytes()), root / 'stages', None, release=True)
            self.assertFalse((root / 'stages').exists())

    def test_a_republished_binary_does_not_authorize_an_old_record(self):
        lock = dict(record_digest=sha(b'new'), seed_binary_sha256=sha(b'same'), archive_sha256=sha(b'kit'))
        with self.assertRaisesRegex(ValueError, 'stale_predecessor: expected record_digest'):
            check_predecessor(lock, dict(lock, record_digest=sha(b'old')))

    def test_only_the_observed_chain_can_qualify(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            receipt, inputs, lock = fixture(work)

            def verify(row):
                return check_receipt(row, work, sha(b'initial'), inputs, lock)

            verify(receipt)
            for reason, path, value in [
                ('seed substitution', ('seed', 'sha256'), sha(b'local')),
                ('wrong predecessor', ('stages', 1, 'ran'), sha(b'initial')),
                ('missing signed CLI', ('stages', 0, 'observed_execs', 0, 'path'), '/program'),
                ('undeclared tool', ('stages', 0, 'observed_execs', 1, 'sha256'), sha(b'wrong linker')),
                ('locked package read', ('stages', 0, 'observed_files'), ['/kit/hirsel']),
                ('wrong predecessor', ('stages', 2, 'workers', 'graph', 'ran'), sha(b'first')),
                ('changed worker input', ('stages', 2, 'workers', 'graph', 'input', 'sha256'), sha(b'changed')),
                ('changed worker arguments', ('stages', 1, 'workers', 'dns', 'input', 'args'), []),
                ('missing or unexpected worker', ('stages', 1, 'workers'), {}),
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
            receipt, inputs, lock = fixture(work)
            for stage, name, reason in [('c2', 'core-packages/images/units.json', 'no fixed point'),
                                        ('c3-again', 'libexec/hirsel/graph', 'omitted worker'),
                                        ('good', 'out', 'changed consumer'),
                                        ('', 'stdin', 'changed compiler input')]:
                with self.subTest(stage=stage):
                    path = work / stage / ('payload' if stage.startswith('c') else '') / name
                    data = path.read_bytes()
                    mode = path.stat().st_mode
                    path.unlink()
                    if stage != 'c3-again':
                        path.write_bytes(data + b' ')
                    with self.assertRaisesRegex(ValueError, reason):
                        check_receipt(receipt, work, sha(b'initial'), inputs, lock)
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
    if (n >= 4 && input[0] == 'f' && input[3] == 'm') {
        static char error[] = "main:4:29: field access needs a record, found WriteError\n";
        call(1, 2, (long)error, sizeof error - 1);
        call(60, 65, 0, 0);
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

    def test_primitive_write_error_ends_the_run(self):
        from types import SimpleNamespace
        import bootstrap

        (self.root / 'input').mkdir()
        kit = SimpleNamespace(shell=(b'', '0' * 64))
        runtime = dict(pin=dict(runtime='static', abi='static'), objects=[])
        with self.assertRaisesRegex(bootstrap.Refused, 'stage pipe: exit 65: main:4:29: field access needs a record'):
            bootstrap.programs(self.root, self.program, sha(self.program.read_bytes()), kit, runtime,
                               '2G', 300, lambda _: None, release=True)
        self.assertFalse((self.root / 'pipe-legacy').exists())


    def test_host_projection_verifies_against_pinned_sandboxed_exporter(self):
        import subprocess

        inputs = self.root / 'inputs'
        pkg_dir = inputs / 'package-projection'
        inventory = bootstrap.ROOT / config_export.HOST
        doc = dict(
            root=config_export.HOST_ROOT,
            schema_digest=sha(b'schema'),
            value=dict(hosts=[[bootstrap_kit.TRIPLE, dict(fields=[dict(
                glibc='2.28', interpreter=bootstrap_kit.LOADER,
                shared_libraries=list(bootstrap_kit.LIBRARIES))])]]),
            version=1,
        )
        payload = (json.dumps(doc, sort_keys=True) + '\n').encode()
        escaped = ''.join(f'\\x{b:02x}' for b in payload)
        stub = (
            'static long call(long n, long a, long b, long c) { long r; '
            '__asm__ volatile ("syscall" : "=a"(r) : "a"(n), "D"(a), "S"(b), "d"(c) : "rcx", "r11", "memory"); '
            'return r; }\n'
            f'void _start(void) {{ static const char s[] = "{escaped}"; '
            f'call(1, 1, (long)s, {len(payload)}); call(60, 0, 0, 0); }}\n'
        )
        exporter = pkg_dir / 'exporter/out'
        exporter.parent.mkdir(parents=True)
        subprocess.run(['cc', '-static', '-nostdlib', '-fno-stack-protector', '-x', 'c', '-o', exporter, '-'],
                       input=stub.encode(), check=True)
        files = {'exporter/out': sha(exporter.read_bytes())}
        for name in ('runtime/ld-linux-x86-64.so.2', 'runtime/libc.so.6',
                     'runtime/libdl.so.2', 'runtime/libpthread.so.0'):
            target = pkg_dir / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(name.encode())
            files[name] = sha(name.encode())
        binding = pkg_dir / 'binding.json'
        binding_raw = (json.dumps(dict(version=1, producer_sha256=sha(b'p'), files=files),
                                  sort_keys=True) + '\n').encode()
        binding.write_bytes(binding_raw)
        key = hcfg.projection_key(config_export.HOST_ROOT, inventory.read_bytes())
        raw = (json.dumps({key: dict(status=0, stderr='', stdout=payload.decode())}, sort_keys=True) + '\n').encode()
        proj = inputs / 'host-projection.json'
        proj.write_bytes(raw)
        pair = (binding, sha(binding_raw))
        lock = dict(projection_sha256=sha(raw), package_projection_sha256=pair[1])
        with patch.dict(os.environ, HIRSEL_CONFIG_PROJECTIONS='/nonexistent',
                        HIRSEL_CONFIG_EXPORTER='/nonexistent'):
            self.assertEqual(host_projection(inputs, lock, pair), proj)
        forged_doc = copy.deepcopy(doc)
        forged_doc['value']['hosts'][0][1]['fields'][0]['shared_libraries'].append('libevil.so.1')
        forged_raw = (json.dumps({key: dict(status=0, stderr='', stdout=json.dumps(forged_doc, sort_keys=True) + '\n')},
                                 sort_keys=True) + '\n').encode()
        proj.write_bytes(forged_raw)
        with self.assertRaisesRegex(bootstrap.Refused, 'host projection differs from verified exporter'):
            host_projection(inputs, dict(lock, projection_sha256=sha(forged_raw)), pair)


    def test_run_stage_checks_producer_and_target_abi_profiles(self):
        import subprocess

        dyn = self.root / 'dyn'
        subprocess.run(['cc', '-x', 'c', '-o', dyn, '-'], input=b'int main(void){return 0;}\n', check=True)
        dyn_bytes = dyn.read_bytes()
        if bootstrap_kit.elf_dependencies(dyn_bytes) == bootstrap_kit.PROFILES['empty']:
            bootstrap_kit.check_abi(dyn_bytes, 'empty', 'dyn')
            with self.assertRaisesRegex(ValueError, 'expected full profile'):
                bootstrap_kit.check_abi(dyn_bytes, 'full', 'dyn')
            with self.assertRaisesRegex(ValueError, 'expected static profile'):
                bootstrap_kit.check_abi(dyn_bytes, 'static', 'dyn')
        with self.assertRaisesRegex(ValueError, 'missing .hirsel_host_names'):
            bootstrap_kit.shell_abi(dyn_bytes, '0' * 64)
        # Missing abi key in producer pin is refused.
        stdin = self.root / 'in'
        stdin.write_bytes(b'ok')
        inputs = dict(stdin=str(stdin), sha256=sha(b'ok'), args=[],
                      producer=dict(pin=dict(runtime='static'), objects=[]),
                      target=dict(pin=dict(runtime='static', abi='static'), objects=[]))
        with self.assertRaisesRegex(bootstrap.Refused, 'abi'):
            bootstrap.run_stage(self.root, 'no-abi', self.program, sha(self.program.read_bytes()),
                                inputs, '2G', 300, release=True)
        # Static output when target declares 'empty' is refused.
        inputs['producer'] = dict(pin=dict(runtime='static', abi='static'), objects=[])
        inputs['target'] = dict(pin=dict(runtime='dyn', abi='empty'), objects=[])
        with self.assertRaisesRegex(bootstrap.Refused, 'expected empty profile'):
            bootstrap.run_stage(self.root, 'wrong-target', self.program, sha(self.program.read_bytes()),
                                inputs, '2G', 300, release=True)


if __name__ == '__main__':
    unittest.main()
