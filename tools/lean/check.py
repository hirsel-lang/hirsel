#!/usr/bin/env python3
"""Run the opt-in Lean extraction, proof, sensitivity and differential checks."""

import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / 'core/tools')]
from contract_exec import program_inputs  # noqa: E402
from tools.lib.verdict import Verdict, file_hash, key  # noqa: E402

TARGETS = {
    'Triggers': (
        'runner@1/triggers', 'core/programs/runner/triggers.hirsel',
        ('stored', 'copy_bytes', 'allow', 'listed', 'next_index_for_version',
         'allocate_id', 'write_at', 'write',
         'revision_mismatch', 'read_owned_with_key_on', 'read_owned_with_key', 'read_with_key',
         'parked', 'running', 'current_attempt', 'current_with_key',
         'fenced_grant', 'fence_on', 'fence', 'start', 'hold', 'release', 'mark_cancel', 'is_obligation',
         'consume_key', 'consume_row', 'finish_row', 'finish',
         'finish_cancel', 'alarm_owner', 'finish_transact'),
        'TriggersProofs',
        (('int.checked_add(row.attempt, 1u64)', 'int.checked_add(row.attempt, 2u64)'),),
    ),
    'OMap': (
        'std@1/omap', 'core/std/omap.hirsel',
        ('new', 'snapshot', 'len', 'root', 'from_root', 'node_id', 'node_level',
         'node_count', 'node_len'),
        'OMapProofs',
        (('OMap(head: root(m))', 'OMap(head: None)'),),
    ),
    'Register': (
        'store@1/history', 'core/programs/store/history-register.hirsel',
        ('history_claim_same',),
        'RegisterProofs',
        (('Some(_) => base_len + ORIGIN_FRAME_BYTES,', 'Some(_) => base_len,'),
         ('for i in 0u64 .. 65 {\n            if old_origin[i]',
          'for i in 1u64 .. 65 {\n            if old_origin[i]')),
    ),
    'LiveHead': (
        'store@1/maintenance', 'core/programs/store/maintenance-projector.hirsel',
        ('live_head_selected',),
        'LiveHeadProofs',
        (('capture.store_lo == head.store_lo\n        && capture.open == head.open',
          'capture.store_lo == head.store_lo'),
         ('captured.keyed2 == held.keyed2\n        && captured.keyed3 == held.keyed3',
          'captured.keyed2 == held.keyed2')),
    ),
}
REGISTER_MODULE = 'fleet_kernel@1/register_model'
REGISTER_PROBE = f'{REGISTER_MODULE}/reg_step'
REGISTER_FUNCTIONS = ('initial_state', 'cas_matches', 'settle_winner', 'writer_node', 'reg_step')
REGISTER_ACTIONS = 'bc5dc75c729bd4c481b29b7b9c061d7a3cb987c6c85ba0ac33ad6d657b311cf5'


def run(*args, directory, timeout=300, stdin=None, check=True, lean_path=None):
    env = {name: value for name, value in os.environ.items()
           if not name.startswith(('LEAN_', 'LAKE_')) and name != 'ELAN_TOOLCHAIN'}
    if lean_path:
        env['LEAN_PATH'] = os.pathsep.join(map(str, lean_path))
        env['LEAN_NUM_THREADS'] = '4'
    result = subprocess.run(args, cwd=directory, env=dict(env, TMPDIR=str(directory)),
                            input=stdin, text=True, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, timeout=timeout)
    if check and result.returncode:
        raise RuntimeError(result.stdout or f'{args[0]} exited {result.returncode}')
    return result


def manifest(path, inputs):
    path.write_text(json.dumps(inputs))
    return path


def add_source(inputs, package, module, file):
    row = next(p for p in inputs['packages'] if p['package']['name'] == package)
    row['sources'].append(dict(file=str(file), modules=[module], signatures=False))


def extract(hirsel, inputs, target, output, directory, action='extract'):
    module, _, functions, *_ = TARGETS[target]
    return run(hirsel, 'lean', action, module, '--inputs', inputs,
               '-o', output, '--', *functions, directory=directory).stdout


