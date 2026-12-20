"""Producer and cross-target native kit identities in the Cargo projection."""
import ast
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'buck2'))
from cargo_units import Resolution, calls


class NativeKitAliases(unittest.TestCase):
    def test_execution_units_stay_on_the_producer(self):
        platforms = {'linux-x86_64': 'x86_64', 'linux-arm64': 'aarch64'}
        graph = Resolution.__new__(Resolution)
        graph.preferred = {'hirsel-rt-contained-unittest': 'admission'}
        graph.runtime_unit = lambda features: 'base'
        graph.label = lambda key: '//:' + key
        graph.units = {'base': {'variants': {}}, 'admission': {'variants': {}}}
        for platform, arch in platforms.items():
            graph.units['base']['variants'][platform] = dict(edges=[
                ('hirsel_rt_host', 'provider-' + arch), ('hirsel_rt_kernel', 'kernel-' + arch)])
            graph.units['admission']['variants'][platform] = dict(edges=[
                ('hirsel_core_contained', 'contained-' + arch)])
            graph.units['provider-' + arch] = {'variants': {
                platform: dict(edges=[('hirsel_compiler', 'supervisor-' + arch)])}}
            graph.units['contained-' + arch] = {'variants': {
                platform: dict(edges=[('cranelift_codegen', 'cranelift-' + arch), ('wasmtime', 'wasm-' + arch)])}}
        for graph.host_platform, arch in platforms.items():
            rules = {}
            for _, call, attrs in calls('\n'.join(graph.native_kit_aliases())):
                self.assertEqual(call.func.id, 'configured_alias')
                name = ast.literal_eval(attrs['name'])
                self.assertNotIn(name, rules)
                rules[name] = (ast.literal_eval(attrs['actual']), ast.literal_eval(attrs['platform']))
            expected = {}
            for name in ('kernel', 'provider', 'supervisor', 'loader'):
                label = 'hirsel-core-rt-standalone-base-native-host' if name == 'loader' else name + '-' + arch
                expected['kit-' + name] = ('//:' + label, 'root//tools/buck2:runtime-' + arch)
            for output in platforms.values():
                expected['kit-provider-' + output] = ('//:provider-' + output, 'root//tools/buck2:runtime-' + output)
            for engine in ('wasm', 'cranelift', 'llvm'):
                label = 'toolchains//:engine-llvm' if engine == 'llvm' else '//:' + engine + '-' + arch
                expected['kit-' + engine] = (label, 'root//tools/buck2:checked')
            self.assertEqual(rules, expected)

        graph.host_platform = 'linux-x86_64'
        base = graph.units['base']
        base['edges'] = base['variants']['linux-x86_64']['edges']
        del base['variants']['linux-arm64']
        with self.assertRaisesRegex(ValueError, 'linux-arm64'):
            list(graph.native_kit_aliases())


if __name__ == '__main__':
    unittest.main()
