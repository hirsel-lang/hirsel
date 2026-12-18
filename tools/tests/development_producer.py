"""Exercise the development binding on real immutable inputs and edited compiler sources."""

import argparse
from contextlib import closing
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.compiler_cycle import development as dev
from tools.compiler_cycle.producer import ProducerSession, fresh_layout
from tools.compiler_cycle.session import isolated_command


def refusals(test, inputs, state, root):
    source = root / "inputs"
    shutil.copytree(inputs, source)
    for folder in (source, source / "compiler", source / "compiler/hirsel-compiler"):
        folder.chmod(0o700)
    cached = root / "cache" / dev.PIN
    shutil.copytree(state, cached)
    with patch.object(dev, "state_path", return_value=cached):
        for path, error in (
            (source / "seed", "seed differs"),
            (source / "shell", "shell differs"),
            (source / "binding.json", "binding.json differs"),
            (source / "compiler/hirsel-compiler/main.hirsel", "baseline source manifest"),
            (cached / "producer/record.json", "independent pin"),
            (cached / "producer/compiler", "no longer matches"),
            (cached / "producer/shell", "no longer matches"),
            (cached / "compiler/hirsel-compiler/main.hirsel", "source manifest"),
        ):
            saved = path.with_suffix(".original")
            path.rename(saved)
            with test.assertRaises(dev.Refused):
                dev.install(source)
            path.symlink_to(saved)
            with test.assertRaises(dev.Refused):
                dev.install(source)
            path.unlink()
            path.write_bytes(saved.read_bytes() + b"\n")
            path.chmod(0o500)
            with test.assertRaisesRegex(dev.Refused, error):
                dev.install(source)
            saved.replace(path)
        test.assertEqual(dev.install(source), cached)


def edit(test, root):
    producer = dev.open_development(root)
    test.assertEqual(producer["record"]["producer_sha256"], dev.SEED)
    current = root / "compiler"
    shutil.copytree(ROOT / "compiler", current)
    main = current / "hirsel-compiler/main.hirsel"
    original = main.read_bytes()
    test.assertEqual(original.count(b'"frame size '), 1)
    graph = (ROOT / "tools/compiler_cycle/fixtures/e1_construction.graph").read_bytes()
    reference = subprocess.run(isolated_command(producer["path"]), input=graph, capture_output=True, check=True)
    test.assertEqual(reference.stdout.count(b"frame size "), 1)
    test.assertFalse(reference.stderr)
    first = None
    with closing(ProducerSession(producer["path"], producer["kit"], dev.SEED)) as session:
        for label in ("frame", "edited"):
            main.write_bytes(original.replace(b'"frame size ', f'"{label} size '.encode()))
            manifest, units = dev.read_sources(current)
            dest = root / label
            result = session.lay_out(units, dest)
            test.assertEqual(result["rc"], 0, result["stderr"])
            run = subprocess.run(isolated_command(dest), input=graph, capture_output=True)
            expected = reference.stdout.replace(b"frame size ", f"{label} size ".encode())
            test.assertEqual((run.returncode, run.stdout, run.stderr), (0, expected, b""))
            identity = manifest["manifest_sha256"], result["candidate_sha256"]
            print(label, *identity, result["work"]["reused"], flush=True)
            if first:
                test.assertNotEqual(first[0], identity[0])
                test.assertNotEqual(first[1], identity[1])
                test.assertGreater(result["work"]["reused"], 0)
            first = identity
    with test.assertRaisesRegex(dev.Refused, "unsupported standalone layout flags"):
        fresh_layout(producer["path"], producer["kit"], [], root / "bad", expected_sha256=dev.SEED,
                     flags=("--grant", "ReadOnlyDir=/"))
    test.assertFalse((root / "bad").exists())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs", type=Path, required=True)
    inputs = parser.parse_args().inputs
    state = dev.install(inputs)
    test = unittest.TestCase()
    with tempfile.TemporaryDirectory() as tmp:
        refusals(test, inputs, state, Path(tmp))
        print("24 input and cache refusals passed", flush=True)
        edit(test, Path(tmp))
