#!/usr/bin/env python3
"""Build the Hirsel compiler once and execute both registered Direct programs."""
import os
from pathlib import Path
import subprocess
import tempfile


def run():
    with tempfile.TemporaryDirectory() as work:
        compiler = Path(work).resolve() / "compiler"
        driver = Path(os.environ["HIRSEL_PREPARED_INSTALL"]).resolve() / "hirsel"
        subprocess.run([driver, "build", "compiler/hirsel-compiler", "-o", compiler],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        harness = Path(os.environ["HIRSEL_SHELL_HARNESS"]).resolve()
        result = subprocess.run(
            [harness, "--ignored", "--exact",
             "native_kit::installed::laws::source_map_program_runs_through_registered_shell",
             "native_kit::installed::laws::source_capabilities_run_through_registered_shell"],
            cwd="crates/hirsel-cli-launcher", check=True, text=True, stdout=subprocess.PIPE,
            env=dict(os.environ, HIRSEL_DIRECT_COMPILER=str(compiler)))
        print(result.stdout)
        if "test result: ok. 2 passed;" not in result.stdout:
            raise SystemExit("registered Direct program coverage incomplete")


if __name__ == "__main__":
    run()
