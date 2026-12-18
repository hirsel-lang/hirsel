"""Build the two closed x86-64-v2 entries with the declared Direct producer."""

from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
if __name__ == "__main__":
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle.declared import open_declared
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import fresh_layout
from tools.compiler_cycle.seed import read_sources
from tools.compiler_cycle.session import isolated_command


def emit(producer, work, nm):
    manifest, units = read_sources(ROOT / "compiler")
    record = producer["record"]
    if manifest["manifest_sha256"] != record["baseline_manifest_sha256"]:
        raise Refused("compiler sources changed before fused leaf generation")
    sources = ROOT / "tools/self-hosting"
    leaf = [(name, text) for name, text in units if name != "main"]
    leaf.append(("native", (sources / "baseline_fma.hirsel").read_bytes()))
    leaf.append(("main", (sources / "fma_leaf.hirsel").read_bytes()))
    writer = work / "writer"
    result = fresh_layout(producer["path"], producer["kit"], leaf, writer,
                          expected_sha256=record["producer_sha256"])
    if result["rc"]:
        raise Refused(f"fused leaf compiler: {result['stderr']}")
    run = subprocess.run(isolated_command(writer), input=b"", capture_output=True)
    if run.returncode or run.stderr:
        raise Refused(f"fused leaf writer exited {run.returncode}: {run.stderr!r}")
    obj = work / "baseline-fma.o"
    obj.write_bytes(run.stdout)
    symbols = subprocess.check_output([nm, "--format=posix", obj], text=True)
    if sorted(line.split()[:2] for line in symbols.splitlines()) != [["fma", "T"], ["fmaf", "T"]]:
        raise Refused(f"unexpected fused leaf symbol table: {symbols}")
    return run.stdout


def main(state, pin, nm, output):
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        producer = open_declared(Path(state), pin, ROOT / "compiler", work)
        Path(output).write_bytes(emit(producer, work, nm))


if __name__ == "__main__":
    try:
        main(*sys.argv[1:])
    except (OSError, Refused, subprocess.CalledProcessError) as exc:
        sys.exit(f"baseline fma: {exc}")
