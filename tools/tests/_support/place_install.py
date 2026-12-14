"""Buck graph probes and executable fixtures for the Place installation tests."""
from pathlib import Path
import subprocess


def target_hashes(root, targets, *modified):
    args = [root / '.buck2/bin/buck2', 'targets', '--show-target-hash',
            '--target-hash-file-mode', 'paths_only', '--target-hash-recursive', 'true',
            *['//:' + name for name in sorted(targets)]]
    if modified:
        args.extend(['--target-hash-modified-paths', *modified])
    rows = subprocess.check_output(args, cwd=root, text=True).splitlines()
    return {label.removeprefix('root//:'): digest for label, digest in map(str.split, rows)}


def assert_inputs(case, profile, name, prefix, helpers):
    actions = case.actions(profile, f'deps("//:{name}", 1)')
    case.assertCountEqual([row['category'] for row in actions.values() if 'category' in row],
                          ['place_assemble', 'place_images', 'rustc'] + ['toolchain_helper'] * (len(helpers) - 1))
    assembly, = [v['cmd'] for v in actions.values() if v.get('category') == 'place_assemble']
    case.assertIn(f'__{prefix}-images__', assembly)
    case.assertIn('__hirsel-cli-bin-hirsel-pack-host__', assembly)
    case.assertCountEqual(assembly.strip('[]').split(', ')[6::2], helpers)
    case.assertTrue(all(f'//tools/buck2:{profile}#' in key for key in actions))
    for stage in ('products', 'images'):
        deps = case.actions(profile, f'deps("//:{prefix}-{stage}", 1)')
        compiler = 'checked-fault-laws' if prefix == 'place-fault' else profile
        case.assertTrue(any(f'hirsel-cli-bin-hirsel (root//tools/buck2:{compiler}#' in k for k in deps))
        case.assertFalse(any('toolchain-helpers' in k or 'pack-host' in k for k in deps))
        if stage == 'products':
            runtime = 'fault-' if prefix == 'place-fault' else ''
            case.assertTrue(any(f'core-driver-{runtime}runtime-pic ' in k for k in deps))
            case.assertTrue(any('native-toolchain:kit ' in k for k in deps))
        else:
            case.assertTrue(any('place-starter-packages ' in k for k in deps))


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