def check_axioms(output):
    forbidden = re.compile(r'\b(sorry|admit|native_decide|partial|unsafe|implemented_by|extern)\b')
    proofs = [p for p in HERE.glob('*.lean') if p.stem.endswith('Proofs')]
    for source in proofs:
        code = re.sub(r'(?s)/-.*?-/', '', source.read_text())
        code = re.sub(r'--[^\n]*', '', code)
        if forbidden.search(code):
            raise RuntimeError(f'{source.name} uses a forbidden proof or execution primitive')
    for line in output.splitlines():
        if "declaration uses 'sorry'" in line:
            raise RuntimeError(line)
    # Statements.lean throws on any axiom outside the three standard ones.
    audits = re.findall(r'axiom audit: \d+ theorems depend on axioms: \[([^\]]*)\]', output)
    if len(audits) != 1:
        raise RuntimeError('no axiom audit in the Lean build output')
    print(f'axiom audit: [{audits[0]}]')
    return audits[0].split(', ') if audits[0] else []


def write_if_changed(dst, data):
    if not dst.exists() or dst.read_bytes() != data:
        dst.write_bytes(data)


def verify_extractions(hirsel, inputs, fleet, work, project, lake):
    register = check_fleet_register(hirsel, fleet, work, project, lake)
    plain = manifest(work / 'plain.json', inputs)
    produced = {register.name}
    for target in TARGETS:
        name = f'{target}.lean'
        produced.add(name)
        first = work / f'{target}-a.lean'
        second = work / f'{target}-b.lean'
        log = extract(hirsel, plain, target, first, work)
        repeated = extract(hirsel, plain, target, second, work)
        first_bytes = first.read_bytes()
        if first_bytes != second.read_bytes() or log != repeated:
            raise RuntimeError(f'{target} extraction changed between runs')
        write_if_changed(project / 'Generated' / name, first_bytes)
        total = next(line for line in log.splitlines() if line.startswith('TOTAL '))
        print(f'{target} {total}', flush=True)

    for stale in (project / 'Generated').glob('*.lean'):
        if stale.name not in produced:
            stale.unlink()

    probe = copy.deepcopy(inputs)
    add_source(probe, 'runner', 'triggers', HERE / 'diff/probe.hirsel')
    probe_path = manifest(work / 'probe.json', probe)
    refused = (
        ('probe_cancel', 'runtime operation CheckCancel'),
        ('probe_spawn', 'runtime operation Spawn'),
        ('next_pending', 'indirect call'),
        ('first', 'drops store@1/store/Reader (Resource'),
        # Every refusal, not just the first: settle's state type and its store call.
        ('settle', 'no Lean type for `store.StagedMigration`',
         'calls store@1/store/stage_rewrite, which is neither extracted nor bound'),
    )
    accepted = [
        f'{module}/{name}'
        for module, _, functions, *_ in TARGETS.values()
        for name in functions
    ]
    probe_paths = [f'runner@1/triggers/{name}' for name, *_ in refused] + accepted
    raw = run(hirsel, 'lean', 'probe', '--inputs', probe_path, '--', *probe_paths, directory=work).stdout
    probed = {}
    current = None
    for line in raw.splitlines(keepends=True):
        if not line.startswith('  '):
            current = line.split(': ', 1)[0]
            probed[current] = line
        elif current is not None:
            probed[current] += line
    if set(probed) != set(probe_paths):
        raise RuntimeError(f'probe output mismatch: got {sorted(probed)}, expected {sorted(probe_paths)}')

    for name, *reasons in refused:
        outcome = probed[f'runner@1/triggers/{name}']
        for reason in reasons:
            if reason not in outcome:
                raise RuntimeError(f'probe missed a refusal ({reason}): {outcome}')
    # A function extract accepts, the probe accepts.
    for path in accepted:
        outcome = probed[path]
        if not outcome.startswith(f'{path}: 0 refusals'):
            raise RuntimeError(f'probe refuses what extract accepts: {outcome}')
    print('KC1 PASS', flush=True)


def verify_fleet_probes(hirsel, work, inputs):
    source = (ROOT / 'core/programs/fleet_kernel/register_model.hirsel').read_text()
    proof = (HERE / 'FleetRegisterProofs.lean').read_text()
    guards = (source[:source.index('pub type RegHead')] +
              source[source.index('const MAX_IN_FLIGHT'):source.index('fn cas_matches')] +
              source[source.index('pub fn reg_actions'):source.index('pub fn reg_step')] +
              proof[proof.index('inductive Enabled'):proof.index('def Won')])
    if hashlib.sha256(guards.encode()).hexdigest() != REGISTER_ACTIONS:
        raise RuntimeError('action guards changed: reconcile reg_actions and Enabled before updating REGISTER_ACTIONS')
    fleet = manifest(work / 'fleet.json', inputs)
    result = run(hirsel, 'lean', 'probe', '--inputs', fleet, '--', REGISTER_PROBE, directory=work)
    if result.stdout != f'{REGISTER_PROBE}: 0 refusals\n':
        raise RuntimeError(result.stdout.strip() or f'{REGISTER_PROBE}: missing probe result')
    print(result.stdout.strip(), flush=True)


