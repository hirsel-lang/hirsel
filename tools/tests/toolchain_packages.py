#!/usr/bin/env python3
"""Check package trust when packing members and checking from source."""

import json
import os
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
from tools.lib import hcfg


def source_inputs(work, root_package):
    """A --source-core inputs file: core, std and the root package's path dependencies."""
    core, std = {'name': 'core', 'version': '1'}, {'name': 'std', 'version': '1'}
    packages = [{'package': core, 'dependencies': [], 'sources': hcfg.library_sources(ROOT / 'core/core', True)},
                {'package': std, 'comptime': hcfg.package(ROOT / 'core/std')['comptime'],
                 'dependencies': [core], 'sources': hcfg.library_sources(ROOT / 'core/std', False)}]
    done = {}

    def visit(directory):
        directory = directory.resolve()
        if directory in done:
            return done[directory]
        manifest = hcfg.package(directory)
        dependencies = [core]
        for name, dep in manifest.get('dependencies', {}).items():
            dependencies.append(visit(directory / dep['path']) if 'path' in dep
                                else {'name': name, 'version': str(dep['major'])})
        package = {'name': manifest['name'], 'version': str(manifest['version'].split('.')[0])}
        packages.append({'package': package, 'comptime': manifest['comptime'],
                         'dependencies': dependencies, 'toolchain': False, 'sources': [
            {'file': str(directory / file), 'modules': module.split('.'), 'signatures': False}
            for file, module in manifest['sources'].items()]})
        done[directory] = package
        return package

    visit(root_package)
    path = work / 'inputs.json'
    path.write_text(json.dumps({'core': core, 'packages': packages}) + '\n')
    return path


