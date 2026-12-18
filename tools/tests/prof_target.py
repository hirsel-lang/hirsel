"""Link the private owner to the real Linux stack leaf and observe a non-child."""
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.compiler_cycle import prof_target
from tools.compiler_cycle.build_cache import NativeBuildCache


def exercise(cache, work, triple):
    cpu = triple.split("-")[0]
    target = prof_target.build(cache, work, triple)
    obj = work / "prof.o"
    obj.write_bytes(target.data)
    prof_target.audit(obj)
    print(triple, target.digest, flush=True)
    test = work / "law"
    stack = ROOT / "crates/hirsel-core-layout/src/stack" / (cpu + ".S")
    subprocess.run([f"{cpu}-linux-gnu-gcc", "-Wall", "-Wextra", "-Werror", "-O2",
                    "-Wl,--gc-sections", ROOT / "tools/tests/prof-target.c", obj, stack, "-o", test],
                   check=True)
    prefix = ["qemu-aarch64-static", "-L", "/usr/aarch64-linux-gnu"] if cpu == "aarch64" else []
    subprocess.run([*prefix, test], cwd=work, env={}, check=True)


if __name__ == "__main__":
    with NativeBuildCache.open() as cache:
        for triple in prof_target.TARGETS:
            with tempfile.TemporaryDirectory() as tmp:
                exercise(cache, Path(tmp), triple)
