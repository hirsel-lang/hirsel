//! Hostile-IR laws for the provenance checks (COREIR-POINTER-PROVENANCE): each
//! module is the smallest body an engine would run out of bounds, refused by
//! `wf::module`, beside a control that differs in one operand and is accepted.

use super::*;

fn refused(text: &str, expected: &str) {
    let err = wf::module(&parse(text).unwrap()).expect_err(expected);
    assert!(err.contains(expected), "{err}");
}

fn accepted(text: &str) {
    wf::module(&parse(text).unwrap()).expect("control module is well formed");
}

/// Bug (G-96 P0): a lent frame alloc's capacity sized the runtime link write at
/// `frame + round8(capacity × stride)`; nothing bounded it by the 152-byte slot.
/// The bound is the frame list's 128 bytes: 16 `u64` elements.
#[test]
pub(super) fn lent_frame_capacity_is_bounded_by_the_frame_slot() {
    let lent = "core v1
type t0 = own \"FrameBytes\" { w: array 19 u64 }
type t1 = scoped \"Buf\" { items: seq u64 }
sig g0 = () -> ()
pointee p0 = storage seq u64
inst n0 = p@0/m/lent [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
b0:
  live s0
  address a0
  v0: u64 = const CAP
  v1: u64 = const 128
  v2: ptr p0, v3: u64 = alloc for seq u64 capacity v0 align 8 charge v1 lent_frame a0
  dead s0
  return
}
";
    accepted(&lent.replace("CAP", "16"));
    refused(
        &lent.replace("CAP", "17"),
        "lent frame capacity v0 exceeds frame capacity 16",
    );
    refused(
        &lent.replace("CAP", "1000000"),
        "lent frame capacity v0 exceeds frame capacity 16",
    );
}

/// Bug (G-96 P0): a carrier over an unbounded lent frame block indexed past the
/// slot. The block's bound is its alloc capacity, so the alloc is the refusal.
#[test]
pub(super) fn lent_frame_carrier_index_cannot_pass_the_slot() {
    let lent = "core v1
type t0 = own \"FrameBytes\" { w: array 19 u64 }
type t1 = scoped \"Buf\" { items: seq u64 }
sig g0 = (u64) -> ()
pointee p0 = storage seq u64
inst n0 = p@0/m/lent [] []
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = t1
  addr a0 = s0 : t0
  addr a1 = s1 : t1
  addr a2 = s1 field 0 deref index v5 : u64
b0(v7: u64):
  live s0
  live s1
  address a0
  v0: u64 = const CAP
  v1: u64 = const 128
  v2: ptr p0, v3: u64 = alloc for seq u64 capacity v0 align 8 charge v1 lent_frame a0
  v4: ptr p0 = const 0x0
  v6: bool = ne v2, v4
  branch v6, b1, b2
b1:
  address a1
  carrier a1 block v2, v0, v0
  v5: u64 = const IDX
  address a2
  store a2, v7
  dead s1
  dead s0
  return
b2:
  dead s1
  dead s0
  return
}
";
    let control = lent.replace("CAP", "16").replace("IDX", "15");
    let err = wf::module(&parse(&control).unwrap())
        .err()
        .unwrap_or_default();
    assert!(!err.contains("frame capacity"), "{err}");
    let hostile = lent.replace("CAP", "1000000").replace("IDX", "999999");
    refused(&hostile, "lent frame capacity v0 exceeds frame capacity 16");
}

