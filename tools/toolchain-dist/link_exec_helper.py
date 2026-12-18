"""Link a target runtime program (the Exec helper's Rust main, or a target
shell's startup object and runtime archive) against the pinned desktop kit."""

import json
from pathlib import Path
import subprocess
import sys


def main(kit, target, archive, output, objects=()):
    row = json.loads((kit / 'manifest.json').read_text())['targets'][target]
    directory = kit / target
    libraries = [directory / name for name in row['libraries']]
    runtime = [archive] if archive is not None else []
    if target.endswith('-apple-darwin'):
        floor = row['floor']
        args = ['-flavor', 'darwin', '-arch', 'arm64',
                '-platform_version', row['platform_version_name'], floor, floor,
                '-adhoc_codesign', '-dead_strip', '-dead_strip_dylibs', '-S', *runtime, *objects, *libraries]
    else:
        unwind = [directory / row['unwind_script']] if archive is not None else []
        args = ['-pie', '--eh-frame-hdr', '--hash-style=gnu', '-z', 'noexecstack',
                '--gc-sections', '--strip-debug', '-dynamic-linker', row['interpreter'],
                *row['options'], *(directory / name for name in row['start']), *runtime, *objects,
                *unwind, '--as-needed', *libraries,
                directory / row['nonshared'], *(directory / name for name in row['end'])]
    subprocess.run([kit / 'ld.lld', *args, '-o', output], check=True)


if __name__ == '__main__':
    archive = None if sys.argv[3] == '-' else Path(sys.argv[3])
    main(Path(sys.argv[1]), sys.argv[2], archive, Path(sys.argv[4]), sys.argv[5:])
