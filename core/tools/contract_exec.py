#!/usr/bin/env python3
import json
from pathlib import Path
import shutil
import subprocess
import sys

try:
    from tools.lib.hdata import library_sources
except ModuleNotFoundError:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    from tools.lib.hdata import library_sources


def runner_workspace(root, compiler, work):
    from tools.lib import hdata

    programs = root / 'core/programs'
    members = hdata.path_closure({'runner': programs / 'runner'}, programs, compiler, include_tests=True)
    workspace = work / 'fixture'
    workspace.mkdir(parents=True)
    hdata.workspace(workspace, members)
    for name, directory in members.items():
        shutil.copytree(directory, workspace / name, ignore=shutil.ignore_patterns('node_modules', 'target'))
    return workspace / 'runner'


def lock_runner(root, compiler, runner):
    store = ['--package-store', str(root / 'core/vendor')]
    subprocess.run([compiler, 'lock', '.', '--offline', *store], cwd=runner.parent, check=True)
    return ['--frozen', *store]


def build_result(stdout):
    document = json.loads(stdout)
    result = document.get('result')
    if result is None:
        return {'accepted': False, 'stopped': (document.get('error') or {}).get('message')}
    projected = dict(result)
    diags = document.get('diagnostics') or []
    projected.setdefault('diagnostics', [d for d in diags if d.get('kind') == 'refusal'])
    projected.setdefault('incomplete', [d for d in diags if d.get('kind') == 'gap'])
    projected.setdefault('resources', [d for d in diags if d.get('kind') == 'resource'])
    if document.get('error') is not None:
        projected.setdefault('stopped', document['error'].get('message'))
    return projected
