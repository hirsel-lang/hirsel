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

pub(super) fn enclosing_holders() {
    let source = r#"core v1
type t0 = own "Data" { value: u64 }
type t1 = own "Holder" { item: rc t0 }
type t2 = own "Pair" { left: t1, right: t1 }
pointee p0 = node rc t0
sig g0 = (&mut t2, u64) -> ()
sig g1 = (&view t1) -> ()
inst n0 = app@1/main/update [] []
inst n1 = app@1/main/inspect [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 field 0 : ptr p0
  addr a1 = v0 field 0 : t1
  addr a2 = a1 field 0 : ptr p0
  addr a3 = v3 field 1 field 0 : u64
b0(v0: ptr(place t2), v1: u64):
  address a0
  v2: ptr p0 = read a0
  address a1
  address a2
  v3: ptr p0 = read a2
  v4: bool = try_unwrap v2 rc
  branch v4, b1, b2
b1:
  BEFORE
  address a3
  store a3, v1
  AFTER
  return
b2:
  return
}
fn f1 = n1 g1 extern
"#;
    let call = "call f1 g1 (&a1)";
    let before = |s: &str| s.replace("BEFORE", call).replace("AFTER", "");
    let after = |s: &str| s.replace("AFTER", call).replace("BEFORE", "");
    let sibling = |s: &str| s.replace("a1 = v0 field 0", "a1 = v0 field 1");
    let direct = source.replace("a3 = v3", "a3 = v2");
    let indirect = source
        .replace("a2 = a1", "a2 = v3")
        .replace("a3 = v3", "a3 = v4")
        .replace("address a2", "v3: ptr(place t1) = pointer a1\n  address a2")
        .replace("v3: ptr p0", "v4: ptr p0")
        .replace("v4: bool", "v5: bool")
        .replace("branch v4", "branch v5");
    let edge = source
        .replace("a3 = v3", "a3 = v5")
        .replace("branch v4, b1,", "branch v4, b1(v3),")
        .replace("b1:", "b1(v5: ptr p0):");
    let bad = "f0: b1: a3: a counted payload whose node may have another holder";
    parity_laws(&[
        (&before(&direct), bad),
        (&after(&direct), ""),
        (&before(&sibling(&direct)), ""),
        (&after(source), ""),
        (&after(&sibling(source)), bad),
        (&after(&indirect), ""),
        (&after(&sibling(&indirect)), bad),
        (&after(&edge), ""),
        (&after(&sibling(&edge)), bad),
        (&before(&edge), bad),
    ]);
}

pub(super) fn copied_fields() {
    let source = r#"core v1
type t0 = own "Item" { x: u64 }
pointee p0 = place t0
type t1 = scoped "Env" { slot: view ptr p0 }
type t2 = scoped "Pair" { a: ptr p0, b: ptr p0 }
sig g0 = (borrow mut(place t1), borrow mut p0) -> ()
sig g1 = (borrow mut p0) -> ()
inst n0 = app@1/main/copy [] []
inst n1 = app@1/main/change [] []
fn f0 = n0 g0 {
  slot s0 = t2
  slot s1 = t2
  addr a0 = v0 field 0 : ptr p0
  addr a1 = s0 : t2
  addr a2 = a1 field 0 : ptr p0
  addr a3 = a1 field 1 : ptr p0
  addr a4 = s1 : t2
  addr a5 = s1 field 0 : ptr p0
b0(v0: ptr(place t1), v1: ptr p0):
  live s0
  live s1
  address a0
  v2: ptr p0 = read a0
  address a1
  address a2
  address a3
  store a2, v2
  store a3, v1
  address a4
  copy a4, a1, whole
  address a5
  v3: ptr p0 = read a5
  call f1 g1 (v3)
  dead s1
  dead s0
  return
}
fn f1 = n1 g1 extern
"#;
    let sibling = |s: &str| s.replace("a5 = s1 field 0", "a5 = s1 field 1");
    let moved = source.replace("whole", "whole move");
    let reversed = source.replace(
        "store a2, v2\n  store a3, v1",
        "store a2, v1\n  store a3, v2",
    );
    let bad = "f0: v3: a mutable argument through a read-only capture";
    parity_laws(&[
        (source, bad),
        (&sibling(source), ""),
        (&moved, bad),
        (&sibling(&moved), ""),
        (&reversed, ""),
        (&sibling(&reversed), bad),
        (
            &source.replace("borrow mut p0) -> ()\ninst", "borrow view p0) -> ()\ninst"),
            "",
        ),
    ]);
}

