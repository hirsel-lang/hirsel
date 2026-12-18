"""Differential for a self-produced compiler, verified shell, format oracle and edited manifests."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import tempfile

import bootstrap
from registered_shell import expect, standalone


def compare(program, oracle, path, mode, invalid=False):
    original = path.read_bytes()
    reference = subprocess.run([oracle, "--" + mode, path], capture_output=True)

    def invoke(data):
        args = [program, "source"] if mode == "source" else [program]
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


def source_files():
    pins = Path("core/front/cases/ffi/pins")
    foreign = {pins / name for name in ("bad/native.hirsel", "both/left.hirsel", "right/native.hirsel")}
    for root in ("core/std", "core/front/cases", "core/programs/m1", "core/langarena"):
        for path in sorted(Path(root).rglob("*.hirsel")):
            if path not in foreign and not re.search(
                    rb"^[ \t]*//[ \t]*expect:[ \t]*(refuse|gap)(?:\s|$)", path.read_bytes(), re.M):
                yield path


def source_check(program, oracle, sample):
    cases = [
        b"fn f(){}\n/// doc\nfn g(){}",
        b"fn f(){} // hi\nfn g(){}",
        b"fn f(){return\n(x)}",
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
    for raw in cases + bad:
        sample.write_bytes(raw)
        compare(program, oracle, sample, "source", raw in bad)
    checked = altered = 0
    for path in source_files():
        compare(program, oracle, path, "source")
        checked += 1
        raw = path.read_bytes()
        left = unindent(raw)
        if left != raw:
            sample.write_bytes(left)
            compare(program, oracle, sample, "source")
            altered += 1
    if not checked:
        raise SystemExit("empty source corpus")
    print(f"Source format: {checked} files, {altered} reindented, "
          f"{len(cases)} layouts, {len(bad)} refusals")


def unindent(raw):
    return b"\n".join(line.lstrip(b" \t") for line in raw.split(b"\n"))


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
    source_check(program, oracle, work / "sample.hirsel")
    return program


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler")
    parser.add_argument("shell", type=Path)
    parser.add_argument("descriptor")
    parser.add_argument("oracle")
    parser.add_argument("edits", nargs="+", type=Path)
    parser.add_argument("--output", type=Path, help="Keep the verified Direct printer at a new path")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=args.output.parent if args.output else None) as directory:
        program = check(args.compiler, (args.shell.read_bytes(), args.descriptor), args.oracle,
                        Path(directory), args.edits)
        if args.output:
            os.link(program, args.output)
