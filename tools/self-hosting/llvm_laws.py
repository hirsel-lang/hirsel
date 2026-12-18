"""Private conformance for a staged Hirsel entry, ordinary compiler and pinned LLVM worker."""
import argparse
import os
import signal
from hashlib import sha256
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile


def stage(root):
    """Build the printed package with the same compiler inputs as the ordinary root."""
    shutil.copytree("compiler", root)
    package = root / "hirsel-compiler"
    shutil.copyfile(Path(__file__).with_name("llvm_worker.hirsel"), package / "main.hirsel")
    manifest = package / "hirsel.hcfg"
    text = manifest.read_text()
    old = "grants: Some([Stdin, Stdout, Stderr])"
    if text.count(old) != 1:
        raise SystemExit("compiler root changed")
    manifest.write_text(text.replace(old, "grants: Some([Stdin, Stdout])"))
    print(package)


def digest(data):
    return sha256(data).digest()


def words(*values):
    return struct.pack(f"<{len(values)}Q", *values)


def invoke(cmd, data, status=0):
    result = subprocess.run(cmd, input=data, capture_output=True, env={})
    if result.returncode != status or result.stderr or bool(result.stdout) != (status == 0):
        raise SystemExit(f"{cmd[0]} expected {status}, got {result.returncode}, "
                         f"{len(result.stdout)} output bytes, {result.stderr[:512]!r}")
    return result.stdout


def pinned_worker(args, root):
    image = root / "indexed-worker"
    libs = root / "__indexed-worker__shared_libs_symlink_tree"
    libs.mkdir()
    implementation = sha256()
    for src, dst in [(args.worker, image),
                     (args.engine, libs / "libcrates_hirsel-llvm-lazy_bridge_engine.so"),
                     (args.llvm, libs / "libLLVM.so.23.1")]:
        shutil.copyfile(src, dst)
        dst.chmod(0o500)
        with dst.open("rb") as stream:
            h = sha256()
            for chunk in iter(lambda: stream.read(1 << 20), b""):
                h.update(chunk)
            implementation.update(h.digest())
    if implementation.hexdigest() != args.pin:
        raise SystemExit("LLVM provider pin mismatch")
    return image


def settings():
    def text(value):
        return words(len(value)) + value

    return (struct.pack("<IIBQ", 2, 16, 0, 1048576) + text(b"x86_64-unknown-linux-gnu")
            + text(b"x86-64") + text(b"+reserve-r15"))


def execute(root, clang, obj, delta):
    code = root / "module.o"
    code.write_bytes(obj)
    exe = root / "answer"
    caller = b"""
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t value, status; } Pair;
extern Pair f1(uint64_t);
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    Pair result = f1(strtoull(argv[1], NULL, 10));
    return fwrite(&result, sizeof(result), 1, stdout) != 1;
}
"""
    subprocess.run([clang, "--ld-path=" + str(clang.with_name("ld.lld")), "-no-pie", code,
                    "-x", "c", "-", "-o", exe], input=caller, check=True)
    for x, value, status in [(2, 2, 0), (35, 35 + delta, 0), (36, 36 + delta, 0), (2**64 - 1, 0, 1)]:
        if invoke([exe, str(x)], b"") != words(value, status):
            raise SystemExit(f"wrong answer for {x} + {delta}")
    print(f"add {delta}, input 35 -> {35 + delta}, overflow propagated, {len(obj)} bytes, {digest(obj).hex()}")


