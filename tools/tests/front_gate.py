#!/usr/bin/env python3
"""Run the pinned hirsel-lang/front package, control socket and SIGHUP laws."""
from contextlib import contextmanager
import hashlib
import io
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[2]
ARCHIVE = Path(__file__).with_name("fixtures") / "front.tar.gz"
REVISION = "3603cd07a6eeef550051a168a973c31c15740dbe"
SHA256 = "dfc6840857ed72fd6c8b1bdcf51247cb2dfd1e28a1cbf405a4de6c200979b2d9"
DRIVER_CASES = (
    "front_reload_fixture::direct_front_coalesces_hup_and_retains_its_listeners",
    "front_reload_fixture::front_hup_law::hup_reloads_the_compiled_front_and_coalesces_wakes",
)


def input_path(name):
    return (ROOT / os.environ[name]).resolve()


@contextmanager
def front_source():
    data = ARCHIVE.read_bytes()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise ValueError(f"{ARCHIVE} does not match the pinned SHA-256")
    with tempfile.TemporaryDirectory(prefix="front-source-") as directory:
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            if archive.pax_headers.get("comment") != REVISION:
                raise ValueError(f"{ARCHIVE} is not a git archive of hirsel-lang/front@{REVISION}")
            archive.extractall(directory, filter="data")
        yield Path(directory)


def laws(hirsel):
    with front_source() as front:
        run = subprocess.run(
            [hirsel, "test", "--all", ".", "--frozen", "--package-store", "vendor", "--fixture", "files=fixtures",
             "--rerun", "--test-timeout", "300"],
            cwd=front, capture_output=True, text=True)
    sys.stdout.write(run.stdout + run.stderr)
    summary = re.search(r"^test result: (\d+) passed, (\d+) failed", run.stdout, re.M)
    assert run.returncode == 0 and summary and int(summary[1]) > 0 and summary[2] == "0", \
        f"hirsel test hirsel.ai/front@1 exited {run.returncode}"


def native(hirsel):
    with front_source() as front, tempfile.TemporaryDirectory(prefix="front-gate-") as scratch:
        subprocess.run([sys.executable, front / "tests/native_reload.py", hirsel,
                        Path(scratch) / "hirsel-front"], check=True)


def driver(hirsel_install):
    env = dict(os.environ,
               HIRSEL_PLACE_TEST_INSTALL=str(hirsel_install),
               HIRSEL_CORE_RT_ARCHIVE=str(input_path("HIRSEL_CORE_RT_ARCHIVE")),
               LLVM_SYS_231_PREFIX=str(Path(os.environ["LLVM_SYS_231_PREFIX"]).resolve()))
    with front_source() as front:
        env["HIRSEL_FRONT_SOURCE"] = str(front)
        run = subprocess.run([input_path("HIRSEL_FRONT_DRIVER_TESTS"), "--exact", *DRIVER_CASES],
                             cwd=ROOT / "crates/hirsel-core-driver", env=env,
                             capture_output=True, text=True)
    sys.stdout.write(run.stdout + run.stderr)
    summary = re.search(r"^test result: \w+\. (\d+) passed; (\d+) failed", run.stdout, re.M)
    assert run.returncode == 0 and summary and int(summary[1]) == len(DRIVER_CASES), \
        f"driver Front cases exited {run.returncode}, expected {len(DRIVER_CASES)} executed"


def main():
    install = input_path("HIRSEL_PLACE_TEST_INSTALL")
    hirsel = install / "hirsel"
    laws(hirsel)
    native(hirsel)
    driver(install)
    print(f"hirsel-lang/front@{REVISION} gate passed")


if __name__ == "__main__":
    main()
