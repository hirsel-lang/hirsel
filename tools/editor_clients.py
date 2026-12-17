"""Fetch the editor clients for candidate LSP tests and editor releases."""
import json
from pathlib import Path
import re
import subprocess
import sys

REPOSITORY = 'https://github.com/hirsel-lang/editors.git'
PIN = Path(__file__).resolve().parents[1] / 'editors/clients.rev'


def checkout(destination):
    revision = PIN.read_text().strip()
    if not re.fullmatch('[0-9a-f]{40}', revision):
        raise ValueError('editor clients require a full commit ID')
    destination.mkdir()
    git = ['git', '-C', destination]
    subprocess.run([*git, 'init', '--quiet'], check=True)
    subprocess.run([*git, 'fetch', '--quiet', '--depth=1', '--no-tags', REPOSITORY, revision], check=True)
    subprocess.run([*git, 'checkout', '--quiet', '--detach', revision], check=True)
    if subprocess.check_output([*git, 'rev-parse', 'HEAD'], text=True).strip() != revision:
        raise ValueError('editor clients do not match the pinned commit')
    return json.loads((destination / 'vscode/package.json').read_text())['version']


if __name__ == '__main__':
    print(checkout(Path(sys.argv[1])))