def check_fleet_register(hirsel, inputs, work, project, lake):
    register = project / 'Generated/FleetRegister.lean'
    log = run(hirsel, 'lean', 'extract', REGISTER_MODULE, '--inputs',
              manifest(work / 'fleet.json', inputs),
              '-o', register, '--', *REGISTER_FUNCTIONS, directory=work).stdout
    total = next(line for line in log.splitlines() if line.startswith('TOTAL '))
    print(f'FleetRegister {total}', flush=True)
    run(lake, 'build', 'Generated.FleetRegister', directory=project, timeout=600)
    print('FleetRegister Lean compilation passed', flush=True)
    return register


def check_refinement(lake, project, veil):
    host = (ROOT / 'proofs/gate/check/host.hirsel').read_text()
    pin = re.search(r'^pub const VEIL_REV: String = "([0-9a-f]{40})"$', host, re.M)
    if not pin or not veil.is_dir():
        raise RuntimeError('set --veil or VEIL_DIR to the Veil checkout pinned in proofs/gate/check/host.hirsel')

    def check_pin(directory, rev):
        if (run('git', 'rev-parse', 'HEAD', directory=directory).stdout.strip() != rev or
                run('git', 'status', '--porcelain', directory=directory).stdout):
            raise RuntimeError(f'expected a clean checkout of {directory} at {rev}')

    check_pin(veil, pin[1])
    if (veil / 'lean-toolchain').read_text().strip() != (project / 'lean-toolchain').read_text().strip():
        raise RuntimeError('Veil and tools/lean must use the same Lean toolchain')
    run(lake, 'build', 'FleetRegisterProofs', directory=project, timeout=600)
    for name in ('FleetMoveVeil', 'FleetFencing', 'FleetRefinement'):
        shutil.copyfile(ROOT / 'proofs/fleet' / f'{name}.lean', project / f'{name}.lean')
    paths = [project / '.lake/build/lib/lean', project]
    run(lake, '--no-cache', '--wfail', 'lean', project / 'FleetMoveVeil.lean', '--',
        '-R', project, '-o', project / 'FleetMoveVeil.olean', directory=veil, timeout=None, lean_path=paths)
    manifest = json.loads((veil / 'lake-manifest.json').read_text())
    for package in manifest['packages']:
        if package['type'] != 'git':
            raise RuntimeError('Veil dependencies must be pinned git checkouts')
        check_pin(veil / manifest['packagesDir'] / package['name'], package['rev'])
    for name in ('FleetFencing', 'FleetRefinement', 'FleetStatements'):
        result = run(lake, 'env', 'lean', '-R', project, '-o', project / f'{name}.olean',
                     project / f'{name}.lean', directory=veil, timeout=None, lean_path=paths)
    if ('Fleet register statements and axioms checked' not in result.stdout or
            any(f"'FleetRegister.{name}' depends on axioms:" not in result.stdout
                for name in ('reg_step_refines', 'register_fenced'))):
        raise RuntimeError('missing Fleet register statement audit')
    print(result.stdout.strip(), flush=True)


def lean_project(work, sources):
    project = work / 'proofs'
    (project / 'Generated').mkdir(parents=True)
    for source in sources:
        shutil.copyfile(source, project / source.name)
    return project


def sensitivity(hirsel, inputs, work, project, lake):
    for target, (_, source, _, theorem_file, edits) in TARGETS.items():
        for before, after in edits:
            check_break(hirsel, inputs, work, project, lake, target, source, theorem_file, before, after)
    print('KC3 PASS', flush=True)


