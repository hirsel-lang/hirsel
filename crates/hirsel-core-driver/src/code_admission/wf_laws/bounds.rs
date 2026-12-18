use super::parity::parity_laws;

pub(super) fn inline_arrays() {
    let local = |steps: &str, ty: &str, offset: u64| {
        format!(
            r#"core v1
type t0 = own "app@1/main/Bytes" {{ tag: u64, bytes: array 16 u8 }}
sig g0 = () -> ()
inst n0 = app@1/main/at [] []
fn f0 = n0 g0 {{
  slot s0 = t0
  addr a0 = s0 field 1 {steps} v0 : {ty}
b0:
  live s0
  v0: u64 = const {offset}
  address a0
  dead s0
  return
}}
"#
        )
    };
    let nested = |i, j| {
        local("index", "u8", i)
            .replace("array 16 u8", "array 2 array 3 u8")
            .replace("index v0", "index v0 index v1")
            .replace("address a0", &format!("v1: u64 = const {j}\n  address a0"))
    };
    let caller = r#"core v1
type t0 = own "app@1/main/Bytes" { bytes: array 16 u8 }
sig g0 = (borrow mut(place t0), u64) -> ()
inst n0 = app@1/main/at [] []
fn f0 = n0 g0 {
  addr a0 = v0 index v1 : u8
b0(v0: ptr(place t0), v1: u64):
  v2: u64 = const 16
  v3: bool = lt v1, v2
  branch v3, b1, b2
b1:
  address a0
  return
b2:
  return
}
"#;
    let end = |len, op| {
        caller
            .replace("index v1 : u8", "byte v1 : u64")
            .replace(
                "v3: bool = lt v1, v2",
                &format!("v3: u64 = const {len}\n  v4: u64 = {op} v1, v3\n  v5: bool = le v4, v2"),
            )
            .replace("branch v3", "branch v5")
    };
    let index = "f0: b0: a0: index v0 not proven below inline array length 16";
    let bytes = "f0: b0: a0: byte step v0 not proven within inline byte array length 16";
    let range = "f0: b1: a0: byte step v1 not proven within inline byte array length 16";
    parity_laws(&[
        (&local("index", "u8", 16), index),
        (&local("index", "u8", 15), ""),
        (&local("index", "u8", u64::MAX), index),
        (&local("byte", "u64", 8), ""),
        (&local("byte", "u64", 9), bytes),
        (&local("byte", "u64", u64::MAX), bytes),
        (&local("byte", "u32", 12), ""),
        (&local("byte", "u32", 13), bytes),
        (&nested(1, 2), ""),
        (
            &nested(2, 0),
            "f0: b0: a0: index v0 not proven below inline array length 2",
        ),
        (
            &nested(0, 3),
            "f0: b0: a0: index v1 not proven below inline array length 3",
        ),
        (caller, ""),
        (
            &caller.replace("lt v1", "le v1"),
            "f0: b1: a0: index v1 not proven below inline array length 16",
        ),
        (&caller.replace("index v1", "byte v1"), ""),
        (&caller.replace("index v1 : u8", "byte v1 : u64"), range),
        (&end(8, "add"), ""),
        (&end(7, "add"), range),
        (&end(8, "wrapping_add"), range),
    ]);
}

pub(super) fn pointer_chains() {
    let pointer = r#"core v1
sig g0 = (borrow view(place u64)) -> ()
inst n0 = app@1/main/chain [] []
fn f0 = n0 g0 {
  addr a0 = v0 : u64
  addr a1 = v1 : u64
b0(v0: ptr(place u64)):
  address a0
  v1: ptr(place u64) = pointer a0
  address a1
  return
}
"#;
    parity_laws(&[
        (pointer, ""),
        (
            &pointer.replace("a0 = v0", "a0 = v1"),
            "f0: a0: cyclic pointer base",
        ),
    ]);
}

pub(super) fn byte_windows() {
    let literal = |at: u64, ty: &str| {
        format!(
            r#"core v1
static d0 = align 8 hex 000102030405060708090a0b0c0d0e0f
sig g0 = () -> ()
inst n0 = app@1/main/window [] []
fn f0 = n0 g0 {{
  addr a0 = v0 byte v1 : {ty}
b0:
  v0: ptr(static d0) = static d0
  v1: u64 = const {at}
  address a0
  return
}}
"#
        )
    };
    let forwarded = |at| {
        literal(at, "u32").replace("v0 byte", "v2 byte").replace(
            "  address a0",
            "  jump b1(v0)\nb1(v2: ptr(static d0)):\n  address a0",
        )
    };
    let checked = r#"core v1
static d0 = align 1 hex 000102030405060708090a0b0c0d0e0f
sig g0 = (u64) -> ()
inst n0 = app@1/main/window [] []
fn f0 = n0 g0 {
  addr a0 = v1 byte v0 : u64
b0(v0: u64):
  v1: ptr(static d0) = static d0
  v2: u64 = const 16
  v3: u64 = const 8
  v4: u64 = add v0, v3
  v5: bool = le v4, v2
  branch v5, b1, b2
b1:
  address a0
  return
b2:
  return
}
"#;
    let descriptor = literal(0, "u8").replace(
        "ptr(static d0) = static d0",
        "ptr(descriptor g0) = descriptor f0, d0",
    );
    let slice = |lo: u64, hi: u64| {
        format!(
            r#"core v1
type t0 = own "Input" {{ data: array 4 u8 }}
type t1 = scoped "Dest" {{ data: view seq u8 }}
sig g0 = (&view t0) -> ()
inst n0 = app@1/main/slice [] []
fn f0 = n0 g0 {{
  slot s0 = t1
  addr a0 = v0 : t0
  addr a1 = s0 : t1
b0(v0: ptr(place t0)):
  live s0
  address a0
  address a1
  v1: u64 = const {lo}
  v2: u64 = const {hi}
  carrier a1 slice a0, v1, v2
  dead s0
  return
}}
"#
        )
    };
    let extent = "f0: b0: a0: byte step v1 exceeds static d0 (16 bytes)";
    let end = "f0: b1: a0: byte step v0 exceeds static d0 (16 bytes)";
    let order = "f0: b0: a1: carrier slice lo v1 not proven <= hi v2";
    let high = "f0: b0: a1: carrier slice hi v2 exceeds array length 4";
    parity_laws(&[
        (&literal(9, "u64"), extent),
        (&literal(8, "u64"), ""),
        (&literal(16, "u8"), extent),
        (&literal(15, "u8"), ""),
        (&literal(u64::MAX, "u16"), extent),
        (
            &literal(0, "ptr(place u64)"),
            "f0: a0: non-plain byte step into static or descriptor",
        ),
        (&forwarded(12), ""),
        (
            &forwarded(13),
            "f0: b1: a0: byte step v1 exceeds static d0 (16 bytes)",
        ),
        (&descriptor, "f0: a0: byte step into a descriptor"),
        (checked, ""),
        (&checked.replace("const 8", "const 7"), end),
        (&checked.replace("add v0", "wrapping_add v0"), end),
        (&slice(0, 4), ""),
        (&slice(4, 4), ""),
        (&slice(4, 3), order),
        (&slice(1, 0), order),
        (&slice(6, 5), order),
        (&slice(0, 5), high),
        (&slice(4, u64::MAX), high),
    ]);
}
