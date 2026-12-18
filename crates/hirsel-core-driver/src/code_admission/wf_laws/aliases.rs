use super::parity::parity_laws;

pub(super) fn repeated_holder() {
    let source = r#"core v1
type t0 = own "Data" { value: u64 }
type t1 = own "Holder" { left: rc t0, right: rc t0 }
pointee p0 = node rc t0
sig g0 = (&mut t1, u64) -> ()
inst n0 = app@1/main/write [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v0 field 0 : ptr p0
  addr a2 = v3 field 1 field 0 : u64
b0(v0: ptr(place t1), v1: u64):
  address a0
  v2: ptr p0 = read a0
  address a1
  v3: ptr p0 = read a1
  v4: bool = try_unwrap v2 rc
  branch v4, b1, b2
b1:
  address a2
  store a2, v1
  return
b2:
  return
}
"#;
    let sibling = |body: &str| body.replace("a1 = v0 field 0", "a1 = v0 field 1");
    let share = |body: &str| {
        body.replace("address a2", "v5: ptr p0 = share v3 rc\n  address a2")
            .replace("store a2, v1", "store a2, v1\n  release v5 rc t0")
    };
    let first = source.replace("a2 = v3", "a2 = v2");
    let other = share(&sibling(&first))
        .replace("right: rc t0", "right: rc t2")
        .replace(
            "pointee p0 = node rc t0",
            "type t2 = own \"Other\" { value: u64 }\npointee p0 = node rc t0\npointee p1 = node rc t2",
        )
        .replace("field 1 : ptr p0", "field 1 : ptr p1")
        .replace("v3: ptr p0", "v3: ptr p1")
        .replace("v5: ptr p0", "v5: ptr p1")
        .replace("release v5 rc t0", "release v5 rc t2");
    let bad = "f0: b1: a2: a counted payload whose node may have another holder";
    parity_laws(&[
        (source, ""),
        (&sibling(source), bad),
        (&share(&first), bad),
        (&share(&sibling(&first)), bad),
        (&other, ""),
        (&share(source), bad),
        (&source.replace(" rc", " arc"), ""),
        (&share(&first).replace(" rc", " arc"), bad),
    ]);
}

pub(super) fn captured_words() {
    let write = r#"core v1
pointee p0 = place u64
type t0 = scoped "Env" { slot: view ptr p0 }
sig g0 = (borrow mut(place t0)) -> ()
inst n0 = app@1/main/use_env [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v2 : u64
b0(v0: ptr(place t0)):
  address a0
  v1: ptr p0 = read a0
  jump b1(v1)
b1(v2: ptr p0):
  address a1
  v3: u64 = const 9
  store a1, v3
  return
}
"#;
    let spill = r#"core v1
type t0 = own "Item" { x: u64 }
pointee p0 = place t0
type t1 = scoped "Env" { slot: view ptr p0 }
sig g0 = (borrow mut(place t1)) -> ()
sig g1 = (borrow mut p0) -> ()
inst n0 = app@1/main/spill [] []
inst n1 = app@1/main/mutate [] []
fn f0 = n0 g0 {
  slot s0 = ptr p0
  addr a0 = v0 field 0 : ptr p0
  addr a1 = s0 : ptr p0
b0(v0: ptr(place t1)):
  live s0
  address a0
  v1: ptr p0 = read a0
  address a1
  store a1, v1
  v2: ptr p0 = read a1
  call f1 g1 (v2)
  dead s0
  return
}
fn f1 = n1 g1 extern
"#;
    let copied = spill
        .replace("slot s0 = ptr p0", "slot s0 = ptr p0\n  slot s1 = ptr p0")
        .replace("b0(v0:", "  addr a2 = s1 : ptr p0\nb0(v0:")
        .replace(
            "v2: ptr p0 = read a1",
            "live s1\n  address a2\n  copy a2, a1, whole\n  v2: ptr p0 = read a2",
        )
        .replace("dead s0", "dead s1\n  dead s0");
    let writable = |body: &str| body.replace("view ptr p0", "borrow mut p0");
    let view = |body: &str| body.replace("g1 = (borrow mut", "g1 = (borrow view");
    let bad = "f0: v2: a mutable argument through a read-only capture";
    parity_laws(&[
        (&writable(write), ""),
        (write, "f0: b1: a1: writes through shared storage"),
        (&writable(spill), ""),
        (spill, bad),
        (&view(spill), ""),
        (&copied, bad),
        (&view(&copied), ""),
        (&writable(&copied), ""),
    ]);
}
