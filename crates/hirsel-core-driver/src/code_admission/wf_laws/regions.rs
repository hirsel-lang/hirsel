use super::parity::parity_laws;

const ORIGIN: &str = "f0: b0: leaves a borrow in a caller's place without a permitted origin";

pub(super) fn call_results() {
    let forward = |replacement: &str, anchor: usize| {
        format!(
            r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
pointee p0 = token region
sig g0 = (borrow view p0, borrow view p0) -> () dest t0 keep (result from region {anchor})
sig g1 = (borrow view p0) -> () dest t0 keep (result from region 0)
inst n0 = app@1/main/forward [] []
inst n1 = app@1/main/fill [] []
fn f0 = n0 g0 {{
  slot s0 = ptr p0
  addr a0 = s0 : ptr p0
  addr a1 = v0 : t0
b0(v0: ptr(place t0), v1: ptr p0, v2: ptr p0):
  live s0
  address a0
  store a0, v1
  {replacement}
  v3: ptr p0 = read a0
  address a1
  call f1 g1 (&a1, v3)
  dead s0
  return
}}
fn f1 = n1 g1 extern
"#
        )
    };
    let pair = |field: usize| {
        format!(
            r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
type t1 = scoped "Pair" {{ left: t0, right: t0 }}
pointee p0 = token region
sig g0 = (borrow view p0) -> () dest t1 keep (result field {field} from region 0)
sig g1 = (borrow view p0) -> () dest t0 keep (result from region 0)
inst n0 = app@1/main/pair [] []
inst n1 = app@1/main/fill [] []
fn f0 = n0 g0 {{
  addr a0 = v0 field 0 : t0
  addr a1 = v0 field 1 : t0
b0(v0: ptr(place t1), v1: ptr p0):
  address a0
  address a1
  call f1 g1 (&a0, v1)
  carrier a1 empty
  return
}}
fn f1 = n1 g1 extern
"#
        )
    };
    let mutate = |anchor: &str| {
        format!(
            r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
pointee p0 = token region
sig g0 = (&mut t0, borrow view p0, u64) -> (){anchor}
sig g1 = (&mut t0, borrow view p0) -> () keep (0 from region 1)
sig g2 = (&mut t0) -> ()
inst n0 = app@1/main/caller [] []
inst n1 = app@1/main/fill [] []
inst n2 = app@1/main/maybe_change [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t0
b0(v0: ptr(place t0), v1: ptr p0, v2: u64):
  address a0
  call f1 g1 (&a0, v1)
  call f2 g2 (&a0)
  return
}}
fn f1 = n1 g1 extern
fn f2 = n2 g2 extern
"#
        )
    };
    let failed = |on_failure| {
        format!(
            r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
pointee p0 = token region
sig g0 = (&mut t0, borrow view p0) -> ()
sig g1 = (&mut t0, borrow view p0) -> () keep (0 from region 1)
inst n0 = app@1/main/caller [] []
inst n1 = app@1/main/fill [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t0
b0(v0: ptr(place t0), v1: ptr p0):
  address a0
  call f1 g1 (&a0, v1) fail b1
  carrier a0 empty
  return
b1:
  {on_failure}
  propagate
}}
fn f1 = n1 g1 extern
"#
        )
    };
    let retag = |tag| {
        format!(
            r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
type t1 = scoped "Maybe" | None {{ }} | Some {{ data: t0 }}
pointee p0 = token region
sig g0 = (borrow view p0) -> () dest t1
sig g1 = (borrow view p0) -> () dest t0 keep (result from region 0)
inst n0 = app@1/main/caller [] []
inst n1 = app@1/main/fill [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t1
  addr a1 = v0 case 1 0 : t0
b0(v0: ptr(place t1), v1: ptr p0):
  address a0
  set_case a0, 1
  address a1
  call f1 g1 (&a1, v1)
  set_case a0, {tag}
  return
}}
fn f1 = n1 g1 extern
"#
        )
    };
    let edge = |anchor| {
        forward("", anchor)
            .replace("address a1", "jump b1(v3)\nb1(v4: ptr p0):\n  address a1")
            .replace("(&a1, v3)", "(&a1, v4)")
    };
    let second = |field| {
        pair(field)
            .replace("(&a0, v1)", "(&a1, v1)")
            .replace("carrier a1 empty", "carrier a0 empty")
    };
    let other = "f0: b1: leaves a borrow in a caller's place without a permitted origin";
    parity_laws(&[
        (&forward("", 0), ""),
        (&forward("", 1), ORIGIN),
        (&forward("store a0, v2", 0), ORIGIN),
        (&forward("store a0, v2", 1), ""),
        (&edge(0), ""),
        (&edge(1), other),
        (&pair(0), ""),
        (&pair(1), ORIGIN),
        (&second(0), ORIGIN),
        (&second(1), ""),
        (&mutate(""), ORIGIN),
        (&mutate(" keep (0 from region 1)"), ""),
        (&failed(""), other),
        (&failed("carrier a0 empty"), ""),
        (&retag(0), ""),
        (&retag(1), ORIGIN),
    ]);
    // Re-spilling the loaded token must not make its temporary SSA
    // name a second, undeclared source.
    let again = |anchor| {
        forward("", anchor)
            .replace(
                "address a1",
                "store a0, v3\n  v4: ptr p0 = read a0\n  address a1",
            )
            .replace("(&a1, v3)", "(&a1, v4)")
    };
    let word = |anchor| {
        forward("", anchor)
            .replace("sig g1 = (borrow view p0)", "sig g1 = (&mut ptr p0)")
            .replace("(&a1, v3)", "(&a1, &a0)")
    };
    parity_laws(&[
        (&again(0), ""),
        (&again(1), ORIGIN),
        (&word(0), ""),
        (&word(1), ORIGIN),
    ]);
}

