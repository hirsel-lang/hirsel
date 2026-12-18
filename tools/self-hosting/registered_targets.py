"""Check target constants and resident reuse against both registered Linux shells."""
import io
import json
from pathlib import Path
import subprocess

from registered_shell import expect, standalone


def check_target_constants(compiler, x86, arm, work, arm_runner):
    target = Path("core/core/target.hirsel").read_bytes()
    source = b"""fn target_status() -> i64 {
    if target.os != (Linux : target.Os) { return 1 }
    if target.arch == (X86_64 : target.Arch) { return 42 }
    if target.arch == (Aarch64 : target.Arch) { return 43 }
    2
}
fn main() -> i64 { target_status() }
"""
    units = [("core.target", target), ("main", source)]
    names = [f"{name}:{len(text)}" for name, text in units]
    missing = subprocess.run([compiler, "standalone", *names], input=target + source, capture_output=True)
    expect(missing, 64, b"", b"missing --shell\n")
    forbidden = b'fn main() -> i64 { target.unsupported("absent") }\n'
    for shell, pin in (x86, arm):
        result = subprocess.run(
            [compiler, "standalone", "--shell", str(len(shell)), "--descriptor", pin,
             names[0], f"main:{len(forbidden)}"], input=shell + target + forbidden, capture_output=True)
        expect(result, 70, b"", b"main:1:38: `target.unsupported`: library call outside the native subset\n")
    native = standalone(compiler, x86, units, [], work / "target-x86")
    other = standalone(compiler, arm, units, [], work / "target-arm")
    expect(subprocess.run([native], capture_output=True), 42, b"")
    expect(subprocess.run([*arm_runner, other], capture_output=True), 43, b"")
    check_target_session(compiler, units, x86, arm, native, other, [])


def check_target_session(compiler, units, x86, arm, x86_image, arm_image, grants):
    """A refused foreign pin preserves the prior link. Switching target rebuilds every member."""
    requests = bytearray(b"session v1\n")
    expected = []
    for (shell, pin), foreign, image in ((x86, arm[1], x86_image), (arm, x86[1], arm_image),
                                          (x86, arm[1], x86_image)):
        payload = shell + b"".join(text for _, text in units)
        names = " ".join([*grants, *(f"{name}:{len(text)}" for name, text in units)])
        for descriptor, reuse in ((pin, False), (foreign, None), (pin, True)):
            header = (f"request standalone {len(payload)} --shell {len(shell)} "
                      f"--descriptor {descriptor} {names}\n")
            requests.extend(header.encode())
            requests.extend(payload)
            expected.append((image, reuse))
    result = subprocess.run([compiler], input=requests, capture_output=True)
    expect(result, 0, result.stdout)
    stream = io.BytesIO(result.stdout)
    for image, reuse in expected:
        verb, status, meta_size, body_size = stream.readline().split()
        meta = json.loads(stream.read(int(meta_size)))
        body = stream.read(int(body_size))
        if verb != b"response":
            raise SystemExit("invalid target session response")
        if reuse is None:
            if status != b"70" or body != b"standalone layout refused: shell descriptor differs from pin\n":
                raise SystemExit(f"foreign target pin passed or gave the wrong refusal: {meta}")
            continue
        if status != b"0" or body != image.read_bytes():
            raise SystemExit(f"resident and fresh target images differ for {image.name}: {meta}")
        counts = meta["compile"]
        if (counts["reused" if reuse else "compiled"] < 2 or counts["compiled" if reuse else "reused"]
                or meta["relink"] != ("repaired" if reuse else "full")):
            raise SystemExit(f"wrong reuse for {image.name}: {meta}")
    if stream.read():
        raise SystemExit("extra target session response")
