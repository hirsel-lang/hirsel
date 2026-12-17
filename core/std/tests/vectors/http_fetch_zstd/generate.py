#!/usr/bin/env python3
"""Emit pinned HTTP zstd content-coding fixtures. --refresh ZSTD re-encodes with that CLI.

The frames come from the upstream facebook/zstd CLI (BSD-3-Clause), see NOTICE.md. Skippable
frames, the corrupted checksum, the widened window descriptor and the cuts are applied to
those bytes as RFC 8878 describes; each row records the outcome libzstd gives for it.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

CORPUS = Path(__file__).with_name("reference.json")
WORDS = (b"fetch ", b"window ", b"frame ", b"block ", b"literal ", b"match ", b"offset ",
         b"sequence ", b"huffman ", b"zstd ", b"checksum ", b"skippable ", b"\n", b"0123 ")

# Outcomes. Ok checks the decoded length and SHA-256. TooLarge allows at most `max` bytes out.
OK, TOO_LARGE, TRUNCATED, CHECKSUM, WINDOW = 0, 1, 2, 3, 4
# std.http_client.limits: max_window.
WINDOW_CAP = 8 << 20


def text(seed, n):
    """A deterministic word stream: Huffman literals, matches and repeat offsets."""
    out = bytearray()
    state = seed
    while len(out) < n:
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        out += WORDS[(state >> 33) % len(WORDS)]
        if (state >> 20) % 7 == 0:
            out += b"%d " % ((state >> 40) % 100000)
    return bytes(out[:n])


def run(tool, *flags, data, ok=True):
    done = subprocess.run([tool, *flags], input=data, capture_output=True)
    if ok and done.returncode != 0:
        raise SystemExit(f"{flags}: {done.stderr.decode()}")
    return done


def frame(tool, data, *flags):
    """One frame from stdin, so no content size and no single-segment flag."""
    return run(tool, "-q", "-c", *flags, data=data).stdout


def sized_frame(tool, data, *flags):
    """One frame with the content size declared, as when compressing a file."""
    return run(tool, "-q", "-c", f"--stream-size={len(data)}", *flags, data=data).stdout


def skippable(nibble, payload):
    return (0x184D2A50 | nibble).to_bytes(4, "little") + len(payload).to_bytes(4, "little") + payload


def window_of(wire):
    """RFC 8878 3.1.1.1: the window a non-single-segment frame asks for."""
    assert wire[:4] == bytes.fromhex("28b52ffd") and not wire[4] & 0x20
    exponent, mantissa = wire[5] >> 3, wire[5] & 7
    base = 1 << (10 + exponent)
    return base + base // 8 * mantissa


def decodes(tool, wire, cap):
    """libzstd with its window limit set to the HTTP default cap (--memory sets the exact size)."""
    return run(tool, "-q", "-dc", f"--memory={cap}", data=wire, ok=False)


def refresh(tool):
    rows = []

    def row(name, wire, outcome, plain=b"", asked=0, cap=32768):
        result = decodes(tool, wire, WINDOW_CAP)
        if outcome in (OK, TOO_LARGE):
            assert result.returncode == 0 and result.stdout == plain, name
        else:
            assert result.returncode != 0, name
        if outcome == WINDOW:
            # Within its own default limit libzstd decodes it: only the cap refuses.
            assert decodes(tool, wire, 1 << 30).stdout == plain, name
        rows.append({
            "name": name,
            "wire": wire.hex(),
            "outcome": outcome,
            "length": len(plain),
            "sha256": hashlib.sha256(plain).hexdigest(),
            "asked": asked,
            "max": cap,
        })

    a, b, c, d = text(1, 6000), text(2, 9000), text(3, 4000), text(4, 3000)
    multi = (frame(tool, a, "-1") + sized_frame(tool, b, "-19") + frame(tool, c, "--ultra", "-22", "--zstd=wlog=23")
             + frame(tool, d, "-3", "--no-check"))
    row("multi_frame", multi, OK, a + b + c + d)

    skip = (skippable(0, b"") + frame(tool, a, "-5") + skippable(0xF, text(5, 37))
            + sized_frame(tool, c, "-9") + skippable(7, b"\x28\xb5\x2f\xfd\x00"))
    row("skippable_frames", skip, OK, a + c)

    checked = frame(tool, b, "-3")
    row("checksum_mismatch", checked[:-1] + bytes([checked[-1] ^ 1]), CHECKSUM)

    at_cap = frame(tool, d, "--long=23")
    assert window_of(at_cap) == 8 << 20
    row("window_at_cap", at_cap, OK, d)
    over = frame(tool, d, "--long=24")
    assert window_of(over) == 16 << 20
    row("window_over_cap", over, WINDOW, d, asked=16 << 20)
    # One mantissa step above the cap: exponent 13, mantissa 1, 9 MiB.
    widened = at_cap[:5] + bytes([at_cap[5] | 1]) + at_cap[6:]
    assert window_of(widened) == 9 << 20
    row("window_step_over_cap", widened, WINDOW, d, asked=9 << 20)

    # The last block is compressed; cutting into it or into the checksum leaves no frame end.
    row("truncated_block", checked[: len(checked) // 2], TRUNCATED)
    row("truncated_checksum", checked[:-2], TRUNCATED)

    zeros = bytes(64 << 20)
    row("bomb_streamed", frame(tool, zeros, "-19"), TOO_LARGE, zeros)
    row("bomb_declared", sized_frame(tool, zeros, "-19"), TOO_LARGE, zeros)
    CORPUS.write_text(json.dumps(rows, indent=1) + "\n")


def emit():
    print("fn zstd_vectors() -> List[Vector] {")
    print("    let mut rows: List[Vector] = list.new()")
    for r in json.loads(CORPUS.read_text()):
        wire = "".join(r"\x" + r["wire"][i:i + 2] for i in range(0, len(r["wire"]), 2))
        digest = "".join(r"\x" + r["sha256"][i:i + 2] for i in range(0, 64, 2))
        print(f'    list.push(mut rows, Vector(name: "{r["name"]}", wire: b"{wire}", '
              f'outcome: {r["outcome"]}u8, length: {r["length"]}, sha256: b"{digest}", '
              f'asked: {r["asked"]}, max: {r["max"]}))')
    print("    take rows\n}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--refresh", metavar="ZSTD")
    tool = parser.parse_args().refresh
    if tool:
        refresh(tool)
    else:
        emit()
