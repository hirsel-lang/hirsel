"""Differential for a self-produced compiler, verified shell, format oracle and edited manifests."""
import argparse
from collections import Counter
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from registered_shell import expect

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import format_cases
from format_printer import printer_inputs, printer_pin, read_printer, verified_printer
from tools.compiler_cycle.producer import fresh_layout, Refused


def compare(program, oracle, path, mode, invalid=False):
    original = path.read_bytes()
    reference = subprocess.run([oracle, "--" + mode, path], capture_output=True)

    def invoke(data):
        args = [program] if mode == "data" else [program, mode]
        return subprocess.run(args, input=data, capture_output=True)

    if invalid:
        if reference.returncode != 1 or reference.stdout or not reference.stderr:
            raise SystemExit(f"missing oracle refusal for {path}: {reference}")
        expect(invoke(original), 65, b"")
        return
    if reference.returncode or reference.stderr or not reference.stdout:
        raise SystemExit(f"missing oracle output for {path}: {reference}")
    first = invoke(original)
    if first.returncode or first.stderr or first.stdout != reference.stdout:
        raise SystemExit(f"format difference for {path}: {first.returncode}, {first.stderr[:200]!r}")
    expect(invoke(first.stdout), 0, reference.stdout)


def source_files(project):
    files = subprocess.check_output(["git", "ls-files", "-z", "*.hirsel", "*.hcfg"]).decode().split("\0")[:-1]
    regular = [name for name in files if not Path(name).is_symlink()]
    for name, (mode, fixture) in format_cases.corpus(regular, lambda p: Path(p).read_bytes(), project).items():
        if name.endswith(".hirsel") and (not fixture or fixture[0] == "resource"):
            yield Path(name), mode


def source_check(program, oracle, sample, sources):
    cases = [
        b"fn f(){}\n/// doc\nfn g(){}",
        b"fn f(){} // hi\nfn g(){}",
        b"fn f(){return\n(x)}",
        b"clone[T](x: X[T]){X(v:clone(x.v))}",
        b"type K:key{id:u64}drop(k)noalloc{let _=k.id}",
        b"type R:codec{removed id:u64,removed:String,word:u8}",
        b"type S:codec=removed Missing(u8)|Here|removed Gone",
        b"type Renamed:codec was Old{current:u8 was previous}",
        b"fn f(x:Option[u8]){let None|Some(_)=x\n0}",
        b"fn f(){let mut take x:u64;x=1;'out:loop{break 'out x}}",
        b"fn f(){1 .0.1;1.25 .0.1}",
        b"type T= A|B\npkg fn x(){(1,)}",
        b"type Foo {x: // type\nList[u8]}",
        b"fn f(){g(// first\n(1,2,), // pair\n// next\n[3,4,], // last\n)}",
        b"fn f(){ a?=>|Ok( take  mut x)| g(x) }",
        b'fn f(){assert(ok(),"bad");a?=>Code(n);b?=> "missing";c?=>(x+1)}',
        b"fn f(){ g(value\n,\n// closer\n) }",
        b'type Row: codec { @wire("field name") field:u8 }',
        b'fn f(){p.f :: [ List[u8], u16, ](x)[0]; fs[i](x); G(x: f::[u8](1)); "\\(f::[u8](1):x)"}',
        b"type Shape = Point(u64,u64,)\nfn f(s:Shape){match s{Point((x,y,),z,)=>g([x;2],z)}}",
        *[b"fn f(){call(" + b"a" * 42 + b"," + b"b" * n + b")}" for n in (45, 46, 47)],
    ]
    bad = [b"fn unfinished(", b"fn f(){1 + }", b'fn f(){"unterminated}', b"fn f(){\xff}"]
    bad += [b"fn f(){'out:1}", b"fn f(){return 'out 1}", b"fn f(){let x; x=1}",
            b"fn f(){let _:u64}", b"fn f(){let (x,y):Pair}", b"bound Alias=unknown",
            b"type Row:codec{removed old:}", b"type Row:codec{old:String was}",
            b"type T:codec=removed Old(u8)|", b"fn f(){let None|=x}"]
    bad += [b"fn f(x:u64)->u64", b"pub clone(x: X){x}", b"clone(x: X)", b"clone(x: X){x+}",
            b"type X{}drop(x){x+}"]
    for raw in cases + bad:
        sample.write_bytes(raw)
        compare(program, oracle, sample, "source", raw in bad)
    headers = [
        b"pub fn f(x:u64)->u64",
        b"pub fn f[T](x:T)->T\npub fn g()->u8",
    ]
    bodies = [b"pub fn f(x:u64)->u64{x}", b"pub fn g()\n{}", b"pub const N:u64", b"type X{x:u8}"]
    for mode in ("signatures", "foreign"):
        for raw in headers + bodies:
            sample.write_bytes(raw)
            compare(program, oracle, sample, mode, mode == "foreign" and raw in bodies)
    for mode, raw in [("foreign", b"@test\npub fn f()"), ("foreign", b"fn f()"),
                      ("signatures", b"clone(x:X)"), ("signatures", b"@private_kernel\nfn f(){x+}")]:
        sample.write_bytes(raw)
        compare(program, oracle, sample, mode, True)
    checked = Counter()
    altered = 0
    for path, mode in sources:
        compare(program, oracle, path, mode)
        checked[mode] += 1
        raw = path.read_bytes()
        left = unindent(raw)
        if left != raw:
            sample.write_bytes(left)
            compare(program, oracle, sample, mode)
            altered += 1
    if not all(checked[mode] for mode in ("source", "signatures", "foreign")):
        raise SystemExit(f"missing source cohort: {checked}")
    print(f"Source format: {dict(checked)}, {altered} reindented, "
          f"{len(cases)} layouts, {len(bad)} refusals, 16 mode controls")


