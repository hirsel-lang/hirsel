"""Publication boundary for standalone Direct images."""

from pathlib import Path
import platform
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle import session as producer  # noqa: E402
from tools.compiler_cycle.errors import Refused  # noqa: E402
from tools.lib.hashutil import sha256_file  # noqa: E402
from tools.tests.test_compiler_cycle import FAKE_DESCRIPTOR, FAKE_SHELL, make_static_x86_64_elf  # noqa: E402


@unittest.skipUnless(sys.platform == "linux" and platform.machine() == "x86_64", "Linux x86-64 static ELF test")
class LayoutBudgetTest(unittest.TestCase):
    def test_layout_accepts_sixteen_mib_and_refuses_one_byte_more_before_publication(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            kit = (FAKE_SHELL, FAKE_DESCRIPTOR)
            image = make_static_x86_64_elf().ljust(16 << 20, b"\0")
            for name, output in (("limit", image), ("over", image + b"\0")):
                compiler = root / (name + "-compiler")
                compiler.write_bytes(make_static_x86_64_elf(stdout=output))
                compiler.chmod(0o555)
                dest = root / name
                digest = sha256_file(compiler)
                if name == "limit":
                    producer.fresh_layout(compiler, kit, [], dest, expected_sha256=digest)
                    self.assertEqual(dest.read_bytes(), image)
                else:
                    with self.assertRaisesRegex(Refused, "16777217 bytes exceeds its 16777216-byte budget"):
                        producer.fresh_layout(compiler, kit, [], dest, expected_sha256=digest)
                    self.assertFalse(dest.exists())


if __name__ == "__main__":
    unittest.main()
