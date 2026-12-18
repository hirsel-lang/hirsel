use super::parity::parity_laws;

pub(super) fn held_words() {
    let token = r#"core v1
type t0 = scoped "Handle" { r: ptr(token region) }
sig g0 = () -> ()
inst n0 = app@1/main/token [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 field 0 : ptr(token region)
b0:
  live s0
  v0: ptr(token region) = region_open
  address a0
  store a0, v0
  ORDER
  dead s0
  return
}
"#;
    let slot = r#"core v1
type t0 = scoped "app@1/main/View" { p: ptr p0 }
pointee p0 = place u64
sig g0 = (u64) -> (u64)
inst n0 = app@1/main/view [] []
fn f0 = n0 g0 {
  slot s0 = u64
  slot s1 = t0
  slot s2 = u64
  addr a0 = s0 : u64
  addr a1 = s1 field 0 : ptr p0
  addr a2 = v3 : u64
  addr a3 = s2 : u64
  addr a4 = s1 field 0 : ptr p0
b0(v0: u64):
  live s0
  live s1
  live s2
  address a0
  address a1
  address a3
  address a4
  store a0, v0
  v1: ptr p0 = pointer a0
  store a1, v1
  store a3, v0
  v2: ptr p0 = pointer a3
  ORDER
  dead s1
  dead s2
  return v4
}
"#;
    let read = "v3: ptr p0 = read a1";
    let use_word = "address a2\n  v4: u64 = read a2";
    let stale = "dead s0";
    let get = "v1: ptr(token region) = read a0";
    parity_laws(&[
        (
            &token.replace("ORDER", &format!("{get}\n  region_close v0")),
            "",
        ),
        (
            &token.replace("ORDER", &format!("region_close v0\n  {get}")),
            "f0: b0: a0: reads a word that may hold a stale borrow",
        ),
        (
            &slot.replace("ORDER", &format!("{read}\n  {use_word}\n  {stale}")),
            "",
        ),
        (
            &slot.replace("ORDER", &format!("{stale}\n  {read}\n  {use_word}")),
            "f0: b0: a1: reads a word that may hold a stale borrow",
        ),
        (
            &slot.replace("ORDER", &format!("{read}\n  {stale}\n  {use_word}")),
            "f0: b0: v3: a borrow used where its place may have died",
        ),
        (
            &slot.replace(
                "ORDER",
                &format!("store a4, v2\n  {stale}\n  {read}\n  {use_word}"),
            ),
            "",
        ),
    ]);
}

pub(super) fn retag() {
    let case = r#"core v1
type t0 = own "app@1/main/Choice" | Off { } | On { x: u64 }
pointee p0 = place u64
sig g0 = (u64) -> (u64)
inst n0 = app@1/main/retag [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
  addr a1 = s0 case 1 0 : u64
  addr a2 = v1 : u64
b0(v0: u64):
  live s0
  address a0
  set_case a0, 1
  address a1
  store a1, v0
  v1: ptr p0 = pointer a1
  address a2
  ORDER
  dead s0
  return v2
}
"#;
    let read = "v2: u64 = read a2";
    let reset = "set_case a0, 0";
    parity_laws(&[
        (&case.replace("ORDER", &format!("{read}\n  {reset}")), ""),
        (
            &case.replace("ORDER", &format!("set_case a0, 1\n  {read}\n  {reset}")),
            "",
        ),
        (
            &case.replace("ORDER", &format!("{reset}\n  {read}")),
            "f0: b0: v1: a borrow used where its place may have died",
        ),
    ]);
}

