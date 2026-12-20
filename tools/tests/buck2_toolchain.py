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
                self.assertIn('hirsel-native', reached)
                self.assertNotIn('desktop-runtime-archives', reached)
                self.assertFalse(reached & {'hirsel-toolchain', 'place-test-install', 'toolchain-helpers',
                                            'toolchain-packages', 'hirsel-toolchain-base'})
                self.assertEqual(release_std(name), set())

        self.assertEqual(release_std('hirsel-toolchain'), hosts)
        for package_set in ('toolchain-packages', 'place-starter-packages'):
            with self.subTest(package_set=package_set):
                self.assertEqual(release_std(package_set), set())
        product = release_product(sync.generated.Reads(sync.ROOT))
        runtimes = product['runtime_targets']
        for target in ('hirsel-toolchain', 'hirsel-toolchain-linux-dist', 'hirsel-toolchain-dist'):
            reached = closure(target)
            self.assertFalse({dep for dep in reached if dep.startswith('hirsel-core-rt')}, target)
            _, base = rules[target + '-base']
            slots = ast.literal_eval(base['runtimes'])
            self.assertEqual(set(slots), set(product['runtime_slots']))
            for slot, archive in slots.items():
                kind, fields = rules[archive.removeprefix('//:')]
                self.assertEqual(kind, 'hirsel_desktop_archives')
                self.assertEqual(ast.literal_eval(fields['slot']), slot)
        self.assertEqual(ast.literal_eval(rules['hirsel-toolchain-dist-base'][1]['embed_runtime']),
                         '//:apple-embed-archives')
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
                                      ['repro_install', 'symlinked_dir'] +
                                      ['toolchain_packages'] * len(archives))
                command, = [row['cmd'] for row in actions.values() if row.get('category') == 'repro_install']
                self.assertIn('/hirsel-native/hirsel-native', command)
                self.assertTrue(any('toolchains//:hirsel-native (root//tools/buck2:checked#' in key for key in actions))
                self.assertIn('cp -RL "$(dirname "$2")/toolchain" "$bin/toolchain"', command)
                self.assertIn('ln -s libexec/hirsel/hirsel-native "$root/hirsel"', command)
                self.assertNotIn('-product --install', command)
                self.assertNotIn('--runtime', command)
                self.assertNotIn('--link-kit', command)
                self.assertNotIn('toolchain-images', command)
                self.assertCountEqual([Path(arg).name for arg in command.strip('[]').split(', ') if arg.endswith('.hpkg')],
                                      [f'{package}-1.hpkg' for package in archives])

    def test_dev_fixture_stages_extend_one_store_per_installation(self):
        normal = [('0', 'executable'), ('0', 'module')]
        normal += [(str(r), 'executable', 'module') for r in range(1, 4)]
        normal += [('2', 'optimized'), ('diff', 'module', 'dedicated'), ('watch', 'module', 'dedicated')]
        fault = [(str(r), 'fault') for r in range(5)]
        for target, install, runtime, expected in [
                ('dev-fixture-cache', 'place-test-install', 'runtime-contained-pic', normal),
                ('dev-fault-cache', 'place-fault-install', 'runtime-fault-pic', fault)]:
            with self.subTest(target=target):
                actions = self.actions('checked', f'attrfilter(category, dev_fixture_cache, deps("//:{target}", 8))')
                stages = {}
                for row in actions.values():
                    args = row['cmd'].strip('[]').split(', ')
                    self.assertIn(f'__{install}__', args[2])
                    self.assertIn(f'__{runtime}__', args[5])
                    split = args.index('--')
                    self.assertIn(split, (9, 10))
                    previous = Path(args[9]).name if split == 10 else None
                    self.assertNotIn(previous, stages)
                    stages[previous] = (Path(args[6]).name, (args[8], *args[split + 1:]))
                output = None
                for build in expected:
                    output, stage = stages.pop(output)
                    self.assertEqual(stage, build)
                self.assertEqual(output, "cache")
                self.assertFalse(stages)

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
                              ('tools/buck2/toolchains/hirsel-native/hirsel', targets)]:
            with self.subTest(path=path):
                after = target_hashes(sync.ROOT, targets, path)
                self.assertEqual(after.keys(), targets)
                self.assertEqual({name for name in targets if after[name] != baseline[name]}, changed)

    def test_place_inputs_and_helpers(self):
        from _support.place_install import assert_inputs

        common = {'pack_host', 'supervisor', 'local_bucket', 'fleet_control', 'fleet_janitor'}
        for name, prefix, helpers in [
                ('place-test-install', 'place-test', common | {'store_desk', 'places_harness', 'store_tool'}),
                ('place-fault-install', 'place-fault', common | {'store_desk'}),
                ('board-served-install', 'place-test', common | {'places_harness', 'platform_main'})]:
            for profile in ('checked', 'release'):
                with self.subTest(name=name, profile=profile):
                    assert_inputs(self, profile, name, prefix, helpers)

    def test_place_images_separate_objects_from_proofs_and_registration(self):
        actions = self.actions('checked', 'deps("//:place-test-images", 1)')
        command, = [v['cmd'] for v in actions.values() if v.get('category') == 'place_images']
        shell, flag, script, arg0, _, _, _, _, _, *outputs = command.strip('[]').split(', ')
        families = [Path(path).name for path in outputs]
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            products = root / 'products'
            prepared = products / 'core-packages/prepared'
            for family in families:
                directory = prepared / 'objects' / family
                directory.mkdir(parents=True)
                (directory / 'object').write_text(family)
            (prepared / 'proof').write_bytes(b'proof')
            (products / 'hirsel-core-toolchain.json').write_bytes(b'registration')
            (root / 'runner-1.hpkg').write_bytes(b'package')
            prefix = root / 'prefix'
            subprocess.run([shell, flag, script, arg0, root, prefix, '/bin/true', products, root, *families],
                           cwd=root, env={'BUCK_SCRATCH_PATH': work}, check=True)
            self.assertEqual((prefix / 'hirsel-core-toolchain.json').read_bytes(), b'registration')
            self.assertEqual((prefix / 'core-packages/prepared/proof').read_bytes(), b'proof')
            self.assertEqual((prefix / 'core-packages/runner-1.hpkg').read_bytes(), b'package')
            self.assertEqual(list((prefix / 'core-packages/prepared/objects').iterdir()), [])
            for family in ('annexes', 'bodies', 'groups'):
                self.assertEqual((root / family / 'object').read_text(), family)

    def test_served_assembly_rejects_missing_executables(self):
        from _support.place_install import assembly_cases

        actions = self.actions('checked', 'deps("//:board-served-install", 1)')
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
                    self.assertTrue(all((dest / 'libexec/hirsel' / name).stat().st_mode & 0o111 for name in helpers))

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
                self.assertIn('cp "$packages"/*.hpkg "$root/core-packages/"', images)
                self.assertNotIn('toolchain-images', images)
                self.assertIn('__hirsel-toolchain-base__', images)
                self.assertIn('__toolchain-packages__', images)
                assembly = self.actions(profile, '"//:hirsel-toolchain"')
                bundle, = [row['cmd'] for row in assembly.values() if row.get('category') == 'toolchain_bundle']
                self.assertNotIn('toolchain-images', bundle)
                self.assertIn('__toolchain-helpers__', bundle)
                self.assertIn('.hirsel_host=', bundle)


if __name__ == '__main__':
    unittest.main()
