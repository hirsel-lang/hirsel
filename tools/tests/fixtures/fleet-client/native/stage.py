"""Stage the direct Wire caller offline, without changing either source checkout."""
import argparse
import io
import json
from pathlib import Path
import shutil
import subprocess
import tarfile


IROH = '13a04e9d68a0035e8e04b0ef47cbf86ec788a1ad'
MEMBERS = ('iroh', 'libs/multipath', 'libs/paths', 'libs/nat_traversal', 'libs/path_driver')


def stage(iroh, sdk, out):
    source = subprocess.check_output(['git', '-C', iroh, 'archive', IROH, '--', *MEMBERS])
    out.mkdir(mode=0o700)
    with tarfile.open(fileobj=io.BytesIO(source)) as files:
        files.extractall(out, filter='data')
    fixture = Path(__file__).resolve().parent
    package = out / 'native'
    package.mkdir()
    for path in (fixture / 'hirsel.hcfg', *fixture.glob('*.hirsel')):
        shutil.copyfile(path, package / path.name)
    shutil.copyfile(fixture.parent / 'main.hirsel', package / 'main.hirsel')
    (out / 'place_sdk').mkdir()
    for path in (sdk / 'hirsel.hcfg', *sdk.glob('*.hirsel')):
        shutil.copyfile(path, out / 'place_sdk' / path.name)
    members = json.dumps(['native', 'place_sdk', *MEMBERS])
    (out / 'hirsel.hcfg').write_text(f'pkg_v1.Workspace(members: {members})\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('iroh', type=Path, help='local repository containing the pinned Iroh commit')
    parser.add_argument('sdk', type=Path, help='generated fleet-holder Hirsel SDK directory')
    parser.add_argument('out', type=Path, help='new workspace outside the source checkouts')
    args = parser.parse_args()
    stage(args.iroh, args.sdk, args.out)
