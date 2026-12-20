#!/usr/bin/env python3
"""Reuse audited Lean verdicts; run the proof on a miss."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

from formal_tools import VEIL, veil

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent))
from tools.lib.verdict import Verdict, file_hash, key  # noqa: E402

AXIOMS = ['Classical.choice', 'Quot.sound', 'propext']
PROVED = {'Proved': {'axioms': AXIOMS}}
PROJECT = ('lean-toolchain', 'lake-manifest.json')


def check(name, project, inputs, verify, *, dependencies=None):
    env = {var: os.environ[var] for var in ('HOME', 'PATH', 'ELAN_HOME', 'TMPDIR', 'LEAN_NUM_THREADS')
           if var in os.environ}
    toolchain = '+' + (project / 'lean-toolchain').read_text().strip()
    lake = ['lake', toolchain, '--no-cache', '--wfail']
    hirsel = os.environ.get('HIRSEL_VERDICT_CLI')
    if not hirsel:
        verify(lake, env, False)
        return
    versions = [subprocess.check_output(cmd, cwd=project, env=env, text=True).strip()
                for cmd in (['elan', '--version'], ['lean', toolchain, '--version'], ['lake', toolchain, '--version'])]
    digest = key('hirsel.verify.lean.v1', name, versions, dependencies, inputs, file_hash(__file__))
    verdict = Verdict(hirsel, 'tool:lean-v1', digest)
    if verdict.get() == PROVED:
        print(f'Lean verdict hit: {name}', file=sys.stderr, flush=True)
        return
    started = time.monotonic()
    verify(lake, env, True)
    verdict.put(PROVED, started)


def core_ir():
    project = ROOT / 'core-ir'
    files = [Path(name) for name in (*PROJECT, 'lakefile.toml', 'OwnSoundness.lean')]
    files += sorted(path.relative_to(project) for path in (project / 'OwnSoundness').rglob('*.lean'))

    def verify(lake, env, publishing):
        cmd = [*lake, 'build', 'OwnSoundness']
        if not publishing:
            subprocess.run(cmd, cwd=project, env=env, check=True)
            return
        # The #guard_msgs axiom audit must elaborate on a publishing miss, not
        # be skipped by a preexisting .olean or a downloaded Lake build.
        with tempfile.TemporaryDirectory(prefix='hirsel-core-ir-') as work:
            for path in files:
                dest = Path(work) / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(project / path, dest)
            subprocess.run(cmd, cwd=work, env=env, check=True)

    check('OwnSoundness', project, [(str(path), file_hash(project / path)) for path in files], verify)


def require_clean(root):
    dirty = subprocess.check_output(['git', 'status', '--porcelain', '--untracked-files=no'], cwd=root, text=True)
    if dirty:
        raise SystemExit(f'Veil dependency has tracked edits: {root}')


def pinned_checkout(source, dest, rev, env, url=None):
    subprocess.run(['git', 'clone', '-q', '--shared', '--no-checkout', source, dest], env=env, check=True)
    subprocess.run(['git', 'checkout', '-q', '--detach', rev], cwd=dest, env=env, check=True)
    if url:
        subprocess.run(['git', 'remote', 'set-url', 'origin', url], cwd=dest, env=env, check=True)


def shared_negative(proof, dest, lake, build, env):
    guard = '  require ∀ d, ¬ (uses a d ∧ uses b d)'
    source = proof.read_text()
    if source.count(guard) != 1:
        raise SystemExit('SharedNegative: missing or ambiguous disjointness guard')
    mutant = source.split('#check_invariants')[0].replace(guard, '')
    dest.write_text(mutant + 'set_option veil.violationIsError false\n#check_action assess\nend FleetEvidenceVeil\n')
    output = subprocess.run([*lake, 'lean', str(dest)], cwd=build, env=env, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    print(output.stdout, end='', flush=True)
    expected = ('  assess\n    doesNotThrow ... ✅\n    FreshVotes ... ✅\n'
                '    IndependentEvidence ... ❌\n      Counterexample')
    if output.returncode or expected not in output.stdout or output.stdout.count('❌') != 1:
        raise SystemExit('SharedNegative: expected only assess/IndependentEvidence counterexample')
    print('PASS SharedNegative: assess/IndependentEvidence')


def fleet_veil(name='FleetMoveVeil', obligations=()):
    project = veil().resolve()
    proof = ROOT / 'fleet' / f'{name}.lean'
    audit = proof.with_name('FleetAudit.lean')
    inputs = [file_hash(proof)]
    if obligations:
        inputs.extend([file_hash(audit), obligations])
    require_clean(project)
    manifest = json.loads((project / 'lake-manifest.json').read_text())
    packages_dir = Path(manifest['packagesDir'])
    packages = {package['name']: package for package in manifest['packages']}
    if any(package['type'] != 'git' for package in packages.values()):
        raise SystemExit('Veil Lake dependencies must be pinned git checkouts')

    def verify(lake, env, publishing):
        with tempfile.TemporaryDirectory(prefix='hirsel-veil-') as work:
            dest = Path(work) / proof.name
            shutil.copyfile(proof, dest)
            if obligations:
                with dest.open('a') as f:
                    names = ', '.join(f'`{proof.stem}.{n}' for n in obligations)
                    print(f'meta def requiredTheorems : Array Lean.Name := #[{names}]', file=f)
                    print(audit.read_text(), file=f)
            build = project
            if publishing:
                # Lake's freshness checks alone do not attest existing .oleans.
                # Reuse the pinned git objects, never the existing build outputs.
                build = Path(work) / 'veil'
                pinned_checkout(project, build, VEIL, env)
                for name, package in packages.items():
                    relative = packages_dir / name
                    if (project / relative / '.git').exists():
                        pinned_checkout(project / relative, build / relative, package['rev'], env, package['url'])
            # Lake fetches any missing pinned packages before elaborating the proof.
            subprocess.run([*lake, 'lean', str(dest)], cwd=build, env=env, check=True)
            if proof.stem == 'FleetEvidenceVeil':
                shared_negative(proof, dest, lake, build, env)
            for name, package in packages.items():
                checkout = build / packages_dir / name
                head = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=checkout, text=True).strip()
                if head != package['rev']:
                    raise SystemExit(f'Veil dependency does not match the Lake pin: {checkout}')
                require_clean(checkout)

    check(name, project, inputs, verify,
          dependencies=[VEIL, *(file_hash(project / name) for name in (*PROJECT, 'lakefile.lean'))])


def checked_ir():
    project = ROOT / 'checked-ir'
    contracts = json.loads((project / 'contracts.json').read_text(encoding='utf-8'))
    if contracts.get('format') != 'hirsel.verify.contracts.v2':
        raise SystemExit('invalid proofs/checked-ir/contracts.json format')
    for claim_id, claim in contracts.get('claims', {}).items():
        lean_cfg = claim.get('consumers', {}).get('lean4')
        if not lean_cfg:
            continue
        cpath = project / lean_cfg['contract_file']
        if not cpath.is_file() or file_hash(cpath) != lean_cfg['contract_sha256']:
            raise SystemExit(f'pinned contract digest mismatch for {claim_id}: {cpath}')
    files = [Path(name) for name in ('lean-toolchain', 'lakefile.toml', 'contracts.json')]
    for path in sorted((project / 'CheckedIR').rglob('*.lean')):
        if path.name in ('EvidenceData.lean',):
            continue
        files.append(path.relative_to(project))
    env = {var: os.environ[var] for var in ('HOME', 'PATH', 'ELAN_HOME', 'TMPDIR', 'LEAN_NUM_THREADS')
           if var in os.environ}
    toolchain = '+' + (project / 'lean-toolchain').read_text().strip()
    lake = ['lake', toolchain, '--no-cache', '--wfail']
    # Always build uncached in a fresh directory so every semantics and validator
    # theorem is checked from scratch without reusing .oleans.
    with tempfile.TemporaryDirectory(prefix='hirsel-checked-ir-') as work:
        for path in files:
            dest = Path(work) / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(project / path, dest)
        subprocess.run([*lake, 'build'], cwd=work, env=env, check=True)
        # The typed claims' export is the shared base every recheck suffix extends;
        # its pin must follow the claim sources, and it must declare every claim predicate.
        base = contracts['consumers']['lean4']['base']
        for claim_id, claim in contracts['claims'].items():
            predicate = claim['consumers']['lean4']['statement'].split(' ')[0]
            if predicate not in base['roots']:
                raise SystemExit(f'{claim_id} predicate {predicate} is not a shared base root')
        exported = subprocess.run([*lake[:2], 'env', 'leanexport', base['module'], '--', *base['roots']],
                                  cwd=work, env=env, check=True, capture_output=True).stdout
        if len(exported) != base['bytes'] or hashlib.sha256(exported).hexdigest() != base['sha256']:
            raise SystemExit(f'pinned typed-claim base mismatch: '
                             f'{len(exported)} B {hashlib.sha256(exported).hexdigest()}')


def main():
    if len(sys.argv) != 2 or sys.argv[1] not in ('core-ir', 'checked-ir'):
        raise SystemExit('usage: proofs/lean_check.py <core-ir|checked-ir>')
    try:
        if sys.argv[1] == 'core-ir':
            core_ir()
        else:
            checked_ir()
    except subprocess.CalledProcessError as error:
        return error.returncode
    return 0


if __name__ == '__main__':
    sys.exit(main())
