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
