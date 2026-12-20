#!/usr/bin/env python3
"""The compiler's logical charge report is exact JSON and leaves a program's behavior unchanged."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest



class MemoryReport(unittest.TestCase):
    def test_driver_option_preserves_status_and_output_on_both_engines(self):
        compiler = Path(os.environ['HIRSEL_REPORT_COMPILER']).resolve()
        cc = Path(os.environ['LLVM_SYS_231_PREFIX']) / 'bin/clang'
        with tempfile.TemporaryDirectory(prefix='hirsel-memory-driver-') as scratch:
            scratch = Path(scratch)
            source = scratch / 'source'
            source.mkdir()
            main = source / 'main.hirsel'
            main.write_text('''pub fn main() -> Result[(), Exit] { Ok(()) }
pub fn code() -> Result[(), Exit] { Error(Exit(status: 7)) }
pub fn caught() -> Result[(), Exit] {
    match isolate(fn() -> u64 { option.unwrap(None) }) {
        Ok(Error(_)) => Ok(()),
        _ => Error(Exit(status: 1)),
    }
}
''')
            caught_balances = {}
            caught_main_balances = {}
            for engine in ['direct-release', 'direct']:
                for entry, limit, expected, peak in [
                    ('main', 4096, 0, 288), ('code', 4096, 7, 288),
                    ('main', 0, 2, 0), ('caught', 4096, 0, 320),
                ]:
                    outcomes = []
                    for observed in [False, True]:
                        key = f'{engine}-{entry}-{limit}-{observed}'
                        archive_env = 'HIRSEL_CORE_RT_OBSERVED_ARCHIVES' if observed else 'HIRSEL_CORE_RT_DEFAULT_ARCHIVES'
                        archive = Path(os.environ[archive_env]).resolve() / 'x86_64-unknown-linux-gnu/libhirsel_core_rt.a'
                        binary, report_path = scratch / key, scratch / (key + '.json')
                        args = [str(compiler), 'build', str(source), '--entry', 'local/app@1/main/' + entry,
                                '--backend', 'direct', '--set', f'build.root_limit={limit}', '--runtime', str(archive),
                                '--cc', str(cc), '--store', str(scratch / 'store'), '--json', '-o', str(binary)]
                        if engine == 'direct-release':
                            args.append('--release')
                        if observed:
                            args += ['--logical-charge-report', str(report_path)]
                        build = subprocess.run(args, capture_output=True, text=True)
                        if limit == 0:
                            self.assertEqual(build.returncode, expected, build.stdout + build.stderr)
                            self.assertEqual(build.stderr, '')
                            response = json.loads(build.stdout)
                            self.assertEqual(response['outcome'], {'effect': 'none', 'kind': 'Invalid'})
                            self.assertEqual(response['error']['code'], 'invalid_input')
                            self.assertEqual(response['error']['message'],
                                             'build.root_limit: 0 is outside 288 through 18446744073709551615')
                            self.assertFalse(binary.exists())
                            self.assertFalse(report_path.exists())
                            outcomes.append(response)
                            continue
                        self.assertEqual(build.returncode, 0, build.stdout + build.stderr)
                        run = subprocess.run([binary], capture_output=True)
                        self.assertEqual(run.returncode, expected, run.stderr)
                        outcomes.append((run.returncode, run.stdout, run.stderr))
                        if observed:
                            report = json.loads(report_path.read_text())
                            self.assertTrue(report['observation_mode'])
                            self.assertEqual(report['peak_root_reserved_bytes'], peak)
                            self.assertEqual([report[x] for x in ['retained_bytes', 'slack_bytes']], [0, 0])
                            if entry == 'caught':
                                caught_balances[engine] = report['charged_bytes']
                                caught_main_balances[engine] = next(p['charged_bytes'] for p in report['phases'] if p['name'] == 'main')
                            else:
                                self.assertEqual(report['charged_bytes'], 0)
                    self.assertEqual(outcomes[0], outcomes[1])

            self.assertEqual(caught_balances, {'direct': 0, 'direct-release': 0})
            # The startup cell was refunded with the caught chain. Main still
            # owns its task record and the replacement cell at this checkpoint.
            self.assertEqual(caught_main_balances, {'direct': 288, 'direct-release': 288})

    def test_each_report_path_is_written_from_one_store(self):
        """The charge-report path is a link-plan input the environment does not
        cover: two Direct development requests that differ only in it share
        every instance and entry record, and each executable writes its own
        path. A plan key without the path links the first request's executable
        again, which writes the first path."""
        compiler = Path(os.environ['HIRSEL_REPORT_COMPILER']).resolve()
        cc = Path(os.environ['LLVM_SYS_231_PREFIX']) / 'bin/clang'
        archive = Path(os.environ['HIRSEL_CORE_RT_OBSERVED_ARCHIVES']).resolve() / 'x86_64-unknown-linux-gnu/libhirsel_core_rt.a'
        with tempfile.TemporaryDirectory(prefix='hirsel-memory-path-') as scratch:
            scratch = Path(scratch)
            source = scratch / 'source'
            source.mkdir()
            (source / 'main.hirsel').write_text('pub fn main() -> Result[(), Exit] { Error(Exit(status:7)) }\n')
            for name in ['one', 'two']:
                binary, report_path = scratch / name, scratch / (name + '.json')
                build = subprocess.run([str(compiler), 'build', str(source), '--entry', 'local/app@1/main/main',
                                        '--backend', 'direct', '--runtime', str(archive), '--cc', str(cc),
                                        '--store', str(scratch / 'store'), '--json', '-o', str(binary),
                                        '--logical-charge-report', str(report_path)], capture_output=True, text=True)
                self.assertEqual(build.returncode, 0, build.stdout + build.stderr)
                self.assertEqual(subprocess.run([binary]).returncode, 7)
                self.assertTrue(json.loads(report_path.read_text())['observation_mode'], name)
            self.assertEqual(json.loads(build.stdout)['result']['native']['compiled'], 0, 'the second request hits every unit')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--test-threads', type=int, choices=[1], default=1)
    parser.parse_args()
    unittest.main(argv=[__file__], verbosity=2)
