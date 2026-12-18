"""Run the private release decision on Direct with COMPILER HOST_SHELL HOST_PIN."""
from pathlib import Path
import subprocess
import sys
import tempfile

from cli_args_differential import STD
from registered_shell import expect, standalone


def check(compiler, kit, work):
    units = [(f"std.{stem.partition('-')[0]}", Path(f"core/std/{stem}.hirsel").read_bytes())
             for stem in STD]
    root = Path(__file__).parent
    units.append(("main", b"\n".join((root / name).read_bytes() for name in
                                     ("cli_version.hirsel", "cli_version_laws.hirsel"))))
    program = standalone(compiler, kit, units, [], work / "version-laws")
    expect(subprocess.run([program], capture_output=True, env={}), 0, b"release decisions passed\n")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        check(Path(sys.argv[1]), (Path(sys.argv[2]).read_bytes(), sys.argv[3]), Path(work))