fn buffer_publication(transfer: &str, refill: &str, input: &str) -> String {
    format!(
        r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
type t1 = scoped "View" {{ data: view seq u8 }}
sig g0 = (&mut t0, borrow view(token region)) -> () dest t1 keep (result from region 1{input})
inst n0 = app@1/main/publish [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : t1
  addr a1 = v1 : t0
b0(v0: ptr(place t1), v1: ptr(place t0), v2: ptr(token region)):
  address a0
  address a1
  copy a0, a1, whole {transfer}
  {refill}
  return
}}
"#
    )
}

pub(super) fn input_regions() {
    let hole = |refill| {
        format!(
            r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
sig g0 = (&mut t0) -> ()
inst n0 = app@1/main/move [] []
fn f0 = n0 g0 {{
  slot s0 = t0
  addr a0 = v0 : t0
  addr a1 = s0 : t0
b0(v0: ptr(place t0)):
  live s0
  address a0
  address a1
  copy a1, a0, whole move
  {refill}
  dead s0
  return
}}
"#
        )
    };
    let witness = |witness: &str| {
        format!(
            r#"core v1
type t0 = scoped "Buffer" {{ data: mut seq u8 }}
type t1 = scoped "Window" {{ data: view seq u8 }}
pointee p0 = token region
sig g0 = (borrow view p0, borrow view p0) -> ()
sig g1 = (borrow view p0, &mut t0) -> () dest t1 keep (result from region 0, input 1 from region 0)
inst n0 = app@1/main/publish [] []
inst n1 = app@1/main/freeze [] []
fn f0 = n0 g0 {{
  slot s0 = t0
  slot s1 = t1
  addr a0 = s0 : t0
  addr a1 = s1 : t1
b0(v0: ptr p0, v1: ptr p0):
  live s0
  live s1
  address a0
  address a1
  v2: u64 = const 8
  v3: ptr(storage seq u8), v4: u64, v5: u64 = alloc region v2 align 8 charge v2 in v0
  v6: ptr(storage seq u8) = const 0x0
  v7: bool = ne v3, v6
  branch v7, b1, b2
b1:
  carrier a0 block v3, v2, v2
  call f1 g1 (&a1, {witness}, &a0)
  dead s1
  dead s0
  return
b2:
  carrier a1 empty
  dead s1
  dead s0
  return
}}
fn f1 = n1 g1 {{
  addr a0 = v2 : t0
  addr a1 = v0 : t1
b0(v0: ptr(place t1), v1: ptr p0, v2: ptr(place t0)):
  address a0
  address a1
  copy a1, a0, whole move
  carrier a0 empty
  return
}}
"#
        )
    };
    let nested = |anchor: &str| {
        format!(
            r#"core v1
type t0 = own "TextValue" {{ text: locator text }}
type t1 = own "Maybe" | None {{ }} | Some {{ value: t0 }}
type t2 = own "Wrapper" {{ inner: t1 }}
pointee p0 = token region
sig g0 = (&mut t2, borrow view p0, borrow view p0) -> () dest t2 keep ({anchor}input 0 from region 1)
inst n0 = app@1/main/forward [] []
fn f0 = n0 g0 {{
  slot s0 = t2
  addr a0 = v0 : t2
  addr a1 = v1 : t2
  addr a2 = s0 : t2
b0(v0: ptr(place t2), v1: ptr(place t2), v2: ptr p0, v3: ptr p0):
  live s0
  address a0
  address a1
  address a2
  copy a2, a1, whole
  copy a0, a2, whole
  dead s0
  return
}}
"#
        )
    };
    let input = ", input 0 from region 1";
    let moved = buffer_publication("move", "carrier a1 empty", input);
    let unbound = buffer_publication("move", "carrier a1 empty", "");
    parity_laws(&[
        (&moved, ""),
        (&unbound, ORIGIN),
        (&unbound.replace("&mut t0", "borrow mut(place t0)"), ORIGIN),
        (&buffer_publication("lend", "", input), ORIGIN),
        (&buffer_publication("lend", "carrier a0 empty", ""), ""),
        (
            &hole(""),
            "f0: b0: leaves the caller's region buffer parameter 0 unfilled",
        ),
        (&hole("carrier a0 empty"), ""),
        (&witness("v0"), ""),
        (
            &witness("v1"),
            "f0: b1: the argument holds storage from a different region witness",
        ),
        (&nested("result from region 1, "), ""),
        (&nested("result from region 2, "), ORIGIN),
        (&nested(""), ORIGIN),
    ]);
}
