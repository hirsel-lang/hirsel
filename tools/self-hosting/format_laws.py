"""Differential for a self-produced compiler, verified shell, format oracle and edited manifests."""
from pathlib import Path
import subprocess
import sys
import tempfile

import bootstrap
from registered_shell import expect, standalone


def compare(program, oracle, path, mode, invalid=False):
    original = path.read_bytes()
    reference = subprocess.run([oracle, "--" + mode, path], capture_output=True)

    def invoke(data):
        return subprocess.run([program], input=data, capture_output=True)

    if invalid:
        if reference.returncode != 1 or reference.stdout or not reference.stderr:
            raise SystemExit(f"missing oracle refusal for {path}: {reference}")
        expect(invoke(original), 65, b"")
        return
    if reference.returncode or reference.stderr or not reference.stdout:
        raise SystemExit(f"missing oracle output for {path}: {reference}")
    expect(invoke(original), 0, reference.stdout)
    expect(invoke(reference.stdout), 0, reference.stdout)


def check(compiler, kit, oracle, work, edits):
    units = [(name, path.read_bytes()) for path, name in bootstrap.package_units("compiler/hirsel-format")]
    units.append(("main", Path(__file__).with_suffix(".hirsel").read_bytes()))
    program = standalone(compiler, kit, units, [], work / "format")
    manifests = subprocess.check_output(["git", "ls-files", "-z", "*.hcfg"]).decode().split("\0")[:-1]
    if not manifests or not edits:
        raise SystemExit("expected tracked manifests and package-edit outputs")
    sample = work / "sample.hcfg"
    altered = 0
    for name in [*manifests, *edits]:
        path = Path(name)
        compare(program, oracle, path, "data")
        original = path.read_bytes()
        left_aligned = b"\n".join(line.lstrip(b" \t") for line in original.split(b"\n"))
        if left_aligned != original:
            sample.write_bytes(left_aligned)
            compare(program, oracle, sample, "data")
            altered += 1
    cases = [
        b"// head\npkg . Package (sources:[1,2], // sources\n)",
        b"a.B(n:-1,x:(3,),y:(4),z:[],pair:(1,2,),call:C(1,))",
        b"a.B(x: // value\n[// opener\n],y: C(1\n,\n// closer\n))",
        b"a.B(x:Some(C(label:\"" + b"x" * 100 + b"\"),))",
        *[('a.B(["' + '中' * n + '"])').encode() for n in (90, 91, 92)],
    ]
    bad = [b"", b"// empty", b";pkg.Package()", b"pkg.Package();", b"Package()", b"a.b.C()",
           b"a.B", b"a.B()\na.B()", b"const x: A = A()", b"a.B(", b"a.B(\xff)", b"a.B([1 2])"]
    for data in cases + bad:
        sample.write_bytes(data)
        compare(program, oracle, sample, "data", data in bad)
    print(f"Direct format: {len(manifests)} manifests, {len(edits)} edits, {altered} reindented, {len(cases)} layouts, "
          f"{len(bad)} refusals, {program.stat().st_size} bytes")


if __name__ == "__main__":
    compiler, shell, descriptor, oracle, *edits = sys.argv[1:]
    with tempfile.TemporaryDirectory() as directory:
        check(compiler, (Path(shell).read_bytes(), descriptor), oracle, Path(directory), edits)
