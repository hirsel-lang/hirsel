use super::parity::parity_laws;

pub(super) fn writer_words() {
    let scalar = r#"core v1
pointee p0 = writer text
pointee p1 = token region
sig g0 = (borrow mut p0, borrow view p1, char, &mut bool) -> () keep (input 0 from region 1)
inst n0 = app@1/main/push [] []
fn f0 = n0 g0 {
  addr a0 = v3 : bool
b0(v0: ptr p0, v1: ptr p1, v2: char, v3: ptr(place bool)):
  address a0
  call rt.writer_scalar g0 (v0, v1, v2, &a0)
  return
}
"#;
    let push = scalar
        .replace(
            "pointee p0",
            "type t0 = scoped \"Input\" { data: view seq u8 }\npointee p0",
        )
        .replace(", char,", ", &view t0,")
        .replace("v2: char", "v2: ptr(place t0)")
        .replace("b0(v0:", "  addr a1 = v2 : t0\nb0(v0:")
        .replace(
            "call rt.writer_scalar",
            "address a1\n  call rt.writer_push[t0]",
        )
        .replace("v1, v2, &a0", "v1, &a1, &a0");
    let close = r#"core v1
pointee p0 = writer text
pointee p1 = token region
sig g0 = (own p0, borrow view p1, &mut bool, &mut u64, &mut u64) -> () keep (input 0 from region 1)
inst n0 = app@1/main/close [] []
fn f0 = n0 g0 {
  addr a0 = v2 : bool
  addr a1 = v3 : u64
  addr a2 = v4 : u64
b0(v0: ptr p0, v1: ptr p1, v2: ptr(place bool), v3: ptr(place u64), v4: ptr(place u64)):
  address a0
  address a1
  address a2
  call rt.writer_close_text g0 (v0, v1, &a0, &a1, &a2)
  return
}
"#;
    let leaf = close
        .replace("writer text", "writer u64")
        .replace("p1, &mut bool", "p1, &view u64, &mut bool")
        .replace(
            "v2: ptr(place bool)",
            "v5: ptr(place u64), v2: ptr(place bool)",
        )
        .replace("b0(v0:", "  addr a3 = v5 : u64\nb0(v0:")
        .replace(
            "call rt.writer_close_text",
            "address a3\n  call rt.writer_emit_u64",
        )
        .replace("v1, &a0", "v1, &a3, &a0");
    let sequence = close
        .replace("writer text", "writer indexed text")
        .replace(
            "pointee p0",
            "type t0 = own \"List\" { list: locator indexed text }\npointee p0",
        )
        .replace("writer_close_text", "writer_close_sequence[t0]");
    let lookup = r#"core v1
type t0 = scoped "MaybeText" | None { } | Some { text: view locator text }
sig g0 = (borrow view p0, borrow view p1) -> () dest t0 keep (result from region 1, input 0 from region 1)
pointee p0 = writer indexed text
pointee p1 = token region
inst n0 = app@1/main/last [] []
fn f0 = n0 g0 {
  addr a0 = v0 : t0
b0(v0: ptr(place t0), v1: ptr p0, v2: ptr p1):
  address a0
  call rt.writer_last[t0] g0 (&a0, v1, v2)
  return
}
"#;
    let completed = lookup
        .replace("p1) ->", "p1, u64) ->")
        .replace("ptr p1):", "ptr p1, v3: u64):")
        .replace("writer_last", "writer_completed")
        .replace("v1, v2)", "v1, v2, v3)");
    let wrong = "f0: b0: WriterScalar through another signature";
    let bad_push = "f0: b0: WriterPush { input: TypeId(0) } through another signature";
    let last = "f0: b0: WriterLast { output: TypeId(0) } through another signature";
    parity_laws(&[
        (&scalar.replace("char", "u32"), wrong),
        (scalar, ""),
        (&scalar.replace("borrow mut", "borrow view"), wrong),
        (&scalar.replace("writer text", "writer indexed text"), wrong),
        (&scalar.replace("&mut bool", "&view bool"), wrong),
        (&push, ""),
        (&push.replace("seq u8", "seq u16"), bad_push),
        (&push.replace("&view t0", "&mut t0"), bad_push),
        (close, ""),
        (
            &close.replace("own p0", "borrow mut p0"),
            "f0: b0: WriterCloseText through another signature",
        ),
        (&leaf, ""),
        (
            &leaf.replace("writer u64", "writer u32"),
            "f0: b0: WriterEmitLeaf(U64) through another signature",
        ),
        (&sequence, ""),
        (
            &sequence.replace("locator indexed text", "locator indexed u64"),
            "f0: b0: WriterCloseSequence { row: TypeId(0) } through another signature",
        ),
        (lookup, ""),
        (
            &lookup.replace("writer indexed text", "writer indexed u64"),
            last,
        ),
        (&lookup.replace("result from region 1, ", ""), last),
        (&lookup.replace("view locator", "locator"), last),
        (&completed, ""),
        (
            &completed.replace("writer indexed text", "writer indexed u64"),
            "f0: b0: WriterCompleted { output: TypeId(0) } through another signature",
        ),
    ]);
}