def unindent(raw):
    return b"\n".join(line.lstrip(b" \t") for line in raw.split(b"\n"))


def check(program, oracle, work, edits, sources):
    manifests = subprocess.check_output(["git", "ls-files", "-z", "*.hcfg"]).decode().split("\0")[:-1]
    if not manifests or not edits:
        raise SystemExit("expected tracked manifests and package-edit outputs")
    sample = work / "sample.hcfg"
    altered = 0
    for name in [*manifests, *edits]:
        path = Path(name)
        compare(program, oracle, path, "data")
        original = path.read_bytes()
        left_aligned = unindent(original)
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
    source_check(program, oracle, work / "sample.hirsel", sources)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--compiler-sha256", required=True)
    parser.add_argument("--shell-sha256", required=True)
    parser.add_argument("shell", type=Path)
    parser.add_argument("descriptor")
    parser.add_argument("oracle")
    parser.add_argument("edits", nargs="+", type=Path)
    parser.add_argument("--config-projections", type=Path, required=True,
                        help="Corpus projections from tools/self-hosting/config_export.py corpus")
    parser.add_argument("--config-projections-sha256", required=True)
    parser.add_argument("--output", type=Path, help="Keep the verified Direct printer at a new path")
    args = parser.parse_args()
    try:
        with format_cases.declared_projection(args.config_projections, args.config_projections_sha256) as project:
            sources = list(source_files(project))
    except (OSError, ValueError) as error:
        sys.exit(f"format_laws: {error}")
    with tempfile.TemporaryDirectory(dir=args.output.parent if args.output else None) as directory:
        shell = args.shell.read_bytes()
        if hashlib.sha256(shell).hexdigest() != args.shell_sha256:
            sys.exit("registered shell digest mismatch")
        units, inputs = printer_inputs(format_cases.ROOT)
        program = Path(directory) / "format"
        try:
            result = fresh_layout(args.compiler.absolute(), (shell, args.descriptor), units,
                                  program, expected_sha256=args.compiler_sha256)
            if result["rc"]:
                sys.exit(f"formatter layout failed ({result['rc']}): {result['stderr']}")
            image = read_printer(program)
            if hashlib.sha256(image).hexdigest() != result["candidate_sha256"]:
                sys.exit("formatter changed after layout")
            pin = printer_pin(inputs, image)
            with verified_printer(format_cases.ROOT, program, pin) as printer:
                check(printer, args.oracle, Path(directory), args.edits, sources)
            if args.output:
                os.link(program, args.output)
                print(f"Printer pin {pin}")
        except (OSError, ValueError, Refused) as error:
            sys.exit(f"format_laws: {error}")
