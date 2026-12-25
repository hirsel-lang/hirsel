#!/usr/bin/env python3
"""Prepare seeded laws for a campaign of `hirsel test --sim` commands.

Preparation runs every law at seed 0 and writes manifest.json, which names each law's
command. tools/sim-campaign runs those commands at fresh seeds. `--seed S` with one
`--law` runs that law at S alone, which replays a campaign's failing seed.
"""
import argparse
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import json
import os
import sys
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile

try:
    from tools.lib import hdata
except ModuleNotFoundError:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    from tools.lib import hdata
from pinned_workspace import stage as external_workspace

from contract_exec import lock_runner, runner_workspace

# The deliberate odd-seed failure; core/tools/vopr/groups.hirsel holds the nightly's copy of
# this oracle.
CANARY = 'local/stdtests@1/campaign_canary_laws/seed_residue'
CANARY_LAWS = {CANARY: ('campaign_canary_laws.hirsel', ('Env',))}


def expected_canary(row):
    seed = row["seed"]
    return (seed > 0 and row["status"] == seed % 2
            and row["stdout"] == ""
            and row["stderr"] == ("error: ()\n" if seed % 2 else "")
            and not any(key in row for key in ("same_build_nondeterminism", "timed_out")))


ROOT = Path(__file__).resolve().parents[2]
DEFAULT_SEEDS = 32
SEED_TIMEOUT_SECONDS = 300
# The packages outside core/programs whose laws take a campaign seed.
LIBRARY_PACKAGES = {
    'coretests': ROOT / 'core/core/tests',
    'stdtests': ROOT / 'core/std/tests',
    'std_internals': ROOT / 'core',
}
# The runner_calls laws the campaign adapts to the simulated network. Laws that need a
# native engine, a persistent Place or exact event counts stay with their own tests.
RUNNER_CALLS = (
    'serve_bounded_and_settled', 'duplicate_own_reply', 'release_digest', 'drain_answers_once', 'calls_two_streams',
    'calls_group_version', 'calls_joiners', 'calls_duplicate', 'anonymous_fresh', 'granted_copied', 'bind_granted',
    'calls_refusals', 'calls_session_charge', 'calls_store_refusal', 'calls_one_outcome_per_send', 'calls_deadline_held',
    'calls_held_head', 'calls_retired_head', 'calls_session_mismatch', 'subs_wired', 'query_as_caller',
    'publisher_never_blocks', 'repair_delivered',
)
WIDE_WINDOW_LAWS = {'runner@1/runner_calls/law_calls_session_charge'}
RUNNER_ARGUMENTS = {
    'Net': 'network',
    'Clock': 'time',
    'Tasks': 'tasks',
    'Random': 'provide.random(seed)',
    'runner.WireSockets': 'ProvidedSockets',
    'Telemetry': 'trace_sink',
}
# `hirsel test --sim` refuses these, so an adapter gives the law simulated ones.
HOST_GRANTS = {'Dir', 'Random'}
# These use their directory again after a simulated bucket has finished. A finished bucket ends
# every simulated server that is waiting for a call, and the directory's is one of them.
REOPENED_DISK_LAWS = {
    'store@1/store/bucket_test_m2_q5_matrix',
    'store@1/store/bucket_test_m2_retention_witness',
    'store@1/store/bucket_test_pack_cache',
    'store@1/store/bucket_test_m2_follower_overlap',
    'store@1/store/bucket_test_m2_follower_steps',
}
SIMULATED_DISK_BYTES = 64 << 20
# Runs from the root of the checkout whose law failed, on the native compiler its nightly stages.
REPLAY = 'python3 core/tools/sim_campaign.py --compiler "${HIRSEL_BIN:-$(tools/compiler-cycle native)}"'
# The failures of a run that decided nothing about its law.
NO_VERDICT = {'not_started', 'stopped', 'incomplete', 'unobserved', 'sim_capture'}
# A failed run too large to capture is still a failure, and this names it.
OWN_FAILURE = '; the test itself failed: '
# Coverage adds to a run's output, which can lose its observations or pass the output limit.
COVERAGE_FAILURES = {'unobserved', 'output_limit'}
SEEDED_TEST = re.compile(r'^@test\s+fn (\w+)\(([^)]*)\)', re.M)
SEED_OVERRIDES = {
    'runner@1/runner_calls/law_calls_refusals': 2,
    'runner@1/runner_calls/law_calls_session_charge': 2,
}
TRACE_FLOORS = {'store@1/store/bucket_test_m2_link_recovery': 2}
PROBE_MARKER = re.compile(r'^\s*// vopr probe(?: (rare))?\s*$')
PROBE_CALL = re.compile(r'^\s*let _ = std\.prop\.sometimes\(("(?:[^"\\]|\\.)+"),')


