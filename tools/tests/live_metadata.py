"""Run the Linux x86-64 metadata law with the pinned Direct empty shell."""
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.compiler_cycle import session as producer
from tools.compiler_cycle.cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.session import isolated_command


def run(cache, work):
    driver = work / "driver"
    built = producer.cached_driver(cache, ROOT / "compiler", driver)
    print("C2=C3", built.digest, len(built.data), flush=True)
    source = ROOT / "tools/tests/live-metadata.hirsel"
    flags = ("--grant", "ReadOnlyDir=.")
    spec = ComponentSpec("live-metadata-law", (("main", source),), flags=flags,
                         deps=(("driver", built.digest),))

    def build(seed, resolved, tmp):
        image = tmp / "metadata"
        result = producer.fresh_layout(driver, seed["kit"], resolved, image,
                                       expected_sha256=built.digest, flags=flags)
        if result["rc"]:
            raise AssertionError(result["stderr"])
        return image.read_bytes()

    image = work / "metadata"
    cache.build_component(spec, materialize=image, builder=build)
    law = work / "law"
    assembly = [ROOT / f"tools/self-hosting/{name}-x86_64.s"
                for name in ("git-credential", "checker-files", "checker-stat")]
    subprocess.run(["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-O2",
                    "-Wl,--wrap=checker_stat", ROOT / "tools/tests/git-credential.c",
                    *assembly, "-o", law], check=True)
    subprocess.run([law, image], cwd=work, env={}, stdin=subprocess.DEVNULL, check=True)
    print("scoped and standalone metadata passed", flush=True)

    def refuse(args, data, why):
        proc = subprocess.run([*isolated_command(driver), *args, f"main:{len(data)}"],
                              input=data, capture_output=True, env={})
        if proc.returncode not in (65, 70) or proc.stdout or why not in proc.stderr:
            raise AssertionError((args, proc.returncode, proc.stderr))

    data = source.read_bytes()
    refuse(["native-object", *flags], data, b"live_metadata requires the untaped empty shell")
    refuse(["check"], data.replace(b"mut file)", b"file)", 1), b"mut")
    refuse(["check"], data.replace(b"dir, mut path", b'"path", mut path', 1), b"expected Dir")
    refuse(["check"], b"fn f(d: Dir, mut b: Bytes) { let _ = host.live_metadata(d, mut b) }\n",
           b"a waiting call requires")
    print("unbound host, file without mut, ambient path and missing waits refused")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        run(cache, Path(tmp))