pub(super) fn kept_capture() {
    let source = r#"core v1
type t0 = own "Item" { value: u64 }
pointee p0 = place t0
type t1 = scoped "Env" { cell: view ptr p0 }
type t2 = scoped "Out" { item: ptr p0 }
sig g0 = (borrow mut(place t1)) -> ()
sig g1 = (&view t0) -> () dest view t2 in (0)
sig g2 = (borrow mut p0) -> ()
inst n0 = app@1/main/use_env [] []
inst n1 = app@1/main/wrap [] []
inst n2 = app@1/main/write [] []
fn f0 = n0 g0 {
  slot s0 = t2
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v1 : t0
  addr a2 = s0 : t2
  addr a3 = a2 field 0 : ptr p0
b0(v0: ptr(place t1)):
  live s0
  address a0
  v1: ptr p0 = read a0
  address a1
  address a2
  call f1 g1 (&a2, &a1)
  address a3
  v2: ptr p0 = read a3
  call f2 g2 (v2)
  dead s0
  return
}
fn f1 = n1 g1 extern
fn f2 = n2 g2 extern
"#;
    let mutable = source.replace("view ptr p0", "borrow mut p0");
    let inspect = source.replace("g2 = (borrow mut", "g2 = (borrow view");
    let direct = r#"core v1
type t0 = own "Leaf" { n: u64 }
type t1 = own "Cell" { node: box t0 }
pointee p0 = place t1
type t2 = scoped "Env" { cell: view ptr p0 }
sig g0 = (&view t2) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v1 field 0 deref field 0 : u64
b0(v0: ptr(place t2)):
  address a0
  v1: ptr p0 = read a0
  address a1
  v2: u64 = const 9
  store a1, v2
  return
}
"#;
    let read = r#"core v1
type t0 = own "Leaf" { n: u64 }
type t1 = own "Cell" { node: box t0 }
pointee p0 = place t1
pointee p1 = node box t0
pointee p2 = place t0
type t2 = scoped "Env" { cell: view ptr p0 }
sig g0 = (&view t2) -> ()
sig g1 = (borrow mut p2) -> ()
inst n0 = app@1/main/f [] []
inst n1 = app@1/main/bump [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v1 field 0 : ptr p1
  addr a2 = v2 : t0
  addr a3 = v3 field 0 : u64
b0(v0: ptr(place t2)):
  address a0
  v1: ptr p0 = read a0
  address a1
  v2: ptr p1 = read a1
  address a2
  v3: ptr p2 = pointer a2
  address a3
  v4: u64 = const 7
  store a3, v4
  call f1 g1 (v3)
  return
}
fn f1 = n1 g1 extern
"#;
    let overwrite = r#"core v1
type t0 = own "Leaf" { n: u64 }
type t1 = own "Cell" { node: box t0 }
pointee p0 = place t1
pointee p1 = node box t0
type t2 = scoped "Env" { cell: view ptr p0 }
sig g0 = (&view t2) -> ()
inst n0 = app@1/main/f [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 : ptr p0
  addr a1 = v1 field 0 : ptr p1
b0(v0: ptr(place t2)):
  address a0
  v1: ptr p0 = read a0
  v2: ptr p1 = const 0x0
  address a1
  store a1, v2
  return
}
"#;
    parity_laws(&[
        (
            source,
            "f0: v2: a mutable argument through a read-only capture",
        ),
        (&mutable, ""),
        (&inspect, ""),
        (direct, ""),
        (read, ""),
        (overwrite, "f0: b0: a1: writes through shared storage"),
    ]);
}

pub(super) fn boxed_holders() {
    // The address through the loaded Box and the inline dereference
    // both select the same counted holder. Distinct boxes stay separate.
    let source = r#"core v1
type t0 = own "Data" { value: u64 }
type t1 = own "Holder" { item: rc t0 }
type t2 = own "Outer" { left: box t1, right: box t1 }
pointee p0 = node rc t0
pointee p1 = node box t1
sig g0 = (&mut t2, u64) -> ()
inst n0 = app@1/main/update [] []
fn f0 = n0 g0 {
  addr a0 = v0 field 0 deref field 0 : ptr p0
  addr a1 = v0 field 0 : ptr p1
  addr a2 = v3 field 0 : ptr p0
  addr a3 = v4 field 1 field 0 : u64
b0(v0: ptr(place t2), v1: u64):
  address a0
  v2: ptr p0 = read a0
  address a1
  v3: ptr p1 = read a1
  address a2
  v4: ptr p0 = read a2
  v5: bool = try_unwrap v2 rc
  branch v5, b1, b2
b1:
  address a3
  store a3, v1
  return
b2:
  return
}
"#;
    let sibling = |s: &str| s.replace("a1 = v0 field 0", "a1 = v0 field 1");
    let direct = source.replace("a2 = v3 field 0", "a2 = a1 deref field 0");
    let reverse = source
        .replace("a3 = v4", "a3 = v2")
        .replace("try_unwrap v2", "try_unwrap v4");
    let shared = source
        .replace("  address a3", "  v6: ptr p0 = share v2 rc\n  address a3")
        .replace("  store a3, v1", "  store a3, v1\n  release v6 rc t0");
    let bad = "f0: b1: a3: a counted payload whose node may have another holder";
    parity_laws(&[
        (source, ""),
        (&sibling(source), bad),
        (&direct, ""),
        (&sibling(&direct), bad),
        (&reverse, ""),
        (&sibling(&reverse), bad),
        (&shared, bad),
        (&source.replace(" rc", " arc"), ""),
        (&shared.replace(" rc", " arc"), bad),
    ]);
}
