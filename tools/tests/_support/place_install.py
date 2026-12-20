"""Buck graph probes and executable fixtures for the Place installation tests."""
import json
from pathlib import Path
import platform
import subprocess
import sys


def assert_image_requests(case, root, profile):
    images = {'place-test-images', 'place-fault-images', 'driver-image-install', 'hirsel-toolchain-package-images',
              'hirsel-toolchain-linux-dist-package-images', 'hirsel-toolchain-dist-package-images'}
    products = {'place-test-products', 'place-fault-products'}
    query = 'set(' + ' '.join(f'"//:{name}"' for name in sorted(images | products)) + ')'
    rows = json.loads(subprocess.check_output([
        root / '.buck2/bin/buck2', 'cquery', '--target-platforms', f'//tools/buck2:{profile}', query,
        '--json', '-a', r'^buck\.execution_platform$|^product_jobs$'], cwd=root))
    requests = json.loads((root / 'tools/buck2/action-sizes.json').read_text())['special_requests']
    case.assertEqual(requests['toolchain_images']['cpu_count'], 4)
    targets = {label.split()[0].removeprefix('root//:'): row for label, row in rows.items()}
    case.assertEqual(targets.keys(), images | products)
    for name, row in targets.items():
        request = requests['toolchain_images' if name in images else 'place_test_install']
        jobs = request['cpu_count']
        case.assertEqual(row['product_jobs'], jobs, name)
        case.assertEqual(row['buck.execution_platform'], f"root//tools/buck2:pool_{jobs}_{request['memory_kb']}", name)
    driver = case.actions(profile, '"//:driver-image-install"')
    command, = [v['cmd'] for v in driver.values() if v.get('category') == 'toolchain_images']
    case.assertIn('__hirsel-toolchain-base__', command)
    case.assertIn('__place-starter-packages__', command)


def target_hashes(root, targets, *modified):
    args = [root / '.buck2/bin/buck2', 'targets', '--show-target-hash',
            '--target-hash-file-mode', 'paths_only', '--target-hash-recursive', 'true',
            *['//:' + name for name in sorted(targets)]]
    if modified:
        args.extend(['--target-hash-modified-paths', *modified])
    rows = subprocess.check_output(args, cwd=root, text=True).splitlines()
    return {label.removeprefix('root//:'): digest for label, digest in map(str.split, rows)}


def assert_inputs(case, profile, name, prefix, helpers):
    root = f'deps("//:{name}", 1)'
    actions = case.actions(profile, f'{root} + deps(attrfilter(category, place_assemble, {root}), 1)')
    native = sys.platform == 'linux' and platform.machine() == 'x86_64'
    native_dirs = ['symlinked_dir'] if native else []
    source_tools = ['copy' if native else 'source_tool', 'source_registration'] * 3 + [
        'source_tool', 'source_registration',
    ]
    case.assertCountEqual([row['category'] for row in actions.values() if 'category' in row],
                          ['symlinked_dir', *native_dirs, *source_tools, 'place_assemble', 'place_images'] +
                          ['toolchain_helper'] * (len(helpers) - 1))
    assembly, = [v['cmd'] for v in actions.values() if v.get('category') == 'place_assemble']
    case.assertIn(f'__{prefix}-images__', assembly)
    case.assertEqual([Path(arg).name for arg in assembly.strip('[]').split(', ')[4:6]], ['prefix', 'prefix'])
    case.assertIn('/hirsel-native/toolchain/libexec/hirsel/pack_host', assembly)
    case.assertCountEqual(assembly.strip('[]').split(', ')[6::2], helpers)
    case.assertTrue(all(f'//tools/buck2:{profile}#' in key for key in actions))
    for stage in ('products', 'images'):
        depth = 1 if stage == 'products' else 2
        deps = case.actions(profile, f'deps("//:{prefix}-{stage}", {depth})')
        case.assertTrue(any(f'toolchains//:hirsel-native (root//tools/buck2:{profile}#' in k for k in deps))
        product, = [v['cmd'] for v in deps.values() if v.get('category') == 'place_test_install']
        compiler = 'toolchain/libexec/hirsel/hirsel-fault-laws' if prefix == 'place-fault' else 'hirsel-native'
        case.assertIn('/hirsel-native/' + compiler, product)
        case.assertFalse(any('toolchain-helpers' in k or 'pack-host' in k for k in deps))
        if stage == 'products':
            runtime = 'runtime-fault-pic' if prefix == 'place-fault' else 'runtime-pic'
            case.assertTrue(any(f'//:{runtime} ' in k for k in deps))
            case.assertTrue(any('native-toolchain:kit ' in k for k in deps))
        else:
            case.assertTrue(any('place-starter-packages ' in k for k in deps))
            image, = [v['cmd'] for v in deps.values() if v.get('category') == 'place_images']
            case.assertEqual([Path(arg).name for arg in image.strip('[]').split(', ')[9:]],
                             ['annexes', 'bodies', 'groups'])


def assembly_cases(command, work):
    """Run the actual assembly script, replacing only the artifact paths."""
    shell, flag, script, arg0, _, _, *inputs = command.strip('[]').split(', ')
    root = Path(work)
    images = root / 'images'
    images.mkdir()
    (images / 'proof').write_text('registered')
    helpers = inputs[::2]
    for name in helpers:
        (root / name).write_text(name)
        (root / name).chmod(0o755)
    for missing in [None, *helpers]:
        dest = root / f'install-{missing}'
        args = [arg for name in helpers for arg in (name, root / ('absent' if name == missing else name))]
        result = subprocess.run([shell, flag, script, arg0, images, dest, *args], capture_output=True, text=True)
        yield missing, result, dest, helpers
