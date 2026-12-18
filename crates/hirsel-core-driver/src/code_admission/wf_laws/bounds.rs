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