def source_probes(source, path, laws):
    probes = {}
    lines = source.splitlines()
    for index, line in enumerate(lines):
        if not line.lstrip().startswith('// vopr probe'):
            continue
        marker = PROBE_MARKER.fullmatch(line)
        call = PROBE_CALL.match(lines[index + 1]) if index + 1 < len(lines) else None
        if marker is None or call is None or len(laws) != 1:
            raise ValueError(f'{path}:{index + 1}: expected a probe marker before a literal sometimes call in a one-law source')
        label = json.loads(call[1])
        if label in probes:
            raise ValueError(f'{path}:{index + 1}: duplicate probe {label!r}')
        probes[label] = marker[1] == 'rare'
    return probes


def seeded_package_laws(directory, probes=None, manifest=None, compiler=None):
    manifest = manifest or hdata.package(directory, compiler)
    version = manifest['version'].split('.')[0]
    laws = {}
    for file, module in manifest.get('tests', {}).get('sources', {}).items():
        path = directory / file
        source = path.read_text()
        definitions = []
        for name, parameters in SEEDED_TEST.findall(source):
            if re.search(r'(^|,)\s*seed_grant\s*:\s*Env\s*(,|$)', parameters):
                definition = f'{manifest["name"]}@{version}/{module.replace(".", "/")}/{name}'
                laws[definition] = (file, tuple(pair.split(':')[1].strip()
                                                for pair in parameters.split(',') if pair.strip()))
                definitions.append(definition)
        if probes is not None and (declared := source_probes(source, path, definitions)):
            probes[definitions[0]] = declared
    return laws


def seeded_package_inventory(probes=None, external=None, compiler=None, replay_law=None):
    external = external or {}
    workspace = hdata.read(ROOT / 'core/programs/hirsel.hdata', 'pkg_v1.Workspace', compiler)
    directories = {member: ROOT / 'core/programs' / member for member in workspace['members']}
    directories |= LIBRARY_PACKAGES
    directories |= {member: source['directory'] for member, source in external.items()}
    inventory = {}
    for member, directory in directories.items():
        if laws := seeded_package_laws(directory, probes, external.get(member, {}).get('manifest'), compiler):
            inventory[member] = laws
    del inventory['stdtests'][CANARY]
    for law in REOPENED_DISK_LAWS - {replay_law}:
        del inventory['store'][law]
    return inventory


def runner_laws(compiler=None):
    directory = ROOT / 'core/programs/runner'
    manifest = hdata.package(directory, compiler)
    sources = manifest['sources'] | manifest['tests']['sources']
    if sources.get('runner_calls.hirsel') != 'runner_calls':
        raise ValueError('missing runner_calls.hirsel in the runner_calls module')
    source = '\n'.join((directory / path).read_text() for path, module in sources.items() if module == 'runner_calls')
    runner = {}
    for name in RUNNER_CALLS:
        law = f'runner@1/runner_calls/law_{name}'
        signature = re.search(rf'^pub fn law_{name}\(([^)]*)\)\s*->\s*bool(?:\s+waits)?\s*\{{', source, re.M)
        if signature is None:
            raise ValueError(f'{law}: missing Runner call signature')
        types = [pair.split(':')[1].strip() for pair in signature[1].split(',') if pair.strip()]
        if 'Net' in types:
            if unknown := set(types) - RUNNER_ARGUMENTS.keys():
                raise ValueError(f'{law}: unsupported campaign grants: {", ".join(sorted(unknown))}')
            runner[law] = types
    return runner