def check_break(hirsel, inputs, work, project, lake, target, source, theorem_file, before, after):
    original = ROOT / source
    contents = original.read_text()
    if contents.count(before) != 1:
        raise RuntimeError(f'{source}: expected one location for the sensitivity edit')
    scratch = work / f'{target}.hirsel'
    scratch.write_text(contents.replace(before, after))
    seeded = copy.deepcopy(inputs)
    matches = [s for p in seeded['packages'] for s in p['sources']
               if Path(s['file']) == original]
    if len(matches) != 1:
        raise RuntimeError(f'{source}: expected one entry in the manifest')
    matches[0]['file'] = str(scratch)
    seeded_path = manifest(work / f'{target}.json', seeded)
    generated = project / 'Generated' / f'{target}.lean'
    faithful = generated.read_bytes()
    try:
        extract(hirsel, seeded_path, target, generated, work)
        status = extract(hirsel, manifest(work / 'plain.json', inputs), target, generated,
                         work, action='status')
        if not status.endswith('stale\n'):
            raise RuntimeError(f'{target} did not report advisory stale status')
        red = run(lake, 'build', theorem_file, directory=project, timeout=600, check=False)
        if red.returncode != 1 or not re.search(rf'^error: .*{theorem_file}\.lean:', red.stdout, re.M):
            raise RuntimeError(f'{target}: expected Lean proof rejection\n{red.stdout}')
        reason = next(line for line in red.stdout.splitlines()
                      if line.startswith('error: ') and f'{theorem_file}.lean:' in line)
        print(f'{target} scratch break {after.splitlines()[0]!r} rejected. {reason}', flush=True)
    finally:
        generated.write_bytes(faithful)


def register_expected():
    register = []
    for size in (112, 120, 257):
        register.extend(['true'] + ['false'] * size + ['false'])
        register.extend(['false', 'true'] + ['false'] * (size + 65) + ['false'])
    return register


def differential(hirsel, runtime, inputs, work, project):
    traces = copy.deepcopy(inputs)
    for package, module, file in (
        ('runner', 'triggers', 'diff_traces.hirsel'),
        ('store', 'history', 'register.hirsel'),
        ('runner', 'lean_diff', 'omap.hirsel'),
    ):
        add_source(traces, package, module, HERE / 'diff' / file)
    path = manifest(work / 'diff.json', traces)
    entries = (
        # Runner's key signing links only into a configured launch, which `build.workers` selects.
        ('runner@1/triggers/diff_main',
         ('--grant', 'Stdout', '--grant', 'Tasks', '--set', 'build.workers=1')),
        ('runner@1/lean_diff/lean_diff_omap', ('--grant', 'Stdout')),
        ('store@1/history/lean_diff_register', ('--grant', 'Stdout')),
    )
    outputs = []
    errors = []
    for idx, (entry, options) in enumerate(entries):
        exe = work / f'diff_{idx}'
        cmd = [hirsel, 'build', '--inputs', path, '--entry', entry, '--runtime', runtime,
               '--store', work / 'diff-store', *options, '-o', exe]
        built = run(*cmd, directory=work, check=False)
        if built.returncode:
            errors.append(f'{entry}: build failed: {built.stdout.strip()}')
            outputs.append('')
            continue
        ran = run(exe, directory=work, check=False)
        if ran.returncode:
            errors.append(f'{entry}: exited {ran.returncode}: {ran.stdout.strip()}')
            outputs.append('')
        elif not ran.stdout:
            errors.append(f'{entry}: missing native stdout')
            outputs.append('')
        else:
            outputs.append(ran.stdout)
    bins = project / '.lake/build/bin'
    if outputs[0]:
        trigger_text = outputs[0]
        seeds = re.findall(r'^trace (.*)$', trigger_text, re.M)
        if seeds != [str(seed) for seed in range(1, 241)]:
            errors.append('expected trigger traces 1 through 240 in order')
        else:
            reference = work / 'triggers.txt'
            reference.write_text(trigger_text)
            result = run(bins / 'diffrunner', reference, directory=work, check=False)
            if result.returncode:
                errors.append(result.stdout.strip())
            else:
                print(result.stdout.strip(), flush=True)
    register = register_expected()
    for which, report, size in zip(('omap', 'register'), outputs[1:], (65, len(register))):
        if not report:
            continue
        generated = run(bins / 'diffprojections', which, directory=work).stdout
        if len(report.splitlines()) != size or report != generated:
            errors.append(f'{which}: generated observations disagree with native Hirsel')
        elif which == 'register' and report.splitlines() != register:
            errors.append('register: expected only the exact observations at each length to match')
        else:
            print(f'{which} {size} observations agree', flush=True)
    for error in errors:
        print(error, flush=True)
    print('KC4 FAIL' if errors else 'KC4 PASS', flush=True)
    return not errors


