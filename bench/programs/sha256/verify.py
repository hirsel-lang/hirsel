"""Verify the frozen RustCrypto partner against the Hirsel law table offline."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3]
REVISION = '30cce62bb0e4b1e33f38babe9e163beb743b645b'
PINS = {
    'core/tools/sha256_oracle.rs': '8be9e08711c64705dec339a2e3615882f90b388690414977aee0e2bc7c5814df',
    'core/tools/sha256_reference.py': '9e4e351abdff32293e1febcf9fffe2f546701e5ff4e217f56230b8cc75f07d5d',
    'Cargo.lock': 'a1ddc8fc2fed2bc449dcee84fc465f09a0a241008c68972a4ee617cd20f522af',
    'tools/buck2/toolchain-lock.json': 'bc9582e3bf188f3ddabe1ea934cab3cd8e3de42207e425ed06cc8fd1e2e5a2c7',
    'rust-toolchain.toml': '3c92c7598e35984d8c90411e030f49e0227b3fb75ecc38636c36c8e2a13269d3',
    'rust-sha256': 'dfe5026e8c1a55ad8cf8f6b63d586783ab4a1466577a44ee5505a6c475b34781',
}


def verify(binary):
    vectors = subprocess.check_output([binary, 'vectors'], text=True).splitlines()
    if len(vectors) != 201 or any(not re.fullmatch('[0-9a-f]{64}', h) for h in vectors):
        raise ValueError('oracle did not emit 201 SHA-256 digests')
    expected = [int(h[i:i + 8], 16) for h in vectors for i in range(0, 64, 8)]
    source = (ROOT / 'core/std/tests/sha256.hirsel').read_text()
    table = re.search(r'const HASHES: Inline\[\s*u32,\s*1608,?\s*\]\s*=\s*\[(.*?)\]', source, re.S)
    if not table or not re.fullmatch(r'(?:\s*0x[0-9a-f]+u32,)+\s*', table[1]):
        raise ValueError('invalid SHA-256 law table')
    actual = [int(h, 16) for h in re.findall(r'0x([0-9a-f]+)u32', table[1])]
    if actual != expected:
        raise ValueError('committed SHA-256 vectors differ from RustCrypto sha2')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--rust-control', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    control, out = args.rust_control.resolve(), args.out.resolve()
    if control.is_relative_to(ROOT) or out.is_relative_to(ROOT) or out.is_relative_to(control):
        parser.error('use a separate external control and output directory')
    try:
        inputs = {}
        for name, digest in PINS.items():
            data = (control / name).read_bytes()
            if hashlib.sha256(data).hexdigest() != digest:
                raise ValueError(f'{name}: expected SHA-256 {digest} at {REVISION}')
            inputs[name] = data
        out.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=out) as work:
            binary = Path(work) / 'rust-sha256'
            binary.write_bytes(inputs[binary.name])
            binary.chmod(0o500)
            verify(binary)
            binary.replace(out / binary.name)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.error(str(error))
    print(f'201 Rust SHA-2 vectors and 20,301 streaming splits agree; partner {out / binary.name}')


if __name__ == '__main__':
    main()
