#!/usr/bin/env python3
"""Check Buck2 toolchain std closures and configured toolchain actions."""
import ast
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'buck2'))
SPEC = importlib.util.spec_from_file_location('buck2_sync', Path(__file__).resolve().parents[1] / 'buck2/sync.py')
sync = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(sync)


class ToolchainStdClosure(unittest.TestCase):
    def test_only_the_bundle_targets_contribute_release_std(self):
        from cargo_units import calls
        from distribution_gates import release_product

        platforms = tomllib.loads((sync.ROOT / 'third-party/reindeer.toml').read_text())['platform']
        hosts = {row['target'] for row in platforms.values() if row['execution-platform']}
        rules = {
            ast.literal_eval(fields['name']): (call.func.id, fields)
            for _, call, fields in calls((sync.ROOT / 'BUCK').read_text())
            if 'name' in fields
        }

        def closure(*roots):
            pending = list(roots)
            seen = set()
            while pending:
                name = pending.pop()
                if name in seen:
                    continue
                seen.add(name)
                _, fields = rules[name]
                for value in fields.values():
                    for node in ast.walk(value):
                        if isinstance(node, ast.Constant) and isinstance(node.value, str):
                            label = node.value.removeprefix('root//').removeprefix('//')
                            if label.startswith(':') and (dep := label[1:].split('[', 1)[0]) in rules:
                                pending.append(dep)
            return seen

        def release_std(name):
            targets = set()
            for dep in closure(name):
                kind, fields = rules[dep]
                if kind == 'hirsel_std_release':
                    self.assertIn('triple', fields, f'{dep} must build std for a single target')
                    targets.add(ast.literal_eval(fields['triple']))
            return targets

        packages = {name for name, (kind, _) in rules.items() if kind == 'hirsel_toolchain_package'}
        self.assertTrue(packages)
        repros = {name for name, (kind, _) in rules.items() if kind == 'hirsel_repro_install'}
        self.assertEqual(repros, {'hirsel-repro'} | {p.replace('toolchain-package-', 'hirsel-repro-') for p in packages})
        for name in repros:
            with self.subTest(name=name):
                root = name.replace('hirsel-repro-', 'toolchain-package-')
                expected = closure(root) & packages if root in packages else set()
                reached = closure(name)
                self.assertEqual(reached & packages, expected)
                self.assertIn('hirsel-cli-bin-hirsel', reached)
                self.assertEqual(ast.literal_eval(rules[name][1]['runtime']), '//:hirsel-core-rt-archives-host')
                self.assertFalse(reached & {'hirsel-toolchain', 'place-test-install', 'toolchain-helpers',
                                            'toolchain-packages', 'hirsel-toolchain-base'})
                self.assertEqual(release_std(name), set())

        self.assertEqual(release_std('hirsel-toolchain'), hosts)
        for package_set in ('toolchain-packages', 'place-starter-packages'):
            with self.subTest(package_set=package_set):
                self.assertEqual(release_std(package_set), set())
        runtimes = release_product(sync.generated.Reads(sync.ROOT))['runtime_targets']
        self.assertEqual(release_std('hirsel-toolchain-dist'), {
            triple for triple, row in runtimes.items() if 'slots' not in row
        })