def selected_laws(probes=None, external=None, compiler=None, replay_law=None):
    return {'runner-adapters': runner_laws(compiler)} | seeded_package_inventory(
        probes, external, compiler, replay_law)


def simulation_support(queue_bytes=None):
    return f"""
type CampaignNetwork: send {{
    port: Served[NetOp],
    clock: Clock,
    window: u64,
    seed: u64,
    tasks: Tasks,
    network: Net
}}

fn campaign_clock(take input: std.sim.world.World) waits {{
    let mut world = take input
    std.sim.world.run(mut world)
}}

fn campaign_network(take input: CampaignNetwork) waits {{
    let CampaignNetwork(port: take port, clock: time, window: window, seed, tasks, network) = take input
    let config = std.sim.net.Config(queue_bytes: {queue_bytes or 'window'}, fragment_bytes: window, latency_ns: 0)
    let mut plan = std.sim.world.plan(seed)
    let _ = std.sim.net.serve(tasks, network, std.sim.net.new(config), mut plan, time, take port)
}}

fn start_seeded_simulation(tasks: Tasks, window: u64, seed: u64) -> (Net, Clock, Task[()], Task[()]) {{
    let (world, time) = std.sim.world.new(seed, 0, 0)
    let (network, port) = provide.net(bytes 65536)
    let driver = task.spawn(tasks, bytes 65536, take world, campaign_clock)
    let server = task.spawn(tasks, bytes 4194304,
        CampaignNetwork(port: take port, clock: time, window: window, seed, tasks, network), campaign_network)
    (network, time, take server, take driver)
}}
"""


def simulated_grants(source, name):
    """Rename a law that takes host grants and add one of its name that serves them from its seed."""
    signature = re.search(rf'^@test\s+fn {name}\(([^)]*)\)\s*->\s*(.+?) waits \{{', source, re.M | re.S)
    if signature is None:
        raise ValueError(f'{name}: missing seeded law signature')
    parameters = [tuple(part.strip() for part in pair.split(':', 1))
                  for pair in signature[1].split(',') if pair.strip()]
    kept = {ty: argument for argument, ty in parameters if ty not in HOST_GRANTS}
    disk = any(ty == 'Dir' for _, ty in parameters)
    if disk:
        kept = {'Tasks': 'campaign_tasks', 'Clock': 'campaign_clock'} | kept
    simulated = {'Dir': 'campaign_dir', 'Random': 'provide.random(campaign_seed)'}
    call = f"campaign_host_{name}({', '.join(simulated.get(ty, argument) for argument, ty in parameters)})"
    body = [f"let campaign_seed = option.unwrap(std.sim.world.test_seed({kept['Env']}))"]
    if disk:
        body += [f"let (campaign_dir, campaign_disk) = std.sim.fs.mount({kept['Tasks']}, {kept['Clock']}, "
                 f"std.sim.fs.new(), 1048576, bytes {SIMULATED_DISK_BYTES})",
                 f'let campaign_verdict = {call}',
                 'let _ = result.unwrap(task.join(take campaign_disk))',
                 'take campaign_verdict']
    else:
        body.append(call)
    start, end = signature.span()
    renamed = signature[0].replace(f'@test\nfn {name}(', f'fn campaign_host_{name}(')
    parameters = ', '.join(f'{argument}: {ty}' for ty, argument in kept.items())
    return (source[:start] + renamed + source[end:]
            + f'\n@test\nfn {name}({parameters}) -> {signature[2]} waits {{\n'
            + ''.join(f'    {line}\n' for line in body) + '}\n')


