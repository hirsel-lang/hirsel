"""Build and cache the dedicated confined `libexec/hirsel/secret-tool` binary.

Only this dedicated helper receives a `Random` grant (and no `Dir`, `Net`, or `Env`);
the main `hirsel` binary never holds `Random`.
"""

from hashlib import sha256
import os
from pathlib import Path
import stat
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]

from registered_shell import standalone
from tools.compiler_cycle import development, producer
from tools.compiler_cycle.build_cache import ComponentSpec
from tools.compiler_cycle.errors import Refused

STD_STEMS = (
    "string-find", "string-unicode", "string", "char", "list", "int",
    "float", "float-ieee", "float-math", "cursor",
    "sha1", "sha256", "sha384", "sha512", "hmac", "tls_aead",
)

LIMIT = 16 << 20


def _read_regular(path: Path) -> bytes:
    if path.is_symlink():
        raise Refused(f"{path}: symlinked secret-tool input")
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except OSError as exc:
        raise Refused(f"{path}: cannot open secret-tool input: {exc}") from exc
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise Refused(f"{path}: expected a regular file")
        with os.fdopen(fd, "rb", closefd=False) as stream:
            return stream.read()
    finally:
        os.close(fd)


def units(root: Path = ROOT) -> list[tuple[str, bytes]]:
    out = [
        (f"std.{stem.partition('-')[0]}", (root / f"core/std/{stem}.hirsel").read_bytes())
        for stem in STD_STEMS
    ]
    out.append(("secret_x25519", (root / "tools/self-hosting/secret_x25519.hirsel").read_bytes()))
    out.append(("main", (root / "tools/self-hosting/secret_tool.hirsel").read_bytes()))
    return out


def build(cache, work: Path, root: Path = ROOT, *, driver: Path | None = None, producer_env: dict | None = None):
    """Build or reuse the authenticated cached `secret-tool` binary."""
    if producer_env is not None:
        loaded = producer_env
    else:
        dev_dir = work / "secret-dev"
        dev_dir.mkdir(parents=True, exist_ok=True)
        loaded = development.open_development(dev_dir)
    if driver is not None:
        compiler_digest = sha256(_read_regular(driver)).hexdigest()
        driver_path = driver
    else:
        work.mkdir(parents=True, exist_ok=True)
        driver_path = work / "secret-driver"
        built = producer.cached_driver(cache, root / "compiler", driver_path)
        compiler_digest = built.digest
    program_units = units(root)
    spec = ComponentSpec(
        "secret-tool",
        tuple(program_units),
        deps=(
            ("compiler", compiler_digest),
            ("shell", development.SHELL),
            ("descriptor", development.DESCRIPTOR),
            ("grants", sha256(b"Random\n").hexdigest()),
        ),
    )

    def _compile(_seed, resolved, tmp):
        if sha256(_read_regular(driver_path)).hexdigest() != compiler_digest:
            raise Refused("secret-tool compiler driver changed")
        dest = standalone(
            driver_path,
            loaded["kit"],
            list(resolved),
            ["--grant", "Random"],
            tmp / "secret-tool",
            LIMIT,
        )
        return dest.read_bytes()

    return cache.build_component(spec, producer=loaded, builder=_compile)