class ToolchainActions(unittest.TestCase):
    """Query the configured actions from a prepared checkout without building a distribution."""

    def actions(self, profile, query):
        buck = sync.ROOT / '.buck2/bin/buck2'
        return json.loads(subprocess.check_output(
            [buck, 'aquery', '--target-platforms', f'//tools/buck2:{profile}', query,
             '--json', '-a', '^category$|^cmd$'], cwd=sync.ROOT))

    def test_repro_installs_only_its_transitive_archives_and_checks_on_demand(self):
        for name, archives in [('hirsel-repro', []), ('hirsel-repro-runner', ['claim_rule', 'runner', 'store'])]:
            with self.subTest(name=name):
                actions = self.actions('checked', f'deps("//:{name}", 1)')
                self.assertCountEqual([row['category'] for row in actions.values() if 'category' in row],
                                      ['repro_install', 'rustc', 'core_runtime_parts', 'link_kit'] +
                                      ['toolchain_packages'] * len(archives))
                command, = [row['cmd'] for row in actions.values() if row.get('category') == 'repro_install']
                self.assertIn('core-product --install "$root" --runtime', command)
                self.assertIn('--link-kit', command)
                self.assertIn('root//tools/buck2:checked#', next(key for key, row in actions.items()
                                                                 if row.get('category') == 'rustc'))
                self.assertIn('std-product --install "$root"', command)
                self.assertEqual(command.count('--runtime'), 1)
                self.assertNotIn('toolchain-images', command)
                self.assertCountEqual([Path(arg).name for arg in command.strip('[]').split(', ') if arg.endswith('.hpkg')],
                                      [f'{package}-1.hpkg' for package in archives])

    def test_place_invalidation(self):
        from _support.place_install import target_hashes

        products = {'place-test-products', 'place-fault-products'}
        images = {'place-test-images', 'place-fault-images'}
        installs = {'board-served-install', 'place-test-install', 'place-fault-install'}
        targets = products | images | installs | {'hirsel-repro', 'hirsel-repro-runner'}

        baseline = target_hashes(sync.ROOT, targets)
        self.assertEqual(baseline.keys(), targets)
        for path, changed in [('core/programs/platform/places-harness.hirsel', installs),
                              ('core/programs/jwtbind/jwtbind.hirsel', images | installs),
                              ('crates/hirsel-cli-bin/src/main.rs', targets)]:
            with self.subTest(path=path):
                after = target_hashes(sync.ROOT, targets, path)
                self.assertEqual(after.keys(), targets)
                self.assertEqual({name for name in targets if after[name] != baseline[name]}, changed)

    def test_place_inputs_and_helpers(self):
        from _support.place_install import assert_inputs

        common = {'pack_host', 'supervisor', 'local_bucket', 'fleet_control', 'fleet_janitor'}
        for name, prefix, helpers in [
                ('place-test-install', 'place-test', common | {'store_desk'}),
                ('place-fault-install', 'place-fault', common | {'store_desk'}),
                ('board-served-install', 'place-test', common | {'places_harness', 'platform_main'})]:
            for profile in ('checked', 'release'):
                with self.subTest(name=name, profile=profile):
                    assert_inputs(self, profile, name, prefix, helpers)

    def test_served_assembly_rejects_missing_executables(self):
        from _support.place_install import assembly_cases

        actions = self.actions('checked', '"//:board-served-install"')
        command, = [v['cmd'] for v in actions.values() if v.get('category') == 'place_assemble']
        with tempfile.TemporaryDirectory() as work:
            for missing, result, dest, helpers in assembly_cases(command, work):
                if missing:
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(f'missing executable: {missing}', result.stderr)
                else:
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual((dest / 'proof').read_text(), 'registered')
                    self.assertEqual({p.name: p.read_text() for p in (dest / 'libexec/hirsel').iterdir()},
                                     {name: name for name in helpers})

    def test_images_depend_on_the_matching_base_and_packages_only(self):
        from _support.place_install import assert_image_requests
        for profile in ('checked', 'release'):
            with self.subTest(profile=profile):
                assert_image_requests(self, sync.ROOT, profile)
                actions = self.actions(profile, 'deps(attrfilter(category, toolchain_images, deps("//:hirsel-toolchain", 1)), 1)')
                self.assertCountEqual([row['category'] for row in actions.values()],
                                      ['toolchain_base', 'symlinked_dir', 'toolchain_images'])
                for label in actions:
                    self.assertIn(f'//tools/buck2:{profile}#', label)
                images, = [row['cmd'] for row in actions.values() if row['category'] == 'toolchain_images']
                self.assertIn('"$root/hirsel" toolchain-images "$root"', images)
                self.assertIn('__hirsel-toolchain-base__', images)
                self.assertIn('__toolchain-packages__', images)
                assembly = self.actions(profile, '"//:hirsel-toolchain"')
                bundle, = [row['cmd'] for row in assembly.values() if row.get('category') == 'toolchain_bundle']
                self.assertNotIn('toolchain-images', bundle)
                self.assertIn('__toolchain-helpers__', bundle)
                self.assertIn('.hirsel_host=', bundle)
                self.assertIn('__hirsel-worker-bin-hirsel-worker__', bundle)


if __name__ == '__main__':
    unittest.main()