def check(args, root):
    for image in [args.producer, args.direct]:
        deps = subprocess.check_output(["readelf", "-d", image])
        if b"llvm" in deps.lower():
            raise SystemExit(f"unexpected engine dependency in {image}")
    source = (b"pub fn bump(x: u64) -> u64 { x + 7 }\n"
              b"pub fn transform(x: u64) -> u64 {\n    if x < 3 { return x }\n    bump(x)\n}\n")
    for mode, answer in [("check", b"accepted: 2 functions\n"), ("compile", b"compiled: 2 functions\n")]:
        if invoke([args.direct, mode], source) != answer:
            raise SystemExit(f"ordinary {mode} failed")
    print("ordinary check and Direct compile passed without the worker")
    worker = pinned_worker(args, root)

    def prepare(text, request, sequence, limit=1 << 20):
        identity = words(request, sequence, 1024, limit) + bytes.fromhex(args.pin) + digest(text)
        group = invoke([args.producer], b"\0" + identity + text)
        header = b"HLLVM001" + identity + settings()
        if not group.startswith(header):
            raise SystemExit("wrong producer binding")
        return header, group

    def send(header, packet, status=0, committed=None):
        key = digest(packet if committed is None else committed)
        return invoke([worker, digest(header).hex(), key.hex()], packet, status)

    def accept(packet, reply, status=0):
        return invoke([args.producer], b"\1" + words(len(packet)) + packet + reply, status)

    header, group = prepare(source, 7, 1)
    reply = send(header, group)
    obj = accept(group, reply)
    execute(root, args.clang, obj, 7)
    offset = len(header) + 8
    rows = list(struct.iter_unpack("<5Q", group[offset:]))
    if words(len(rows)) != group[offset-8:offset] or [row[0] for row in rows[:2]] != [21, 22]:
        raise SystemExit("missing context or unit")
    print(f"{len(rows)} operations including context and unit")

    def index(op, last=False):
        return [i for i, row in enumerate(rows) if row[0] == op][-1 if last else 0]

    def malformed(row, field, value, status=65):
        pos = offset + 40 * row + 8 * field
        changed = group[:pos] + words(value) + group[pos + 8:]
        if changed == group:
            raise SystemExit("unchanged negative control")
        send(header, changed, status)

    malformed(0, 1, 2)
    malformed(1, 1, 1)
    malformed(1, 3, 10)
    malformed(index(10), 2, 2**64 - 1)
    malformed(index(10), 2, index(10))
    malformed(index(10), 2, index(1))
    malformed(index(13), 4, index(7))
    malformed(index(13), 4, [i for i, row in enumerate(rows) if row[0] == 3][1])
    malformed(index(17, True), 2, index(8))
    malformed(index(14), 2, 2)
    malformed(index(9, True), 1, rows[index(9)][1])
    malformed(index(6), 0, 99)
    malformed(index(20), 4, 1)
    # A same-function pair from the success arm cannot dominate the error arm.
    malformed(index(15, True), 1, [i for i, row in enumerate(rows) if row[0] == 15][-2], 74)
    for pos in [8, 16, 24, 32, 40, 72, 104, 108, 112, 113, 129]:
        altered = bytearray(group)
        altered[pos] ^= 1
        send(header, altered, 65)
        if pos >= 104:
            send(altered[:len(header)], altered, 65)
    send(header, group, 65, committed=group + b"x")
    send(header, group[:-1], 65)
    send(header, group + b"x", 65)
    send(header, header + words(len(rows) - 1) + group[offset:-40], 65)
    small, short = prepare(source, 8, 1, len(obj) - 1)
    send(small, short, 74)
    reader, writer = os.pipe()
    os.close(reader)
    with os.fdopen(writer, "wb") as lost:
        dropped = subprocess.run([worker, digest(header).hex(), digest(group).hex()],
                                 input=group, stdout=lost, stderr=subprocess.PIPE, env={})
    if dropped.returncode not in (-signal.SIGPIPE, 74) or dropped.stderr:
        raise SystemExit("lost reply was reported as delivered")
    for pos in (0, 16, 18):
        wrong = bytearray(obj)
        wrong[pos] ^= 1
        accept(group, reply[:40] + digest(wrong) + wrong, 65)
    for incomplete in [b"", reply[:71], reply[:-1], reply + b"x", reply[:-1] + bytes([reply[-1] ^ 1])]:
        accept(group, incomplete, 65)
    other, edited = prepare(source.replace(b"+ 7", b"+ 9"), 9, 2)
    send(other, group, 65)
    accept(edited, reply, 65)
    execute(root, args.clang, accept(edited, send(other, edited)), 9)
    again, restored = prepare(source, 10, 3)
    accept(restored, reply, 65)
    if accept(restored, send(again, restored)) != obj:
        raise SystemExit("restored input changed after lost group")
    print("binding, malformed rows, short output, lost group, stale reply and restoration passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("stage").add_argument("root", type=Path)
    run = commands.add_parser("run")
    for name in ("producer", "direct", "worker", "engine", "llvm", "clang"):
        run.add_argument("--" + name, required=True, type=Path)
    run.add_argument("--pin", required=True, help="SHA-256 of the three raw worker, engine and LLVM SHA-256 digests")
    args = parser.parse_args()
    if args.command == "stage":
        stage(args.root)
    else:
        with tempfile.TemporaryDirectory(dir=args.producer.parent) as tmp:
            check(args, Path(tmp))
