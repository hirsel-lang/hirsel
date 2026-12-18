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
from tools.compiler_cycle.runner import check_reuse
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

    for name, error in (("seed", "Direct seed differs"), ("shell", "registered shell differs")):
        changed = root / f"changed-{name}"
        changed.write_bytes((source / name).read_bytes() + b"x")
        inputs = {"seed": source / "seed", "shell": source / "shell", name: changed}
        with test.assertRaisesRegex(dev.Refused, error):
            dev.establish_declared(root / "never", source / "compiler", inputs["seed"], inputs["shell"],
                                   source / "binding.json", dev.PIN)
        test.assertFalse((root / "never").exists())

    # A native builder can supply the shell separately. Neither choice falls
    # back to the other, even after the verified stages have been installed.
    selected = root / "native-shell"
    (source / "shell").rename(selected)
    state = root / "native" / dev.PIN
    with patch.object(dev, "state_path", return_value=state):
        test.assertEqual(dev.install(source, shell=selected), state)
        test.assertEqual((state / "producer/record.json").read_bytes(), (source / "binding.json").read_bytes())
        with test.assertRaisesRegex(dev.Refused, "read-only regular"):
            dev.install(source)
        selected.rename(source / "shell")
        with test.assertRaisesRegex(dev.Refused, "read-only regular"):
            dev.install(source, shell=selected)
        selected.write_bytes((source / "shell").read_bytes() + b"x")
        selected.chmod(0o400)
        with test.assertRaisesRegex(dev.Refused, "shell differs"):
            dev.install(source, shell=selected)
        test.assertEqual(dev.install(source), state)


def refuse_replacement(test, session, units, root):
    image = session.compiler
    saved = root / "saved"
    request = session._client.request

    def replace_after_request(*args):
        answer = request(*args)
        image.rename(saved)
        image.write_bytes(b"changed")
        image.chmod(0o555)
        return answer

    try:
        with patch.object(session._client, "request", replace_after_request):
            with test.assertRaisesRegex(dev.Refused, "no longer matches"):
                session.lay_out(units, root / "changed")
        test.assertFalse((root / "changed").exists())
        image.unlink()
        with test.assertRaisesRegex(dev.Refused, "missing"):
            session.lay_out(units, root / "missing")
        test.assertFalse((root / "missing").exists())
    finally:
        if saved.exists():
            saved.replace(image)


def changed_window(test, cold, changed):
    test.assertEqual(changed["relink"], "repaired")
    members = cold["compile"]["compiled"]
    generated = cold["compile"]["generated"]
    test.assertEqual(changed["compile"], {"compiled": 1, "reused": members - 1, "generated": generated})
    test.assertEqual(changed["layout"], {"rewritten": 1, "kept": members + generated - 1})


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
    with closing(ProducerSession(producer["path"], producer["kit"], dev.SEED)) as session:
        def build(label, word):
            main.write_bytes(original.replace(b'"frame size ', b'"' + word + b' size '))
            manifest, units = dev.read_sources(current)
            dest = root / label
            result = session.lay_out(units, dest)
            test.assertEqual(result["rc"], 0, result["stderr"])
            run = subprocess.run(isolated_command(dest), input=graph, capture_output=True)
            expected = reference.stdout.replace(b"frame size ", word + b" size ")
            test.assertEqual((run.returncode, run.stdout, run.stderr), (0, expected, b""))
            identity = manifest["manifest_sha256"], result["candidate_sha256"]
            print(label, *identity, result["work"], flush=True)
            return identity, result["work"]

        base, cold = build("cold", b"frame")
        same, warm = build("warm", b"frame")
        test.assertEqual(same, base)
        check_reuse(cold, warm)

        # A same-width literal leaves the byte offsets fixed. Require the
        # entire image outside this one literal to stay byte-identical.
        edited, change = build("change", b"other")
        test.assertNotEqual(edited[0], base[0])
        test.assertNotEqual(edited[1], base[1])
        changed_window(test, cold, change)
        before, after = (root / "cold").read_bytes(), (root / "change").read_bytes()
        start = next(i for i, (a, b) in enumerate(zip(before, after)) if a != b)
        test.assertEqual(before[start:start + 5], b"frame")
        test.assertTrue(after == before[:start] + b"other" + before[start + 5:])

        restored, revert = build("restore", b"frame")
        test.assertEqual(restored, base)
        changed_window(test, cold, revert)
        longer, resize = build("resize", b"edited")
        test.assertNotEqual(longer[0], base[0])
        test.assertNotEqual(longer[1], base[1])
        test.assertGreater(resize["reused"], 0)
        refuse_replacement(test, session, dev.read_sources(current)[1], root)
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
        print("26 input, cache and binding refusals plus 3 shell selection refusals passed", flush=True)
        edit(test, Path(tmp))
