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
