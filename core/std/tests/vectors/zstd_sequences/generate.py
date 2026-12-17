#!/usr/bin/env python3
"""Emit the full dictionary sequence sweep captured with libzstd 1.5.7."""
import hashlib
from pathlib import Path
import runpy

HERE = Path(__file__).parent
shared = HERE.parent / "zstd_conformance"
fixtures = runpy.run_path(str(shared / "generate.py"))
literal = fixtures["literal"]
wire = (HERE / "codes.zst").read_bytes()
if hashlib.sha256(wire).hexdigest() != "f556ce566bc30e81d0ccfc9b149d737f9d1a526b480a26c33aa8f60dd757dd0b":
    raise ValueError("unexpected dictionary sequence frame")
print((shared / "datagen.hirsel").read_text())
print(f"fn formatted_base() -> Bytes {{ {literal(fixtures['base_dictionary']())} }}")
print("fn sequence_frame() -> Bytes {")
print(f"    let mut wire: Bytes = list.with_capacity({len(wire)})")
for at in range(0, len(wire), 4096):
    print(f"    list.append(mut wire, {literal(wire[at:at + 4096])})")
print("    take wire\n}")
