"""A derived codec run through Direct, with its bytes taken from the codec format by hand."""

import subprocess

from registered_shell import expect, standalone, std_sources


def check_codec_derivation(driver, compiler, kit, work):
    """Derive a record and a sum codec against the installed std.codec.

    The bytes follow std/api/codec.md's format by hand: integers little-endian at their width,
    String and Bytes as a u32 count then their bytes, a sum as its u32 declared index then its
    payload, a record or tuple as its fields in order. Tuples of any arity are codecs. A core sum
    derives as a program one does: launch_grant.Exec is GrantKind's index 13."""
    std = std_sources(driver)
    modules = {"crc64avro", "hex", "int", "key_sink", "list", "map", "result", "sha256", "string",
               "utf8"}
    units = [("std." + path.stem.partition("-")[0], path.read_bytes())
             for path in sorted(std.glob("*.hirsel"))
             if path.stem.partition("-")[0] in modules or path.stem.startswith("codec")]
    units.append(("main", rb"""type Point: codec {
    x: u64,
    label: String,
    tags: Bytes,
}

type Shape: codec = Dot | Circle(u32) | Box(Point)

type Grant: codec { kind: launch_grant.GrantKind, n: u8 }

type Context = (u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8, u8)

fn bytes_of(c: std.codec.Codec[Shape], s: Shape) -> Bytes {
    let mut out: Bytes = list.new()
    let Ok(()) = std.codec.encode(c, mut out, s) else { fail("encode") }
    out
}

pub fn main() -> Result[(), Exit] {
    let points: std.codec.Codec[Point] = std.codec.of()
    let shapes: std.codec.Codec[Shape] = std.codec.of()
    let point = b"\x07\x00\x00\x00\x00\x00\x00\x00\x02\x00\x00\x00ab\x02\x00\x00\x00\x01\x02"
    let mut out: Bytes = list.new()
    let Ok(()) = std.codec.encode(points, mut out, Point(x: 7, label: "ab", tags: b"\x01\x02")) else { fail("point") }
    assert(out == point)
    let Ok(back) = std.codec.decode(points, point) else { fail("decode point") }
    assert(back.x == 7 && back.label == "ab" && back.tags == b"\x01\x02")
    assert(bytes_of(shapes, Dot) == b"\x00\x00\x00\x00")
    assert(bytes_of(shapes, Circle(9)) == b"\x01\x00\x00\x00\x09\x00\x00\x00")
    let mut boxed: Bytes = b"\x02\x00\x00\x00"
    list.append(mut boxed, point)
    let Ok(shape) = std.codec.decode(shapes, boxed) else { fail("decode box") }
    assert(bytes_of(shapes, shape) == boxed)
    let Error(Invalid(0)) = std.codec.decode(shapes, b"\x03\x00\x00\x00") else { fail("tag") }
    let contexts: std.codec.Codec[Option[Context]] = std.codec.of()
    let context: Context = (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25)
    let wide = b"\x01\x00\x00\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19"
    let mut framed: Bytes = list.new()
    let Ok(()) = std.codec.encode(contexts, mut framed, Some(context)) else { fail("context") }
    assert(framed == wide)
    let Ok(Some(read)) = std.codec.decode(contexts, wide) else { fail("decode context") }
    assert(read.0 == 1 && read.12 == 13 && read.24 == 25)
    let grants: std.codec.Codec[Grant] = std.codec.of()
    let mut held: Bytes = list.new()
    let Ok(()) = std.codec.encode(grants, mut held, Grant(kind: launch_grant.Exec, n: 7)) else { fail("grant") }
    assert(held == b"\x0d\x00\x00\x00\x07")
    let Ok(grant) = std.codec.decode(grants, held) else { fail("decode grant") }
    assert(grant.kind == launch_grant.Exec && grant.n == 7)
    Error(Exit(status: 42))
}
"""))
    program = standalone(compiler, kit, units, [], work / "codec-derivation")
    expect(subprocess.run([program], capture_output=True), 42, b"")