/// Bug (G-96 P1): an address derived from a storage `byte` address checked the
/// base step as a 1-byte access; the derived field of a 800-byte row then wrote
/// 792 bytes past the storage after only `v + 1 <= len`.
#[test]
pub(super) fn derived_address_keeps_the_byte_step_access_width() {
    let mut fields = String::new();
    for i in 0..100 {
        fields.push_str(&format!("{}f{i}: u64", if i == 0 { "" } else { ", " }));
    }
    let two_address = format!(
        "core v1
type t0 = own \"R\" {{ {fields} }}
type t1 = own \"Bytes\" {{ items: seq u8 }}
sig g0 = (&mut t1, u64, u64) -> ()
inst n0 = p@0/m/two [] []
fn f0 = n0 g0 {{
  addr a0 = v0 field 0 seq len : u64
  addr a1 = v0 field 0 deref byte v1 : t0
  addr a2 = a1 field FIELD : u64
b0(v0: ptr(place t1), v1: u64, v2: u64):
  address a0
  v3: u64 = read a0
  v4: u64 = const 800
  v5: u64 = add v1, v4 fail b3
  v6: bool = le v5, v3
  branch v6, b1, b2
b1:
  address a1
  address a2
  store a2, v2
  return
b2:
  return
b3:
  propagate
}}
"
    );
    accepted(&two_address.replace("FIELD", "99"));
    let unchecked = two_address
        .replace("v4: u64 = const 800", "v4: u64 = const 1")
        .replace("FIELD", "99");
    refused(
        &unchecked,
        "byte step v1 (size 800) not proven within carrier",
    );
}

/// Bug (G-96 P1): a `byte` step into a descriptor read any offset from it.
#[test]
pub(super) fn descriptor_byte_steps_are_refused() {
    let read = "core v1
static d0 = align 1 hex 6964
sig g0 = (u64) -> (u64)
pointee p0 = descriptor g0
inst n0 = p@0/m/id [] []
inst n1 = p@0/m/peek [] []
fn f0 = n0 g0 {
b0(v0: u64):
  return v0
}
fn f1 = n1 g0 {
  addr a0 = v1 byte v0 : u64
b0(v0: u64):
  v1: ptr p0 = descriptor f0, d0
  address a0
  v2: u64 = read a0
  return v2
}
";
    refused(read, "byte step into a descriptor");
}

/// Bug (G-96 P1): a `byte` step into a computed static read any offset from it.
#[test]
pub(super) fn computed_static_byte_steps_are_refused() {
    let read = "core v1
static d0 = computed u64 p@0/m/K
sig g0 = (u64) -> (u64)
pointee p0 = static d0
inst n0 = p@0/m/peek [] []
fn f0 = n0 g0 {
  addr a0 = v1 byte v0 : u64
b0(v0: u64):
  v1: ptr p0 = static d0
  address a0
  v2: u64 = read a0
  return v2
}
";
    refused(read, "byte step into a computed static");
}

/// Bug (G-96 P2): a store through a static carrier's storage wrote static data.
#[test]
pub(super) fn stores_through_a_static_carrier_are_refused() {
    let write = "core v1
type t0 = scoped \"Buf\" { items: seq u8 }
static d0 = align 1 hex 6869
sig g0 = () -> ()
inst n0 = p@0/m/poke [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
  addr a1 = s0 field 0 deref byte v0 : u8
b0:
  live s0
  address a0
  carrier a0 static d0 len 2
  v0: u64 = const 0
  v1: u8 = const 7
  address a1
  ACCESS
  dead s0
  return
}
";
    accepted(&write.replace("ACCESS", "v2: u8 = read a1"));
    refused(
        &write.replace("ACCESS", "store a1, v1"),
        "writes static carrier storage",
    );
}

/// Bug (G-96 P2): a slice of a static carrier has capacity `hi - lo`, so a store
/// proven within that capacity still wrote static data.
#[test]
pub(super) fn stores_through_a_slice_of_a_static_carrier_are_refused() {
    let write = "core v1
type t0 = scoped \"Buf\" { items: seq u8 }
static d0 = align 1 hex 6869
sig g0 = () -> ()
inst n0 = p@0/m/poke [] []
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = t0
  addr a0 = s0 : t0
  addr a1 = s1 : t0
  addr a2 = s1 field 0 deref byte v0 : u8
b0:
  live s0
  live s1
  address a0
  carrier a0 static d0 len 2
  v0: u64 = const 0
  v1: u8 = const 7
  v2: u64 = const 2
  address a1
  carrier a1 slice a0, v0, v2
  address a2
  ACCESS
  dead s1
  dead s0
  return
}
";
    accepted(&write.replace("ACCESS", "v3: u8 = read a2"));
    refused(
        &write.replace("ACCESS", "store a2, v1"),
        "writes static carrier storage",
    );
}