pub(super) fn payload_authority() {
    let source = r#"core v1
type t0 = own "app@1/main/Data" { value: u64 }
type t1 = own "app@1/main/Holder" { item: rc t0 }
pointee p0 = node rc t0
sig g0 = (&mut t1, u64) -> ()
inst n0 = app@1/main/write [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v2 field 1 field 0 : u64
b0(v0: ptr(place t1), v1: u64):
  address a0
  v2: ptr p0 = read a0
  ORDER
  return
}
"#;
    let write = "address a1\n  store a1, v1";
    let guard = "v3: bool = try_unwrap v2 rc\n  branch v3, b1, b2\nb1:";
    let share = "v4: ptr p0 = share v2 rc";
    let release = "release v4 rc t0";
    let guarded =
        |work: &str| source.replace("ORDER", &format!("{guard}\n  {work}\n  return\nb2:"));
    let bad = "a1: a counted payload whose node may have another holder";
    let unique = guarded(write);
    let joined = source.replace("ORDER", &format!("{guard}\n  jump b2\nb2:\n  {write}"));
    let other = source.replace("ORDER", &format!("{guard}\n  return\nb2:\n  {write}"));
    parity_laws(&[
        (&source.replace("ORDER", write), &format!("f0: b0: {bad}")),
        (&unique, ""),
        (&other, &format!("f0: b2: {bad}")),
        (&joined, &format!("f0: b2: {bad}")),
        (
            &guarded(&format!("{share}\n  {write}\n  {release}")),
            &format!("f0: b1: {bad}"),
        ),
        (&guarded(&format!("{write}\n  {share}\n  {release}")), ""),
        (
            &source.replace("ORDER", write).replace(" rc ", " arc "),
            &format!("f0: b0: {bad}"),
        ),
        (&unique.replace(" rc", " arc"), ""),
    ]);

    let pointer = |work: &str| {
        guarded(&format!(
            "address a1\n  v4: ptr(place u64) = pointer a1\n  {work}"
        ))
        .replace("b0(v0:", "  addr a2 = v4 : u64\nb0(v0:")
    };
    let store = "address a2\n  store a2, v1";
    let shared = "v5: ptr p0 = share v2 rc";
    let reborrow = |work: &str| {
        let body = pointer(work)
            .replace("inst n0", "sig g1 = (borrow mut(place u64)) -> ()\ninst n0")
            .replace("fn f0", "inst n1 = app@1/main/edit [] []\nfn f0");
        format!("{body}fn f1 = n1 g1 extern\n")
    };
    let call = "call f1 g1 (v4)";
    let invalidated = |work: &str| format!("{shared}\n  {work}\n  release v5 rc t0");
    let through_edge = |before: &str| {
        pointer(&format!(
            "{before}jump b4(v4)\nb4(v6: ptr(place u64)):\n  {store}"
        ))
        .replace("a2 = v4", "a2 = v6")
        .replace("b2", "b3")
        .replace("b4", "b2")
    };
    let bad_address = "f0: b1: a2: a counted payload whose node may have another holder";
    let bad_arg = "f0: b1: v4: a counted payload whose node may have another holder";
    parity_laws(&[
        (&pointer(store), ""),
        (&pointer(&invalidated(store)), bad_address),
        (
            &pointer(&format!("{store}\n  {shared}\n  release v5 rc t0")),
            "",
        ),
        (&through_edge("").replace("v6", "v5"), ""),
        (
            &through_edge(&format!("{shared}\n  release v5 rc t0\n  ")),
            "f0: b2: a2: a counted payload whose node may have another holder",
        ),
        (&reborrow(call), ""),
        (&reborrow(&invalidated(call)), bad_arg),
        (
            &reborrow(&invalidated(call)).replace("borrow mut", "borrow view"),
            "",
        ),
    ]);
}

pub(super) fn view_authority() {
    let source = r#"core v1
type t0 = scoped "app@1/main/View" { word: ptr p0 }
pointee p0 = place u64
sig g0 = (&view t0, u64) -> ()
inst n0 = app@1/main/write [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v2 : u64
b0(v0: ptr(place t0), v1: u64):
  address a0
  v2: ptr p0 = read a0
  address a1
  store a1, v1
  return
}
"#;
    let edge = source.replace("v2 : u64", "v3 : u64").replace(
        "  address a1",
        "  jump b1(v2)\nb1(v3: ptr p0):\n  address a1",
    );
    parity_laws(&[
        (source, "f0: b0: a1: writes through shared storage"),
        (&source.replace("store a1, v1", "v3: u64 = read a1"), ""),
        (&source.replace("&view", "&mut"), ""),
        (&edge, "f0: b1: a1: writes through shared storage"),
        (&edge.replace("&view", "&mut"), ""),
    ]);
}

pub(super) fn copied_carrier() {
    // The mutable argument outlives both local slots. Replacing it
    // releases the hold, but ending either slot cannot do that.
    let src = r#"core v1
type t0 = scoped "Span" { data: view seq u64 }
inst n0 = core@1/m/probe [] []
sig g0 = (&mut t0) -> ()
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = t0
  addr a0 = s0 : t0
  addr a1 = s1 : t0
  addr a2 = v0 : t0
  addr a3 = a1 field 0 seq len : u64
b0(v0: ptr(place t0)):
  live s0
  live s1
  v1: u64 = const 8
  v2: ptr(storage seq u64), v3: u64 = alloc for seq u64 capacity v1 align 8 charge v1
  v4: ptr(storage seq u64) = const 0x0
  v5: bool = ne v2, v4
  branch v5, b1, b2
b1:
  address a0
  address a1
  address a2
  carrier a0 block v2, v1, v1
  copy a1, a0, whole
  ORDER
  dead s0
  dead s1
  return
b2:
  dead s0
  dead s1
  return
}
"#;
    let read = "address a3\n  v6: u64 = read a3";
    let free = "free v2 charge v1";
    let publish = "copy a2, a1, whole";
    let stale = "f0: b1: leaves a view of a block given up in a place the caller keeps";
    parity_laws(&[
        (&src.replace("ORDER", &format!("{read}\n  {free}")), ""),
        (
            &src.replace("ORDER", &format!("{free}\n  {read}")),
            "f0: b1: a3: reads a word that may hold a stale borrow",
        ),
        (&src.replace("ORDER", publish), ""),
        (
            &src.replace("ORDER", &format!("{publish}\n  {free}")),
            stale,
        ),
        (
            &src.replace("ORDER", &format!("{publish}\n  carrier a1 empty\n  {free}")),
            stale,
        ),
        (
            &src.replace("ORDER", &format!("{publish}\n  carrier a2 empty\n  {free}")),
            "",
        ),
        (
            &src.replace("ORDER", &format!("carrier a1 empty\n  {publish}\n  {free}")),
            "",
        ),
    ]);
}

