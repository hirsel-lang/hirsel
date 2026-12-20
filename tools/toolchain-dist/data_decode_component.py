"""Build the closed `data_decode/1` component for one runtime target.

The compiler's private worker compiles `hirsel.ai/guest_eval` and refuses any
object whose boundary is not the one entry and the four core runtime
providers. The object ships alone in its own archive, outside the core
runtime archive, so a link takes it only when the decode primitive refers to
its entry.

usage: data_decode_component.py COMPILER SOURCES LLVM_AR OUTPUT TARGET WORK
"""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

PACKAGES = ('hirsel-guest-eval', 'hirsel-source', 'hirsel-unicode-text')
MEMBER = 'hirsel_data_decode_component.o'


def build(compiler, sources, llvm_ar, output, target, work):
    with tempfile.TemporaryDirectory(dir=work, prefix='data-decode-component-') as directory:
        directory = Path(directory)
        staged = directory / 'libraries'
        staged.mkdir()
        for library in ('core', 'std'):
            (staged / library).symlink_to((sources / 'core' / library).resolve(), target_is_directory=True)
        workspace = directory / 'workspace'
        for package in PACKAGES:
            shutil.copytree(sources / 'compiler' / package, workspace / package)
        members = ', '.join(f'"{package}"' for package in PACKAGES)
        (workspace / 'hirsel.hcfg').write_text(f'pkg_v1.Workspace(members: [{members}])\n')
        objects = directory / 'objects'
        objects.mkdir()
        subprocess.run([compiler, '--emit-closed-component', workspace / 'hirsel-guest-eval',
                        '--emit', 'module', '--backend', 'cranelift', '--target', target,
                        '--source-core', '--source-std', '--libraries', staged,
                        '--store', directory / 'cas', '-o', objects / MEMBER],
                       stdout=subprocess.DEVNULL, check=True)
        archive_format = 'darwin' if '-apple-' in target else 'gnu'
        subprocess.run([llvm_ar.resolve(), 'rcsD', f'--format={archive_format}', output.resolve(), MEMBER],
                       cwd=objects, check=True)


if __name__ == '__main__':
    compiler, sources, llvm_ar, output, target, work = sys.argv[1:]
    build(Path(compiler), Path(sources), Path(llvm_ar), Path(output), target, Path(work))
