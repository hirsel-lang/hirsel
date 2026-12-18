"""Private x86-64 Linux Direct launcher objects. Requires the owning Direct heap and meter."""
from pathlib import Path
from shutil import which
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))

from tools.compiler_cycle import producer, seed, session
from tools.compiler_cycle.build_cache import ComponentSpec
from tools.compiler_cycle.errors import Refused
from tools.lib.hashutil import sha256_bytes, sha256_file

WORKER = ROOT / "core/hosts/resolver/worker.hirsel"
BRIDGE = HERE / "resolver-row-x86_64.s"
TARGET = b"launcher x86_64-unknown-linux-gnu"


def builder(cache, work, extra, name):
    compiler = seed.read_sources(ROOT / "compiler")
    driver = work / "driver"
    pin = producer.cached_driver(cache, ROOT / "compiler", driver)
    if compiler != seed.read_sources(ROOT / "compiler"):
        raise Refused("compiler changed during resolver build")
    units = [u for u in compiler[1] if u[0] != "main"]
    spec = ComponentSpec(name, (*units, *extra), deps=(("compiler", pin.digest),))

    def build(auth, resolved, tmp):
        dest = tmp / "builder"
        result = producer.fresh_layout(driver, auth["kit"], resolved, dest, expected_sha256=pin.digest)
        if result["rc"]:
            raise Refused(result["stderr"])
        data = dest.read_bytes()
        if sha256_bytes(data) != result["candidate_sha256"]:
            raise Refused("resolver builder changed after layout")
        return data

    return cache.build_component(spec, materialize=work / name, builder=build)


def emit(path, pin, data):
    if path.is_symlink() or sha256_file(path) != pin:
        raise Refused("resolver builder changed")
    result = subprocess.run(session.isolated_command(path), input=data, capture_output=True, env={})
    if result.returncode or result.stderr or not result.stdout:
        raise Refused(f"resolver builder refused ({result.returncode}): {result.stderr[:500]}")
    return result.stdout


def launcher(cache, work):
    tool = builder(cache, work, [
        ("native", HERE / "resolver_row.hirsel"),
        ("kernel", HERE / "resolver_row_object.hirsel"),
        ("main", HERE / "resolver_row_builder.hirsel"),
    ], "resolver-builder")

    def build(_auth, resolved, _tmp):
        role, source = resolved[0]
        if (role == "walker") != (source == TARGET):
            raise Refused("resolver object role mismatch")
        return emit(work / tool.name, tool.digest, source)

    results = []
    for name, data in (("walker", TARGET), ("consume", WORKER)):
        spec = ComponentSpec("resolver-" + name, ((name, data),), deps=(("builder", tool.digest),))
        results.append(cache.build_component(spec, builder=build))

    path = which("as")
    if not path:
        raise Refused("missing assembler")
    assembler = Path(path).resolve()
    pin = sha256_file(assembler)

    def assemble(_auth, resolved, tmp):
        subprocess.run([assembler, "--64", "-o", "row.o", "-"], cwd=tmp, input=resolved[0][1], check=True)
        if sha256_file(assembler) != pin:
            raise Refused("assembler changed during resolver build")
        return (tmp / "row.o").read_bytes()

    spec = ComponentSpec("resolver-row-x86_64", (("row", BRIDGE),),
                         deps=(("recipe", sha256_file(Path(__file__))), ("assembler", pin)))
    results.append(cache.build_component(spec, builder=assemble))
    return results
