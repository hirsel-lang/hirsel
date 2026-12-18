#!/usr/bin/env python3
"""Replay the Store-checked Runner recordings against the native client kernel."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.lib import hcfg


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, required=True)
    compiler = parser.parse_args().compiler.resolve()
    runtime = Path(os.environ['HIRSEL_CORE_RT_ARCHIVE']).resolve()
    tests = ROOT / 'core/programs/runner/tests'
    sdk = ROOT / 'core/sdk_client'
    workspace = hcfg.read(sdk / 'hirsel.hcfg', 'pkg_v1.Workspace', compiler)
    sources = hcfg.option(workspace['root_package'])['sources']
    with tempfile.TemporaryDirectory(prefix='hirsel-client-kernel-') as directory:
        work = Path(directory)
        app = work / 'corpus'
        app.mkdir()
        for source, _ in sources:
            shutil.copyfile(sdk / source, app / source)
        shutil.copyfile(tests / 'client_kernel.hirsel', app / 'client_kernel.hirsel')
        rows = ', '.join(f'({json.dumps(path)}, {json.dumps(module)})' for path, module in sources)
        (app / 'hirsel.hcfg').write_text(f'''pkg_v1.Package(
    name: "local/corpus", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [{rows}, ("client_kernel.hirsel", "corpus")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("corpus"), function: Some("main"))),
)
''')
        exe = work / 'replay'
        subprocess.run([compiler, 'build', app, '--libraries', ROOT / 'core', '--source-core',
                        '--source-std', '--runtime', runtime, '--set', 'build.root_limit=67108864',
                        '--grant', 'Stdin', '--grant', 'Stdout', '-o', exe], cwd=work, check=True)
        subprocess.run([exe], cwd=work, input=(tests / 'client-corpus.json').read_bytes(), check=True)


if __name__ == '__main__':
    main()