/// Bug (G-96 P2): a static carrier on one arm and an owned block on the other
/// still reach the store after the join: the static fact is a may-fact.
#[test]
pub(super) fn stores_through_a_maybe_static_carrier_are_refused() {
    let write = "core v1
type t0 = scoped \"Buf\" { items: seq u8 }
static d0 = align 1 hex 6869
sig g0 = (bool) -> ()
pointee p0 = storage seq u8
inst n0 = p@0/m/poke [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
  addr a1 = s0 field 0 deref byte v0 : u8
  addr a2 = s0 field 0 seq len : u64
b0(v9: bool):
  live s0
  address a0
  v0: u64 = const 0
  v1: u8 = const 7
  v2: u64 = const 2
  branch v9, b1, b2
b1:
  carrier a0 static d0 len 2
  jump b4
b2:
  v3: ptr p0, v4: u64 = alloc for seq u8 capacity v2 align 8 charge v2
  v5: ptr p0 = const 0x0
  v6: bool = ne v3, v5
  branch v6, b3, b7
b3:
  carrier a0 block v3, v2, v2
  jump b4
b4:
  address a2
  v7: u64 = read a2
  v8: bool = lt v0, v7
  branch v8, b5, b6
b5:
  address a1
  store a1, v1
  jump b6
b6:
  dead s0
  return
b7:
  dead s0
  raise unwrap
}
";
    refused(write, "writes static carrier storage");
}

/// Bug (provenance slice 5): a length read before the carrier is shortened no
/// longer bounds its storage.
#[test]
pub(super) fn length_read_before_a_shortening_store_does_not_bound_the_index() {
    let stale = "core v1
type t0 = own \"List\" { items: seq u64 }
sig g0 = (&mut t0, u64) -> (u64)
inst n0 = p@0/m/stale [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 seq len : u64
  addr a1 = v0 field 0 deref index v1 : u64
b0(v0: ptr(place t0), v1: u64):
  address a0
  v2: u64 = read a0
  v3: bool = lt v1, v2
  branch v3, b1, b2
b1:
  v4: u64 = const 0
  store a0, v4
  address a1
  v5: u64 = read a1
  return v5
b2:
  v6: u64 = const 0
  return v6
}
";
    refused(stale, "not proven below carrier length or capacity");
}

/// Bug (provenance slice 5): a length read before `grow` no longer bounds the
/// carrier's storage after it.
#[test]
pub(super) fn length_read_before_grow_does_not_bound_the_index() {
    let stale = "core v1
type t0 = own \"List\" { items: seq u64 }
sig g0 = (&mut t0, u64, u64) -> (u64)
pointee p0 = storage seq u64
inst n0 = p@0/m/stale [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 seq len : u64
  addr a1 = v0 field 0 deref index v1 : u64
  addr a2 = v0 : t0
b0(v0: ptr(place t0), v1: u64, v2: u64):
  address a0
  v3: u64 = read a0
  v4: bool = lt v1, v3
  branch v4, b1, b2
b1:
  GROW
  address a1
  v5: u64 = read a1
  return v5
b2:
  v6: u64 = const 0
  return v6
}
";
    accepted(&stale.replace("GROW", "v7: u64 = const 1\n  v8: u64 = const 2"));
    refused(
        &stale.replace(
            "GROW",
            "address a2\n  v7: ptr p0, v8: u64 = grow a2 align 8 charge v2 capacity v2 moved v3 refund v2",
        ),
        "not proven below carrier length or capacity",
    );
}
