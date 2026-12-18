#!/usr/bin/env python3
"""Run the Hirsel package codec source round-trip and dependency projection laws."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "core/tools"))
from scratch_xdg import scratch_xdg  # noqa: E402

FIXTURE = ROOT / "tools/tests/fixtures/package-codec"
SEPARATOR = "\x1e"


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def run_checked(cmd, *, cwd=None, env=None, stdin=None) -> str:
    result = subprocess.run(cmd, cwd=cwd, env=env, input=stdin, text=True, capture_output=True)
    if result.returncode != 0:
        raise AssertionError(f"{cmd} exited {result.returncode}\n{result.stdout}{result.stderr}")
    return result.stdout


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, default=os.environ.get("HIRSEL_CORE_RT_ARCHIVE"))
    args = parser.parse_args()
    if args.runtime is None:
        parser.error("missing --runtime or HIRSEL_CORE_RT_ARCHIVE")
    compiler = str(args.compiler.resolve())
    runtime = str((args.runtime if args.runtime.is_absolute() else ROOT / args.runtime).resolve())
    contained = os.environ.get("HIRSEL_CORE_RT_CONTAINED_ARCHIVE")
    contained_flags = ["--contained-runtime", str((Path(contained) if Path(contained).is_absolute() else ROOT / contained).resolve())] if contained else []
    libraries = str((ROOT / "core").resolve())

    with tempfile.TemporaryDirectory(prefix="hirsel-package-codec-") as tmp:
        work = Path(tmp)
        packages = str(work / "packages")
        (work / "packages").mkdir()
        env = os.environ | scratch_xdg(work / "cache", work / "state")
        tool = str(work / "package-codec")
        law_src = work / "law"
        shutil.copytree(FIXTURE, law_src)
        run_checked([
            compiler, "build", str(law_src), "--backend", "cranelift",
            "--package-store", packages, "--code-store", str(work / "code-store"),
            "--libraries", libraries, "--runtime", runtime, *contained_flags,
            "-o", tool,
        ], cwd=ROOT, env=env)

        def law(*law_args, stdin=None) -> str:
            return run_checked([tool, *law_args], env=env, stdin=stdin)

        def cli(cwd: Path, subcmd: str, *cli_args, with_runtime: bool) -> subprocess.CompletedProcess:
            cmd = [compiler, subcmd, *cli_args, "--package-store", packages, "--libraries", libraries]
            if with_runtime:
                cmd += ["--runtime", runtime, *contained_flags]
            return subprocess.run(cmd, cwd=cwd, env=env, text=True, capture_output=True)

        seeds = law("seeds").splitlines()
        if not seeds:
            raise AssertionError("law program emitted no seeds")
        for seed in seeds:
            case_dir = work / f"seed-{seed}"
            write(case_dir / "first/hirsel.hcfg", law("manifest-first"))
            write(case_dir / "first/main.hirsel", law("first", seed))
            first = cli(case_dir, "run", "first", "--backend", "cranelift", "--grant", "Stdout", with_runtime=True)
            if first.returncode != 0:
                raise AssertionError(f"seed {seed} first exited {first.returncode}\n{first.stdout}{first.stderr}")
            write(case_dir / "second/hirsel.hcfg", law("manifest-second"))
            write(case_dir / "second/desk.hirsel", law("desk"))
            write(case_dir / "second/main.hirsel", law("second", stdin=first.stdout))
            second = cli(case_dir, "run", "second", "--backend", "cranelift", "--grant", "Stdout", with_runtime=True)
            if second.returncode != 0:
                raise AssertionError(f"seed {seed} second exited {second.returncode}\n{second.stdout}{second.stderr}")
            law("check-fingerprints", stdin=first.stdout + SEPARATOR + second.stdout)
            print(f"codec_source seed {seed}: PASS", flush=True)

        proj = work / "projection"
        write(proj / "hirsel.hcfg", law("manifest-workspace"))
        write(proj / "doc/hirsel.hcfg", law("manifest-doc"))
        write(proj / "doc/doc.hirsel", law("doc"))
        write(proj / "app/hirsel.hcfg", law("manifest-app"))
        write(proj / "app/main.hirsel", law("app"))
        good = cli(proj, "run", "app", "--backend", "cranelift", with_runtime=True)
        if good.returncode != 0:
            raise AssertionError(f"projection app exited {good.returncode}\n{good.stdout}{good.stderr}")
        write(proj / "app/main.hirsel", law("app-bad"))
        bad = cli(proj, "check", "app", with_runtime=False)
        law("check-refusal", str(bad.returncode), stdin=bad.stderr)
        print("codec_projection: PASS", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