def verification_key(hirsel, runtime, inputs, versions, sources):
    corpora = []
    for data in inputs:
        corpus = copy.deepcopy(data)
        for package in corpus['packages']:
            for source in package['sources']:
                source['file'] = file_hash(source['file'])
        corpora.append(corpus)
    files = [*sources, *sorted((HERE / 'diff').glob('*.hirsel')), HERE / 'check.py']
    return key('hirsel.verify.lean-extract-check.v1', versions, file_hash(hirsel), file_hash(runtime),
               corpora, [(str(path.relative_to(HERE)), file_hash(path)) for path in files])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--hirsel', type=lambda x: Path(x).resolve(), required=True)
    parser.add_argument('--runtime', type=lambda x: Path(x).resolve())
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--probe-fleet', action='store_true',
                      help='Require the Fleet register reducer to probe with zero refusals without running Lean.')
    mode.add_argument('--check-fleet', action='store_true',
                      help='Extract the register reducer and prove Fleet fencing through Veil.')
    parser.add_argument('--veil', type=Path, default=Path(os.environ.get('VEIL_DIR', ROOT / '.formal/veil')))
    parser.add_argument('--scratch', type=Path, default=Path.home() / '.cache/hirsel/lean')
    args = parser.parse_args()
    if not (args.probe_fleet or args.check_fleet) and args.runtime is None:
        parser.error('--runtime is required for the proof checks')
    scratch = args.scratch.resolve()
    if scratch.is_relative_to(ROOT):
        parser.error('Lean scratch must be outside the repository')
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch) as directory:
        verify(parser, args, Path(directory))


def verify(parser, args, scratch):
    fleet = program_inputs(ROOT, args.hirsel, 'fleet_kernel', scratch)
    if args.probe_fleet or args.check_fleet:
        # The reducer uses the kit's embedded std. No std definitions are extraction targets here.
        std = next(p for p in fleet['packages'] if p['package']['name'] == 'std')
        std['sources'] = []
    verify_fleet_probes(args.hirsel, scratch, fleet)
    if args.probe_fleet:
        return
    lake, lean = shutil.which('lake'), shutil.which('lean')
    if not lake or not lean:
        parser.error('install Lean and Lake for the version in tools/lean/lean-toolchain')
    sources = [*sorted(HERE.glob('*.lean')), HERE / 'lean-toolchain', HERE / 'lakefile.toml']
    if (HERE / 'lake-manifest.json').is_file():
        sources.append(HERE / 'lake-manifest.json')
    if args.check_fleet:
        with tempfile.TemporaryDirectory(dir=scratch) as directory:
            work = Path(directory)
            project = lean_project(work, sources)
            check_fleet_register(args.hirsel, fleet, work, project, lake)
            check_refinement(lake, project, args.veil.resolve())
        return
    versions = [run(tool, '--version', directory=HERE).stdout for tool in (lean, lake, shutil.which('elan')) if tool]
    inputs = program_inputs(ROOT, args.hirsel, 'runner', scratch)
    digest = verification_key(args.hirsel, args.runtime, (inputs, fleet), versions, sources)
    verdict = Verdict(args.hirsel, 'tool:lean-v1', digest)
    outcome = verdict.get()
    if isinstance(outcome, dict) and 'Proved' in outcome:
        print('KC1–KC4 PASS (cached Lean verification verdict)', flush=True)
        return

    started = time.monotonic()
    with tempfile.TemporaryDirectory(dir=scratch) as directory:
        work = Path(directory)
        # A miss needs a fresh axiom audit, not Lake's replay of old build artifacts.
        project = lean_project(work, sources)
        verify_extractions(args.hirsel, inputs, fleet, work, project, lake)
        proofs = run(lake, 'build', directory=project, timeout=600)
        axioms = check_axioms(proofs.stdout)
        print('KC2 PASS', flush=True)
        sensitivity(args.hirsel, inputs, work, project, lake)
        if not differential(args.hirsel, args.runtime, inputs, work, project):
            raise SystemExit(1)
    verdict.put({'Proved': {'axioms': axioms}}, started)


if __name__ == '__main__':
    main()
