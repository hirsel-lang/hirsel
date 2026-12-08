//! The hostile modules written whole: each breaks its rule as parsed.

/// One body: `v0: u64` and `v1: bool` enter, `b0` branches to `b1` or `b2`, both of
/// which return `v0`.
pub(super) const BRANCH: &str = "core v1
type t0 = own \"V\" | A { } | B { x: u64 }
sig g0 = (u64, bool) -> (u64)
inst n0 = p@0/m/f [] []
fn f0 = n0 g0 {
b0(v0: u64, v1: bool):
  branch v1, b1, b2
b1:
  return v0
b2:
  return v0
}
";

/// `b0` jumps to `b1(v2: u64)` with `v0`.
pub(super) const JUMP: &str = "core v1
sig g0 = (u64, bool) -> (u64)
inst n0 = p@0/m/f [] []
fn f0 = n0 g0 {
b0(v0: u64, v1: bool):
  jump b1(v0)
b1(v2: u64):
  return v2
}
";

/// A store into a counted node's count word.
pub(super) const COUNTED_WORD: &str = "core v1
type t0 = own \"D\" { v: u64 }
sig g0 = (ptr p0) -> ()
pointee p0 = node rc t0
inst n0 = p@0/m/f [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : u64
b0(v0: ptr p0):
  address a0
  v1: u64 = const 1
  store a0, v1
  return
}
";

/// A store into the place of a `view` parameter.
pub(super) const VIEW_WRITE: &str = "core v1
sig g0 = (&view u64) -> ()
inst n0 = p@0/m/f [] []
fn f0 = n0 g0 {
  addr a0 = v0 : u64
b0(v0: ptr(place u64)):
  address a0
  v1: u64 = const 1
  store a0, v1
  return
}
";

/// A sequence, a columns carrier, a compact row and a record in slots; the `u64`
/// sequence takes a column of `bool`s.
pub(super) const COLUMNS: &str = "core v1
type t0 = own \"Row\" { a: u64, b: bool }
type t1 = own \"Cols\" { c: columns t0 }
type t2 = own \"Seq\" { s: seq u64 }
type t3 = compact u16 \"C\" { x: u8 }
sig g0 = () -> ()
inst n0 = p@0/m/f [] []
fn f0 = n0 g0 {
  slot s0 = t2
  slot s1 = t1
  slot s2 = t3
  slot s3 = t0
  addr a0 = s0 : t2
  addr a1 = s1 : t1
  addr a2 = s2 : t3
  addr a3 = s3 : t0
b0:
  live s0
  live s1
  live s2
  live s3
  address a0
  address a1
  address a2
  address a3
  carrier a0 column a1 field 1
  return
}
";

/// An overflowing add anchored in core, in a body of another package.
pub(super) const CORE_ANCHOR: &str = "core v1
item i0 = core@1/m/f
sig g0 = (i32, i32) -> (i32)
inst n0 = p@0/m/f [] []
fn f0 = n0 g0 {
b0(v0: i32, v1: i32):
  v2: i32 = add v0, v1 at i0 0..1
  return v2
}
";

/// Lanes put and loaded at an inline array index (`a0`, `a2`) and at a byte of a
/// fixed place (`a1`, `a3`); `v7` points at a single byte.
pub(super) const PACKET: &str = "core v1
type t0 = own \"Bytes\" { words: array 32 u8 }
sig g0 = (u8, ptr(place u8)) -> (u8)
inst n0 = p@0/m/f [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 field 0 index v1 : u8
  addr a1 = s0 byte v9 : u8
  addr a2 = s0 field 0 index v10 : u8
  addr a3 = s0 byte v11 : u8
b0(v0: u8, v7: ptr(place u8)):
  v1: u64 = const 0
  v2: u64 = const 16
  v9: u64 = const 0
  v10: u64 = const 0
  v11: u64 = const 0
  v3: v16xu8 = simd splat v0
  live s0
  address a0
  put_lanes a0, v3, v2
  address a1
  put_lanes a1, v3, v2
  address a2
  v5: ptr(place u8) = pointer a2
  v6: v16xu8 = simd lanes v5
  address a3
  v12: ptr(place u8) = pointer a3
  v8: v16xu8 = simd lanes v12
  v4: u8 = read a0
  dead s0
  return v4
}
";
