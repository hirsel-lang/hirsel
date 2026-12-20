#!/usr/bin/env python3
"""Unit tests for shared `tools/lib/` and `tools/tests/_support/harness.py` utilities."""

import hashlib
import json
from pathlib import Path
import socket
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.lib import atomic, hashutil, hcfg
from tools.tests._support import harness


class ToolsLibTests(unittest.TestCase):
    def test_atomic_write_bytes_and_json_and_utc(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            target = directory / "nested" / "state.json"
            payload = {"b": 1, "a": [2, 3]}
            atomic.atomic_write_json(target, payload)
            self.assertEqual(json.loads(target.read_text()), payload)

            raw = directory / "blob.bin"
            raw.write_bytes(b"old")
            raw.chmod(0o640)
            atomic.atomic_write_bytes(raw, b"new", preserve_mode=True)
            self.assertEqual(raw.read_bytes(), b"new")
            self.assertEqual(raw.stat().st_mode & 0o777, 0o640)

        self.assertEqual(atomic.canonical_json({"b": 1, "a": 2}), b'{"a":2,"b":1}')
        self.assertTrue(atomic.utc_now().endswith("Z"))
        self.assertEqual(atomic.utc_from_timestamp(0), "1970-01-01T00:00:00.000000+00:00")

    def test_hashutil_sha256(self):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            sample = directory / "sample.bin"
            data = b"hirsel-sha256-test"
            sample.write_bytes(data)
            expected = hashlib.sha256(data).hexdigest()
            self.assertEqual(hashutil.sha256_file(sample), expected)
            self.assertEqual(hashutil.sha256_bytes(data), expected)
            self.assertEqual(hashutil.sha256_json({"x": 1}, compact=True),
                             hashlib.sha256(b'{"x":1}').hexdigest())

    def test_hcfg_option_and_workspace(self):
        self.assertEqual(hcfg.option({"case": "Some", "fields": [42]}), 42)
        self.assertIsNone(hcfg.option({"case": "None", "fields": []}))
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            hcfg.workspace(directory, ["a", "b"])
            self.assertEqual((directory / "hirsel.hcfg").read_text(),
                             'pkg_v1.Workspace(members: ["a", "b"])\n')

    @patch.dict("os.environ", HIRSEL_CONFIG_EXPORTER="")
    def test_hcfg_native_export_runs_beside_manifest(self):
        manifest = ROOT / "core/std/hirsel.hcfg"
        result = {"version": 1, "root": "pkg_v1.Package", "value": {"name": "std"}}
        reply = json.dumps({"v": 2, "result": result}).encode()
        for compiler, expected in (("hirsel", "hirsel"), ("./bin/hirsel", Path.cwd() / "bin/hirsel")):
            with self.subTest(compiler=compiler), patch("subprocess.check_output", return_value=reply) as export:
                self.assertEqual(hcfg.read(manifest, "pkg_v1.Package", compiler), {"name": "std"})
                export.assert_called_once_with([expected, "config", "export", "./hirsel.hcfg", "--json"],
                                               input=None, cwd=manifest.parent)

    def test_harness_free_port_and_wait_tcp(self):
        port = harness.free_port()
        self.assertIsInstance(port, int)
        self.assertGreater(port, 0)
        addr = harness.free_address()
        self.assertTrue(addr.startswith("127.0.0.1:"))

        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            harness.wait_tcp("127.0.0.1", listener.getsockname()[1], timeout=2.0)



if __name__ == "__main__":
    unittest.main()
