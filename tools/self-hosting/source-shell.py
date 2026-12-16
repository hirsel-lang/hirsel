#!/usr/bin/env python3
"""Build the Hirsel compiler once and exercise registered Direct entries."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path("tools/self-hosting").resolve()))
import bootstrap


def run():
    with tempfile.TemporaryDirectory() as work:
        work = Path(work).resolve()
        compiler = work / "compiler"
        driver = Path(os.environ["HIRSEL_PREPARED_INSTALL"]).resolve() / "hirsel"
        subprocess.run([driver, "build", "compiler/hirsel-compiler",
                        "--set", "build.root_limit=268435456", "-o", compiler],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        reference = work / "reference-reader"
        subprocess.run([driver, "build", "compiler/hirsel-read-source", "-o", reference],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        # The pin tool is a standalone package outside the compiler workspace membership.
        pin = work / "hirsel-pin-source"
        pin.mkdir()
        for name in ("hirsel.hcfg", "hirsel.lock", "main.hirsel"):
            shutil.copyfile(Path("compiler/hirsel-pin-source") / name, pin / name)
        subprocess.run([driver, "build", pin, "-o", work / "reference-pin"],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        inputs = bootstrap.freeze_input(Path("compiler/hirsel-compiler"), work)
        with open(inputs["stream"], "rb") as source, (work / "compiler.o").open("wb") as output:
            subprocess.run([compiler, "native-object", *inputs["units"]],
                           stdin=source, stdout=output, check=True)
        harness = Path(os.environ["HIRSEL_SHELL_HARNESS"]).resolve()
        result = subprocess.run(
            [harness, "--ignored", "--exact",
             "native_kit::installed::laws::source_map_program_runs_through_registered_shell",
             "native_kit::installed::laws::source_capabilities_run_through_registered_shell",
             "native_kit::installed::laws::source_process_runs_through_registered_shell",
             "native_kit::installed::laws::self_compiled_compiler_runs_through_registered_shell"],
            cwd="crates/hirsel-cli-launcher", check=True, text=True, stdout=subprocess.PIPE,
            env=dict(os.environ, HIRSEL_DIRECT_COMPILER=str(compiler), HIRSEL_SELF_COMPILE=str(work)))
        print(result.stdout)
        if "test result: ok. 4 passed;" not in result.stdout:
            raise SystemExit("registered Direct program coverage incomplete")


if __name__ == "__main__":
    run()