class ToolchainPackages(unittest.TestCase):
    def test_captured_policy_uses_lossless_compiler_input_integers(self):
        compiler = Path(os.environ['HIRSEL_PACK_COMPILER']).resolve()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'hirsel.hcfg').write_text(
                'pkg_v1.Package(name: "probe", version: "1.0.0", charge: ChargeV1, '
                'sources: [], dependencies: [], comptime: Some(Comptime('
                'steps: 18446744073709551615, activations: 0)))\n')
            self.assertEqual(hcfg.package(root, compiler)['comptime'], {
                'steps': (1 << 64) - 1, 'bytes': 1 << 26, 'activations': 0, 'package_steps': 1 << 25})

    def test_vendored_store_is_what_the_pins_regenerate(self):
        """Oracle: toolchain_pins.py's own regenerate over the checked-in pins."""
        compiler = Path(os.environ['HIRSEL_PACK_COMPILER']).resolve()
        check = subprocess.run([sys.executable, ROOT / 'core/tools/toolchain_pins.py', compiler, '--check'],
                               cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(check.returncode, 0, check.stdout + check.stderr)

    def test_native_lock_table_is_what_the_toolchain_regenerates(self):
        """Oracle: the inventory, the toolchain manifests and core/vendor, read afresh."""
        compiler = Path(os.environ['HIRSEL_PACK_COMPILER']).resolve()
        check = subprocess.run([sys.executable, ROOT / 'tools/self-hosting/toolchain_lock_data.py', compiler, '--check'],
                               cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(check.returncode, 0, check.stdout + check.stderr)

    def test_pack_member_with_authority(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sources = root / 'sources'
            for library in ('core', 'std'):
                (root / library).symlink_to((Path('core') / library).resolve(), target_is_directory=True)
            output = root / 'archives'
            work = root / 'work'
            claim_rule = sources / 'claim_rule'
            store = sources / 'store'
            runner = sources / 'runner'
            claim_rule.mkdir(parents=True)
            store.mkdir()
            runner.mkdir()
            (sources / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ["claim_rule", "store", "runner"])\n')
            for package in (claim_rule, store, runner):
                deps = ['("std", Toolchain(package: "std", major: 1, authority: []))']
                if package == store:
                    deps.append('("claim_rule", Path(package: "claim_rule", major: 1, path: "../claim_rule", authority: []))')
                if package == runner:
                    deps.append('("store", Path(package: "store", major: 1, path: "../store", authority: [Dir, Clock]))')
                (package / 'hirsel.hcfg').write_text(
                    f'pkg_v1.Package(name: "{package.name}", version: "1.0.0", charge: ChargeV1, '
                    f'sources: [("{package.name}.hirsel", "{package.name}")], dependencies: [{", ".join(deps)}])\n',
                    encoding='utf-8')
            (claim_rule / 'claim_rule.hirsel').write_text('pub fn admitted() -> bool { true }\n')
            (store / 'store.hirsel').write_text(
                'pub fn sample_count() -> u64 {\n'
                '    let kept = log.samples(0)\n'
                '    let _ = log.finish_samples(take kept)\n'
                '    7u64\n}\n')
            (runner / 'runner.hirsel').write_text('pub fn load() -> u64 { store.sample_count() }\n')

            compiler = Path(os.environ['HIRSEL_PACK_COMPILER']).resolve()
            untrusted = subprocess.run([compiler, 'pack', store, '--libraries', root, '--output',
                                        root / 'untrusted.hpkg'], capture_output=True, text=True)
            self.assertNotEqual(untrusted.returncode, 0)
            self.assertIn('core@1/log/samples` is private', untrusted.stderr)
            self.assertFalse((root / 'untrusted.hpkg').exists())

            inputs = source_inputs(root, store)
            untrusted = subprocess.run([compiler, 'check', '--source-core', '--inputs', inputs,
                                        '--store', root / 'check-store'], capture_output=True, text=True)
            self.assertNotEqual(untrusted.returncode, 0)
            self.assertIn('core@1/log/samples` is private', untrusted.stderr)

            for package in (store, runner):
                manifest = ROOT / 'core/programs' / package.name / 'hirsel.hcfg'
                pins = hcfg.read(manifest, 'pkg_v1.Package', compiler)['dependencies']
                published = []
                for alias, pin in pins:
                    if pin['case'] == 'Published':
                        fields = pin['fields']
                        authority = ', '.join(cap['case'] for cap in fields['authority'])
                        published.append(
                            f'({json.dumps(alias)}, Published(package: {json.dumps(fields["package"])}, '
                            f'major: {fields["major"]}, root: {json.dumps(fields["root"])}, '
                            f'locator: Store, authority: [{authority}]))'
                        )
                if published:
                    fixture = package / 'hirsel.hcfg'
                    fixture.write_text(fixture.read_text().replace(
                        'dependencies: [', 'dependencies: [' + ', '.join(published) + ', ', 1))
            expected = dict(hcfg.read(runner / 'hirsel.hcfg', 'pkg_v1.Package', compiler)['dependencies'])
            expected['store'] = {'case': 'Toolchain', 'fields': {
                'package': 'store', 'major': 1, 'authority': []}}
            programs = Path(os.environ['HIRSEL_PACK_PROGRAMS']).resolve()
            subprocess.run([sys.executable, programs, 'pack', compiler, sources, output, work,
                            'claim_rule', 'store', 'runner'], cwd=root, check=True)

            staged = subprocess.check_output([compiler, 'config', 'export', work / 'runner/hirsel.hcfg', '--json'])
            bindings = dict(json.loads(staged)['result']['value']['dependencies'])
            self.assertEqual(bindings, expected)
            self.assertEqual({path.name for path in output.iterdir()}, {'claim_rule-1.hpkg', 'store-1.hpkg', 'runner-1.hpkg'})

    def test_driver_stages_against_its_closed_example_alone(self):
        """Bug: a driver ships, or skips its body check, without its author's closed example:
        staging binds no client (every `client.` name fails), checks no body, or leaks the
        example into the staged package's bindings, files or archives.
        Oracle: the driver's own source manifest, whose only client binding is Open."""
        compiler = Path(os.environ['HIRSEL_PACK_COMPILER']).resolve()
        programs = Path(os.environ['HIRSEL_PACK_PROGRAMS']).resolve()
        inputs = Path(os.environ['HIRSEL_DRIVER_INPUTS']).resolve()
        installed = [inputs / name for name in ('claim_rule-1.hpkg', 'store-1.hpkg', 'runner-1.hpkg')]
        source = ROOT / 'core/programs/runner_driver'
        expected = dict(hcfg.read(source / 'hirsel.hcfg', 'pkg_v1.Package', compiler)['dependencies'])
        self.assertEqual(expected['client']['case'], 'Open')
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def pack(name, example=True, edit=lambda body: body):
                sources = root / name / 'sources'
                sources.mkdir(parents=True)
                for library in ('core', 'std'):
                    (root / name / library).symlink_to(ROOT / 'core' / library, target_is_directory=True)
                shutil.copytree(source, sources / 'runner_driver', copy_function=shutil.copyfile)
                body = sources / 'runner_driver/runner-driver.hirsel'
                body.write_text(edit(body.read_text()))
                closed = ['--closed-example', f'runner_driver={sources}/runner_driver/fixtures/example_client']
                return subprocess.run(
                    [sys.executable, programs, 'pack', compiler, sources, root / name / 'out', root / name / 'work',
                     'runner_driver', *(closed if example else []), '--', *installed],
                    cwd=root, capture_output=True, text=True)

            for name, refused, said in (
                    ('missing', pack('missing', example=False), 'is a driver; pass --closed-example'),
                    ('broken', pack('broken', edit=lambda body: body.replace(
                        'client.register,', 'client.unregistered,', 1)), 'client.unregistered')):
                self.assertNotEqual(refused.returncode, 0, name)
                self.assertIn(said, refused.stdout + refused.stderr)
                self.assertFalse((root / name / 'out/runner_driver-1.hpkg').exists())

            packed = pack('packed')
            self.assertEqual(packed.returncode, 0, packed.stdout + packed.stderr)
            staged = root / 'packed/work/runner_driver'
            bindings = dict(json.loads(subprocess.check_output(
                [compiler, 'config', 'export', staged / 'hirsel.hcfg', '--json']))['result']['value']['dependencies'])
            self.assertEqual(bindings.keys(), expected.keys())
            self.assertEqual(bindings['client'], expected['client'])
            self.assertFalse((staged / 'fixtures/example_client').exists())
            example = hcfg.read(source / 'fixtures/example_client/hirsel.hcfg', 'pkg_v1.Package', compiler)['name']
            for kept in (staged / 'hirsel.lock', staged / 'hirsel.hcfg'):
                self.assertNotIn(example, kept.read_text(), kept.name)
            self.assertEqual({path.name for path in (root / 'packed/out').iterdir()}, {'runner_driver-1.hpkg'})


if __name__ == '__main__':
    unittest.main()