pub(super) fn region_storage() {
    let src = r#"core v1
type t0 = scoped "Buffer" { data: mut seq u8 }
type t1 = scoped "View" { data: view seq u8 }
inst n0 = app@1/main/use_buffer [] []
sig g0 = () -> ()
fn f0 = n0 g0 {
  slot s0 = t0
  slot s1 = DST
  addr a0 = s0 : t0
  addr a1 = s1 : DST
  addr a2 = a0 field 0 deref byte v1 : u8
  addr a3 = a1 field 0 seq len : u64
b0:
  live s0
  live s1
  v0: u64 = const 8
  v1: u64 = const 0
  v2: ptr(token region) = region_open
  v3: ptr(storage seq u8), v4: u64, v5: u64 = alloc region v0 align 8 charge v0 in v2
  v6: ptr(storage seq u8) = const 0x0
  v7: bool = ne v3, v6
  branch v7, b1, b2
b1:
  address a0
  address a1
  carrier a0 block v3, v0, v0
  ORDER
  dead s0
  dead s1
  return
b2:
  region_close v2
  dead s0
  dead s1
  return
}
"#;
    let moved = "copy a1, a0, whole move";
    let len = "address a3\n  v8: u64 = read a3";
    let close = "region_close v2";
    let install = "carrier a1 block v3, v0, v0\n  region_close v2";
    let dst = src.replace("DST", "t0");
    let frozen = src.replace("DST", "t1");
    let before = format!("{moved}\n  {len}\n  {close}");
    let after = format!("{moved}\n  {close}\n  {len}");
    // The writer omits the unused byte address in the length cases.
    let stale = "f0: b1: a2: reads a word that may hold a stale borrow";
    let write = "address a2\n  v8: u8 = const 1\n  store a2, v8";
    parity_laws(&[
        (&dst.replace("ORDER", &before), ""),
        (&dst.replace("ORDER", &after), stale),
        (&frozen.replace("ORDER", &before), ""),
        (&frozen.replace("ORDER", &after), stale),
        (
            &dst.replace("ORDER", install),
            "f0: b1: v3: consumed where it may be consumed already",
        ),
        (
            &frozen.replace("ORDER", install),
            "f0: b1: v3: used where it may be consumed",
        ),
        (&dst.replace("ORDER", &format!("{write}\n  {close}")), ""),
        (
            &dst.replace("ORDER", &format!("{close}\n  {write}")),
            "f0: b1: a2: writes through a word that may hold a stale borrow",
        ),
    ]);
}

pub(super) fn region_result() {
    // Both region parameters have the same type. The installed storage
    // must depend on the exact parameter the result declaration names.
    let src = r#"core v1
type t0 = scoped "Buffer" { data: mut seq u8 }
type t1 = scoped "View" { data: view seq u8 }
pointee p0 = token region
sig g0 = (borrow view p0, borrow view p0) -> () dest RESULT KEEP
inst n0 = app@1/main/publish [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 : t0
  addr a1 = v0 : RESULT
b0(v0: ptr(place RESULT), v1: ptr(token region), v2: ptr(token region)):
  live s0
  address a0
  address a1
  v3: u64 = const 8
  v4: ptr(storage seq u8), v5: u64, v6: u64 = alloc region v3 align 8 charge v3 in v1
  v7: ptr(storage seq u8) = const 0x0
  v8: bool = ne v4, v7
  branch v8, b1, b2
b1:
  INSTALL
  dead s0
  return
b2:
  carrier a1 empty
  dead s0
  return
}
"#;
    let direct = src
        .replace("RESULT", "t0")
        .replace("INSTALL", "carrier a1 block v4, v3, v3");
    let moved = src.replace("RESULT", "t1").replace(
        "INSTALL",
        "carrier a0 block v4, v3, v3\n  copy a1, a0, whole move",
    );
    let ok = "keep (result from region 0)";
    let other = "keep (result from region 1)";
    let err = "f0: b1: leaves a borrow in a caller's place without a permitted origin";
    parity_laws(&[
        (&direct.replace("KEEP", ok), ""),
        (&direct.replace("KEEP", ""), err),
        (&direct.replace("KEEP", other), err),
        (&direct.replace("KEEP", other).replace("in v1", "in v2"), ""),
        (&moved.replace("KEEP", ok), ""),
        (&moved.replace("KEEP", ""), err),
        (&moved.replace("KEEP", other), err),
        (&moved.replace("KEEP", other).replace("in v1", "in v2"), ""),
        (
            &direct
                .replace("KEEP", "")
                .replace("block v4, v3, v3", "block v4, v3, v3\n  carrier a1 empty"),
            "",
        ),
        (
            &moved
                .replace("KEEP", "")
                .replace("copy a1", "carrier a0 empty\n  copy a1"),
            "",
        ),
    ]);
}
