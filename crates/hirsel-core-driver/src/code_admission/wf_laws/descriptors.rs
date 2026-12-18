use super::parity::parity_laws;

pub(super) fn carriers() {
    let literal = r#"core v1
type t0 = scoped "Bytes" { data: seq u16 }
static d0 = align 2 hex 01020304
sig g0 = () -> ()
inst n0 = app@1/main/load [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
b0:
  live s0
  address a0
  carrier a0 static d0 len 2
  dead s0
  return
}
"#;
    let descriptor = literal
        .replace("seq u16", "seq u8")
        .replace(
            "address a0",
            "v0: ptr(descriptor g0) = descriptor f0, d0\n  address a0",
        )
        .replace("static d0 len 2", "descriptor_identity v0");
    let empty = literal.replace("static d0 len 2", "map_strong_empty");
    let block = literal
        .replace(
            "address a0",
            "v0: ptr(storage seq u8) = const 0x0\n  v1: u64 = const 0\n  address a0",
        )
        .replace("static d0 len 2", "block v0, v1, v1");
    let source = |from: &str, to: &str, op: &str| {
        format!(
            r#"core v1
type t0 = own "Input" {{ data: {from} }}
type t1 = scoped "Dest" {{ data: {to} }}
type t2 = own "Row" {{ n: u64, flag: bool }}
sig g0 = (&view t0) -> ()
inst n0 = app@1/main/select [] []
fn f0 = n0 g0 {{
  slot s0 = t1
  addr a0 = v0 : t0
  addr a1 = s0 : t1
b0(v0: ptr(place t0)):
  live s0
  address a0
  address a1
  v1: u64 = const 0
  carrier a1 {op}
  dead s0
  return
}}
"#
        )
    };
    let slice = |ty| source(ty, "view seq u8", "slice a0, v1, v1");
    let column = |field| {
        source(
            "columns t2",
            "view seq u64",
            &format!("column a0 field {field}"),
        )
    };
    let bad_length = "f0: b0: a0: carrier static length exceeds static d0";
    parity_laws(&[
        (&literal.replace("len 2", "len 3"), bad_length),
        (literal, ""),
        (
            &literal.replace("len 2", &format!("len {}", u64::MAX)),
            bad_length,
        ),
        (
            &literal.replace("seq u16", "map u64 u64"),
            "f0: b0: a0: carrier static requires a seq target",
        ),
        (
            &literal.replace("seq u16", "u64"),
            "f0: b0: a0: carrier target is not a carrier place",
        ),
        (
            &literal.replace("seq u16", "mut seq u16"),
            "f0: b0: a0: a region buffer requires a region block or an empty install",
        ),
        (
            &block,
            "f0: b0: v0: carrier block pointee does not match target a0",
        ),
        (
            &block.replace("v1: u64", "v1: u32"),
            "f0: b0: v1 is not Scalar(U64)",
        ),
        (
            &empty,
            "f0: b0: a0: carrier map_strong_empty requires a map target",
        ),
        (&empty.replace("seq u16", "map u64 u64"), ""),
        (&descriptor, ""),
        (
            &descriptor.replace("descriptor_identity", "descriptor_revision"),
            "",
        ),
        (
            &descriptor.replace("seq u8", "seq u16"),
            "f0: b0: a0: carrier descriptor requires seq u8",
        ),
        (
            &descriptor.replace(
                "ptr(descriptor g0) = descriptor f0, d0",
                "ptr(place u64) = const 0x0",
            ),
            "f0: b0: v0: carrier descriptor requires a descriptor pointer",
        ),
        (&slice("seq u8"), ""),
        (&slice("array 4 u8"), ""),
        (
            &slice("seq u16"),
            "f0: b0: a0: carrier slice source does not match target element type",
        ),
        (
            &slice("array 4 u16"),
            "f0: b0: a0: carrier slice source does not match target element type",
        ),
        (&column(0), ""),
        (
            &column(1),
            "f0: b0: a0: carrier column field 1 type does not match target",
        ),
        (&column(2), "f0: b0: a0: column field 2 out of range"),
        (
            &source("seq u64", "view seq u64", "column a0 field 0"),
            "f0: b0: a0: carrier column source is not a columns place",
        ),
        (&source("map u64 u64", "view seq u8", "map_groups a0"), ""),
        (
            &source("seq u8", "view seq u8", "map_groups a0"),
            "f0: b0: a0: carrier map_groups source is not a map place",
        ),
        (
            &source("map u64 u64", "view seq u16", "map_groups a0"),
            "f0: b0: a1: carrier map_groups requires seq u8",
        ),
        (
            &source("locator text", "view seq u8", "locator_window a0"),
            "",
        ),
        (
            &source("seq u8", "view seq u8", "locator_window a0"),
            "f0: b0: a0: locator_window requires a compact locator",
        ),
        (
            &source("locator text", "seq u8", "locator_window a0"),
            "f0: b0: a1: locator_window destination must be a read-only byte view",
        ),
        (&source("frozen_bytes", "view seq u8", "frozen_view a0"), ""),
        (
            &source("seq u8", "view seq u8", "frozen_view a0"),
            "f0: b0: a0: carrier frozen_view source is not a frozen_bytes place",
        ),
        (
            &source("frozen_bytes", "view seq u16", "frozen_view a0"),
            "f0: b0: a1: carrier frozen_view requires seq u8",
        ),
    ]);
}