def adapter(test, call, window, parameters):
    signature = ', '.join(('tasks: Tasks', 'seed_grant: Env', *parameters))
    return f"""
@test
fn {test}({signature}) -> Result[(), ()] waits {{
    let seed = option.unwrap(std.sim.world.test_seed(seed_grant))
    let (network, time, server, driver) = start_seeded_simulation(tasks, {window}, seed)
    let verdict = {call}
    result.unwrap(task.join(take server))
    result.unwrap(task.join(take driver))
    if verdict {{ Ok(()) }} else {{ Error(()) }}
}}
"""


def root_limits(package, compiler):
    tests = hdata.package(ROOT / 'core/programs' / package, compiler)['tests']
    limits = {name: hdata.option(run['root_limit']) for name, run in tests['runs']}
    return lambda law: int(limits.get(law) or hdata.option(tests['root_limit']))


def runner_package(compiler, group, work, queue_bytes):
    runner = runner_workspace(ROOT, compiler, work)
    path = runner / 'runner_calls.hirsel'
    source = path.read_text() + simulation_support(queue_bytes)
    entries = {}
    for law, types in group.items():
        name = law.rsplit('/', 1)[-1]
        call = f'{name}({", ".join(RUNNER_ARGUMENTS[ty] for ty in types)})'
        test = f'campaign_{name}'
        window = 8192 if law in WIDE_WINDOW_LAWS else 8
        parameters = ('trace_sink: Telemetry',) if 'Telemetry' in types else ()
        source += adapter(test, call, window, parameters)
        entries[law] = f'runner@1/runner_calls/{test}'
    path.write_text(source)
    return [str(runner.relative_to(work)), *lock_runner(ROOT, compiler, runner)], entries


def seed_row(test):
    status = 0 if test['passed'] else test.get('status') or 1
    failure = test.get('failure') or {}
    row = {'seed': test['seed'], 'status': status, 'stdout': test.get('stdout') or '',
           'stderr': test.get('stderr') or '', 'witnesses': None}
    if test.get('timed_out'):
        row.update(status=124, timed_out=True)
    if status and not row['stderr'].strip():
        _, _, own = (failure.get('detail') or '').partition(OWN_FAILURE)
        own = own or f"{failure.get('kind')}: {failure.get('detail')}"
        row['stderr'] = f"{own} at {failure.get('site')}\n"
    if failure.get('kind') == 'nondeterministic':
        row['same_build_nondeterminism'] = True
    if token := (test.get('sim') or {}).get('token'):
        row['digest'] = token.split(':')[1]
    observed = test.get('laws')
    if observed is not None:
        row['witnesses'] = witnesses = {}
        for law in observed:
            if law['callee'] == 'sometimes':
                witnesses.update(law['witnessed'])
        coverage = [{'site': law['site'], 'label': label, 'hits': hits, 'cases': law['numbers'][0]}
                    for law in observed if law['callee'] == 'check_coverage'
                    for label, hits in witnesses.items() if hits <= law['numbers'][0]]
        if coverage:
            row['case_coverage'] = coverage
    return row


