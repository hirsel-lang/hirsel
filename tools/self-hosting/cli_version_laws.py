"""Run private launch laws on Direct with COMPILER HOST_SHELL HOST_PIN."""
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from cli_args_differential import PACKAGE, STD
from registered_shell import expect, standalone


def check(compiler, kit, work):
    units = [(f"std.{stem.partition('-')[0]}", Path(f"core/std/{stem}.hirsel").read_bytes())
             for stem in STD]
    for name in ("docs_library", "environment_plan"):
        units.append((f"evaluator.{name}", Path(f"compiler/hirsel-guest-eval/{name}.hirsel").read_bytes()))
    manifest = (PACKAGE / "hirsel.hcfg").read_text()
    for file, module in re.findall(r'\("([^"]+\.hirsel)", "(\w+)"\)', manifest):
        units.append(("cli" if module == "main" else module, (PACKAGE / file).read_bytes()))
    root = Path(__file__).parent
    sources = ("cli_version", "cli_version_request", "cli_version_request_laws", "cli_version_laws")
    units.append(("main", b"\n".join((root / f"{name}.hirsel").read_bytes() for name in sources)))
    program = standalone(compiler, kit, units, [], work / "version-laws", 8 << 20)
    compiler_line = b"compiler " + b"ab" * 32 + b"\ndocs https://hirsel.ai\n"
    expected = (b"hirsel 1.2.3-rc+7\n" + compiler_line
                + b"runtime aarch64-unknown-linux-gnu " + b"00" * 32 + b"\n"
                + b"runtime x86_64-unknown-linux-gnu " + b"01" * 32 + b"\n"
                + b"embed runtime aarch64-apple-ios " + b"02" * 32 + b"\n"
                + b"recording runtime x86_64-unknown-linux-gnu " + b"03" * 32 + b"\n"
                + b"profiling recording runtime x86_64-unknown-linux-gnu " + b"04" * 32 + b"\n"
                + b"charge observation runtime x86_64-unknown-linux-gnu " + b"05" * 32 + b"\n"
                + b"hirsel 0.0.0-dev\n" + compiler_line)
    expect(subprocess.run([program], capture_output=True, env={}), 0, expected)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        check(Path(sys.argv[1]), (Path(sys.argv[2]).read_bytes(), sys.argv[3]), Path(work))
