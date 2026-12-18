"""Compose from real Buck artifacts and consume the moved prefix in a fresh process."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


class DirectKit(unittest.TestCase):
    def test_registered_shell_requires_original_edge_and_complete_publication(self):
        tool = [os.environ["HIRSEL_DIRECT_KIT"], "x86_64-unknown-linux-gnu"]
        producer, target = (hashlib.sha256(side).hexdigest() for side in (b"producer", b"target"))
        files = [Path(os.environ["HIRSEL_KIT_" + name]) for name in
                 ("KERNEL", "PROVIDER", "SUPERVISOR", "LOADER", "PROVIDER_X86_64")]
        shell = Path(os.environ["HIRSEL_TARGET_SHELL_X86_64"])
        inputs = [producer, target, *files, shell]
        edge = subprocess.check_output([*tool, "pin", *inputs]).strip()

        def refused(message, *args):
            result = subprocess.run([*tool, *args], capture_output=True)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn(message, result.stderr)
            self.assertEqual(result.stdout, b"")

        with tempfile.TemporaryDirectory() as work:
            parent = Path(work) / "prefixes"
            parent.mkdir()
            root = parent / "kit"
            substitute = Path(work) / "substitute"
            substitute.write_bytes(shell.read_bytes() + b"x")
            compose = ("compose", root, edge)
            for args, reason in [
                ([target, *inputs[1:]], b"Origin { side: Producer }"),
                ([producer, producer, *inputs[2:]], b"Origin { side: Target }"),
                ([*inputs[:-1], substitute], b"Inventory { side: Target }"),
                ([*inputs[:-1], Path(work) / "missing"], b"Read(TargetShell"),
            ]:
                refused(reason, *compose, *args)
                self.assertEqual(list(parent.iterdir()), [])

            # A collision at the final rename must preserve even an empty destination.
            root.mkdir()
            inode = root.stat().st_ino
            refused(b"AlreadyExists", *compose, *inputs)
            self.assertEqual(root.stat().st_ino, inode)
            self.assertEqual(list(root.iterdir()), [])
            self.assertEqual(list(parent.iterdir()), [root])
            root.rmdir()
            subprocess.run([*tool, *compose, *inputs], check=True)
            moved = root.rename(parent / "moved")
            self.assertEqual(moved.stat().st_mode & 0o777, 0o700)
            read = ("shell", moved, edge)
            self.assertEqual(subprocess.check_output([*tool, *read]), shell.read_bytes())
            other_edge = subprocess.check_output([*tool, "pin", *inputs[:-1], substitute]).strip()
            refused(b"installed native kit differs from authorized pin", "shell", moved, other_edge)
            record = moved / "hirsel-core-toolchain.json"
            original = record.read_bytes()
            doc = json.loads(original)
            row, = doc["native_kits"]
            for side, other in (("producer", "target"), ("target", "producer")):
                doc = json.loads(original)
                doc["native_kits"][0][side]["origin"] = row[other]["origin"]
                record.write_text(json.dumps(doc))
                refused(b"installed native kit differs from authorized pin", *read)
            record.write_bytes(original)

            kit = moved / "native-kit-x86_64-unknown-linux-gnu-11-x86_64-unknown-linux-gnu"
            for name in ("producer-0", "producer-1", "producer-2", "producer-4", "target-1", "target-10"):
                path = kit / name
                held = path.rename(Path(work) / name)
                refused(b"NotFound", *read)
                path.write_bytes(held.read_bytes() + b"x")
                refused(b"native kit input differs from registration", *read)
                held.replace(path)
            self.assertEqual(subprocess.check_output([*tool, *read]), shell.read_bytes())


if __name__ == "__main__":
    unittest.main()