def side_by_side(jobs, function, *commands):
    """Map function(threads, ...) over the commands in order, several at once within `jobs`: a
    command compiles its laws again, and one with few laws leaves threads idle."""
    workers = max(1, jobs // 2)
    with ThreadPoolExecutor(workers) as pool:
        yield from pool.map(lambda *command: function(jobs // workers, *command), *commands)


def run_seeds(command, threads, definitions, first, count, report, coverage=None):
    """Run each definition at `count` seeds from `first`, all in one command, and each alone if that
    command reports nothing. A law that coverage left without a verdict runs again without it.
    Return the rows of the seeds that ran by (definition, seed), and for
    each definition with a seed that did not, the reason."""
    argv = [*command, '-j', str(threads), '--seeds', str(count), '--seed-base', str(first),
            # A profile outside the working directory is refused.
            *(['--coverage-out', coverage] if coverage else []),
            *(argument for definition in definitions for argument in ('--exact', definition))]
    errors = report.with_suffix('.stderr')
    with report.open('w') as output, errors.open('w') as stderr:
        ran = subprocess.run(argv, cwd=report.parent, stdin=subprocess.DEVNULL, stdout=output, stderr=stderr)
    document = {}
    try:
        document = json.loads(report.read_text())
        tests = document['result']['tests']
    except (ValueError, KeyError, TypeError):
        if len(definitions) == 1:
            why = [diagnostic['message'] for diagnostic in document.get('diagnostics') or ()][:1]
            why = '\n'.join([*why, errors.read_text()[-2000:]]).strip() or 'no diagnostic'
            return {}, {definitions[0]: f'exited {ran.returncode} without results: {why}'}
        print(f'{report.stem}: exited {ran.returncode} without results; running each law alone',
              file=sys.stderr, flush=True)
        rows, missing = {}, {}
        for index, definition in enumerate(definitions):
            alone = run_seeds(command, threads, [definition], first, count,
                              report.with_name(f'{report.stem}-{index}.json'))
            rows |= alone[0]
            missing |= alone[1]
        return rows, missing
    rows, reasons, uncovered = {}, {}, {}
    for test in tests:
        failure = test.get('failure') or {}
        if coverage and failure.get('kind') in COVERAGE_FAILURES:
            uncovered[test['definition']] = True
        lost = failure.get('kind') in NO_VERDICT and OWN_FAILURE not in (failure.get('detail') or '')
        if test.get('source') != 'executed' or lost:
            reasons.setdefault(test['definition'], failure.get('detail') or failure.get('kind') or 'was not executed')
        else:
            rows[test['definition'], test['seed']] = seed_row(test)
    missing = {}
    for definition in definitions:
        absent = [seed for seed in range(first, first + count) if (definition, seed) not in rows]
        if absent:
            missing[definition] = (f"{len(absent)} of {count} seeds, the first {absent[0]}, gave no verdict: "
                                   f"{reasons.get(definition, 'not reported')}")
    if uncovered:
        print(f'{report.stem}: running again without coverage: {", ".join(uncovered)}', file=sys.stderr, flush=True)
        again, lost = run_seeds(command, threads, list(uncovered), first, count,
                                report.with_name(f'{report.stem}-uncovered.json'))
        rows = {key: row for key, row in rows.items() if key[0] not in uncovered} | again
        missing = {law: reason for law, reason in missing.items() if law not in uncovered} | lost
    return rows, missing


def limited_run(manifest, law, root_limit):
    """The package manifest with the law's test run limited to root_limit."""
    run = f'({json.dumps(law)}, TestRun(root_limit: Some({root_limit})))'
    declared = rf'(\(\s*{re.escape(json.dumps(law))},\s*TestRun\(\s*root_limit: Some\()\d+\)'
    manifest, count = re.subn(declared, rf'\g<1>{root_limit})', manifest)
    if not count:
        manifest, count = re.subn(r'(?m)^( *)runs: \[', rf'\g<0>\n\1    {run},', manifest)
    if count != 1:
        raise ValueError(f'{law}: no place for its root limit')
    return manifest


def program_package(compiler, work, kind, group):
    """The program's directory, or a staged copy when a selected law needs simulated grants."""
    adapted = {law: file for law, (file, types) in group.items() if HOST_GRANTS & set(types)}
    if not adapted:
        return ROOT / 'core/programs' / kind
    programs = work / 'programs'
    if not programs.exists():
        shutil.copytree(ROOT / 'core/programs', programs,
                        ignore=shutil.ignore_patterns('hirsel.lock', 'node_modules', 'target'))
    limit = root_limits(kind, compiler)
    manifest = programs / kind / 'hirsel.hdata'
    text = manifest.read_text()
    for law, file in adapted.items():
        path = programs / kind / file
        path.write_text(simulated_grants(path.read_text(), law.rsplit('/', 1)[1]))
        if 'Dir' in group[law][1]:
            text = limited_run(text, law, limit(law) + SIMULATED_DISK_BYTES + (4 << 20))
    manifest.write_text(text)
    return programs / kind


def plan(compiler, kind, group, seeds, source=None):
    """Split a kind's laws into the commands that can run them: a seed count, a root limit and a
    network queue hold for a whole command. Coverage needs one launch policy per command."""
    commands = defaultdict(dict)
    if kind == 'runner-adapters':
        limit = root_limits('runner', compiler)
    else:
        directory = LIBRARY_PACKAGES.get(kind) or ROOT / 'core/programs' / kind
        runs = {} if kind == 'canary' else dict(
            (source['manifest'] if source else hdata.package(directory, compiler))['tests'].get('runs') or ())
    for law, value in group.items():
        count = 2 if law == CANARY else seeds or SEED_OVERRIDES.get(law, DEFAULT_SEEDS)
        root_limit = queue = policy = None
        if kind == 'runner-adapters':
            root_limit = limit(law.replace('/law_', '/test_'))
            queue = 8192 if law == 'runner@1/runner_calls/law_repair_delivered' else None
        else:
            policy = json.dumps(runs.get(law)), 'Dir' in value[1]
        commands[count, root_limit, queue, policy][law] = value
    return commands


def grants(kind, group):
    if kind == 'runner-adapters':
        used = {'Env', 'Tasks'} | {ty for types in group.values() for ty in types if ty == 'Telemetry'}
    else:
        used = {ty for _, types in group.values() for ty in types} | {'Env'}
        if 'Dir' in used:
            used |= {'Tasks', 'Clock'}
        used -= HOST_GRANTS
    return [argument for grant in sorted(used) for argument in ('--grant', grant)]


def commands(compiler, work, kind, group, seeds, source=None):
    """Yield each command of a kind as (name, argv, {law: definition}, seed count)."""
    if kind != 'runner-adapters':
        package = (source['directory'] if source else ROOT / 'core/std/tests' if kind == 'canary' else
                   LIBRARY_PACKAGES.get(kind) or program_package(compiler, work, kind, group))
        options = ['--frozen'] if source else ['--package-store', str(ROOT / 'core/vendor')]
    planned = plan(compiler, kind, group, seeds, source)
    for index, ((count, root_limit, queue, _), members) in enumerate(planned.items()):
        name = kind if len(planned) == 1 else f'{kind}-{index}'
        definitions = {law: law for law in members}
        if kind == 'runner-adapters':
            scratch = work / name
            scratch.mkdir()
            (relative, *options), definitions = runner_package(compiler, members, scratch, queue)
            package = scratch / relative
        yield name, [
            str(compiler), 'test', str(package), *options, '--all', '--release', '--sim', '--json', '--laws',
            '--rerun', '--test-timeout', str(SEED_TIMEOUT_SECONDS), *grants(kind, members),
            *(['--set', f'tests.root_limit={root_limit}'] if root_limit else []),
        ], definitions, count


def stress(compiler, work, inventory, jobs, seeds):
    """Run a bounded PCT sweep with the same simulated disk and network adapters as nightly."""
    flags = ['--sim-strategy', 'pct3', '--sim-skew', 'bounded', '--sim-fail-on-starvation']
    failed = False
    for kind, group in inventory.items():
        for name, command, definitions, count in commands(compiler, work, kind, group, seeds):
            report = work / f'{name}.json'
            print(f'{name}: {len(definitions)} laws x {count} seeds, {shlex.join(flags)}', flush=True)
            rows, missing = run_seeds(command + flags, jobs, list(definitions.values()), 0, count, report)
            for definition, reason in missing.items():
                print(f'{definition}: {reason}', file=sys.stderr)
                failed = True
            for (definition, seed), row in rows.items():
                if row['status']:
                    print(f"{definition} seed {seed}: {row['stderr']}", file=sys.stderr)
                    failed = True
    return int(failed)


def prepare(compiler, work, inventory, jobs, seeds, build, results, probes, external, defer_probe_gate):
    """Run every law at seed 0; return the manifest entries of those that gave a verdict."""
    planned = []
    for kind, group in inventory.items():
        print(f'Preparing {len(group)} {kind} laws', flush=True)
        source = external.get(kind)
        planned += [(source, *command) for command in commands(compiler, work, kind, group, seeds, source)]

    def seed_zero(threads, planned):
        _, name, command, definitions, _ = planned
        reports = (results / 'prepared' if results else work / 'reports') / name
        reports.mkdir(parents=True)
        return run_seeds(command, threads, list(definitions.values()), 0, 1, reports / 'seed-0.json')

    laws = []
    for (source, name, command, definitions, count), (rows, missing) in zip(
            planned, side_by_side(jobs, seed_zero, planned), strict=True):
        for law, definition in definitions.items():
            if definition in missing:
                if results is None:
                    raise ValueError(f'{law}: {missing[definition]}')
                prepare_outcome(results, build, law, 'prepare_red', missing[definition], source)
                continue
            laws.append({'build': build, 'law': law, 'definition': definition, 'command': command, 'group': name,
                         'covered': True, 'seeds': count, 'seed_zero': rows[definition, 0],
                         'min_traces': min(count, TRACE_FLOORS.get(law, 0)),
                         'required_witnesses': list(probes.get(law, {})), 'defer_probe_gate': defer_probe_gate,
                         **({'source': identity(source)} if source else {})})
    return laws


def replay(compiler, work, inventory, law, seed, jobs, external):
    """Run one law at one seed and return its exit status."""
    kind = next(kind for kind, group in inventory.items() if law in group)
    ((_, command, definitions, _),) = commands(compiler, work, kind, {law: inventory[kind][law]}, None,
                                                  external.get(kind))
    rows, missing = run_seeds(command, jobs, list(definitions.values()), seed, 1, work / 'replay.json')
    for reason in missing.values():
        print(f'{law}: {reason}', file=sys.stderr)
        return 2
    ((_, row),) = rows.items()
    print(json.dumps({'law': law, **row}, indent=2))
    return row['status']


def identity(source):
    return {key: source[key] for key in ('package', 'revision', 'root')}


def prepare_outcome(results, build, law, kind, reason, source=None):
    print(f'{law}: {reason}', flush=True)
    with (results / 'prepare.jsonl').open('a') as stream:
        print(json.dumps({'build': build, 'law': law, 'kind': kind, 'reason': reason,
                          'status': int(kind == 'prepare_red'),
                          **({'source': identity(source)} if source else {})}), file=stream)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path)
    parser.add_argument('--work', type=Path)
    results_options = parser.add_mutually_exclusive_group()
    results_options.add_argument('--nightly-results', type=Path,
                                 help='retain reports and defer probe gates to the full nightly sweep')
    results_options.add_argument('--prepare-results', type=Path,
                                 help='retain reports and write a partial manifest on preparation failures')
    parser.add_argument('--jobs', type=int, default=4, choices=range(1, 5))
    results_options.add_argument('--stress', action='store_true',
                                 help='run the selected laws under PCT3 with bounded skew and starvation checks')
    parser.add_argument('--seed', type=int, help='run the one --law at this seed and print its result')
    parser.add_argument('--seeds', type=int, help='override the default seed count for every law')
    parser.add_argument('--law', action='append', help='prepare or list an exact law (repeatable)')
    parser.add_argument('--package', action='append',
                        help='prepare or list only this seeded package directory (repeatable)')
    parser.add_argument('--external-workspace', type=Path, metavar='PINSET',
                        help='take the members this pinset binds from their pinned source revisions')
    parser.add_argument('--list', action='store_true')
    args = parser.parse_args()
    if args.stress and (not args.law or not args.seeds or args.list or args.seed is not None or args.external_workspace):
        parser.error('--stress needs --law and --seeds, without --list, --seed or --external-workspace')
    if args.seed is not None:
        if args.list or not args.compiler or args.work or len(args.law or ()) != 1:
            parser.error('--seed needs --compiler and one --law, and no --work')
    if args.external_workspace and not args.compiler:
        parser.error('--external-workspace reads the pinned manifests with --compiler')
    if not args.list and args.seed is None and (not args.compiler or not args.work or (args.seeds is not None and args.seeds <= 0)):
        parser.error('preparation needs --compiler and --work, with a positive --seeds override')
    with tempfile.TemporaryDirectory(prefix='hirsel-vopr-list-') as listed:
        if args.list or args.seed is not None:
            work = Path(listed)
        else:
            work = args.work.resolve()
            work.mkdir()
        external = {}
        if args.external_workspace:
            external = external_workspace(args.external_workspace.resolve(strict=True),
                                          work / 'external' / args.external_workspace.name,
                                          args.compiler.resolve(), fetch=not args.list)
        return campaign(parser, args, work, external)


def campaign(parser, args, work, external):
    probes = {}
    replay_law = args.law[0] if args.seed is not None else None
    inventory = selected_laws(probes, external, args.compiler, replay_law)
    if args.package:
        packages = set(args.package)
        if unknown := packages - (inventory.keys() - {'runner-adapters'}):
            parser.error(f'unknown seeded package: {", ".join(sorted(unknown))}')
        if 'runner' in packages:
            packages.add('runner-adapters')
        inventory = {kind: laws for kind, laws in inventory.items() if kind in packages}
    if args.seed is not None:
        inventory['canary'] = CANARY_LAWS
    requested = set(args.law or ())
    available = {law for group in inventory.values() for law in group}
    if unknown := requested - available:
        parser.error(f'unknown simulation law: {", ".join(sorted(unknown))}')
    if args.list:
        names = [name for laws in inventory.values() for name in laws if not requested or name in requested]
        if args.nightly_results is not None:
            names.append(CANARY)
            (args.nightly_results / 'probe-declarations.json').write_text(
                json.dumps({name: probes[name] for name in names if name in probes}) + '\n')
        print('\n'.join(names))
        return
    if args.seed is not None:
        return replay(args.compiler.resolve(), work, inventory, args.law[0], args.seed, args.jobs, external)
    inventory = {kind: selected for kind, group in inventory.items()
                 if (selected := {law: value for law, value in group.items() if not requested or law in requested})}
    if args.stress:
        return stress(args.compiler.resolve(), work, inventory, args.jobs, args.seeds)
    build = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    results = args.nightly_results or args.prepare_results
    if results is not None:
        results = results.resolve(strict=True)
        (results / 'prepare.jsonl').touch(exist_ok=False)
    planned = sum(map(len, inventory.values()))
    if args.nightly_results is not None:
        inventory['canary'] = CANARY_LAWS
    laws = prepare(args.compiler.resolve(), work, inventory, args.jobs, args.seeds, build, results, probes, external,
                   args.nightly_results is not None)
    for entry in laws:
        command = ['--law', entry['law']]
        if 'source' in entry:
            command += ['--external-workspace', os.path.relpath(args.external_workspace.resolve(), ROOT)]
        entry['replay'] = f'{REPLAY} {shlex.join(command)}'
    (work / 'manifest.json').write_text(json.dumps(laws, indent=2) + '\n')
    if not any(entry['law'] != CANARY for entry in laws):
        print('sim_campaign: no workload laws prepared for fresh seeds', file=sys.stderr)
        return 2
    return int(args.prepare_results is not None and len(laws) != planned)


if __name__ == '__main__':
    raise SystemExit(main())
