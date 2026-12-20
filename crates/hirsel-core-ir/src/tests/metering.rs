use super::*;

pub(super) mod repeat;

#[test]
pub(super) fn metering_requires_a_step_on_each_source_loop_path() {
    let source = r#"core v1
sig g0 = (bool) -> ()
inst n0 = sample@1/count/two [] []
fn f0 = n0 g0 {
b0(v0: bool):
  v1: u64 = const 0
  v2: u64 = const 2
  v3: u64 = const 1
  jump b1(v1)
b1(v4: u64):
  v5: bool = lt v4, v2
  branch v5, b2, b5
b2:
  v6: u64 = add v4, v3
  branch v0, b3, b4
b3:
  step
  jump b1(v6)
b4:
  jump b1(v6)
b5:
  return
}
"#;
    let missing = load("unpaid iteration", source);
    let result = wf::module_with_budget(&missing, &crate::decode::DecodeBudget::fixture().debit());
    assert!(matches!(result, Err(wf::Error::Invalid(_))), "{result:?}");
    let paid = source.replace("b4:\n  jump", "b4:\n  step\n  jump");
    wf::module(&load("paid iterations", &paid)).unwrap();
}

#[test]
pub(super) fn metering_requires_a_step_before_recursive_descent() {
    let source = r#"core v1
sig g0 = (u64) -> ()
inst n0 = sample@1/count/down [] []
fn f0 = n0 g0 {
b0(v0: u64):
  v1: u64 = const 0
  v2: bool = eq v0, v1
  branch v2, b2, b1
b1:
  v3: u64 = const 1
  v4: u64 = sub v0, v3
  call f0 g0 (v4)
  jump b2
b2:
  return
}
"#;
    let missing = load("unpaid call", source);
    let result = wf::module_with_budget(&missing, &crate::decode::DecodeBudget::fixture().debit());
    assert!(matches!(result, Err(wf::Error::Invalid(_))), "{result:?}");
    let paid = source.replace("  call f0", "  step\n  call f0");
    wf::module(&load("paid call", &paid)).unwrap();
}

#[test]
pub(super) fn sum_to_requires_its_user_loop_charge() {
    let sample = include_str!("../../samples/control.core");
    wf::module(&load("sum_to", sample)).unwrap();
    let unpaid = load("sum_to", &sample.replace("  step\n", ""));
    let result = wf::module_with_budget(&unpaid, &crate::decode::DecodeBudget::fixture().debit());
    assert!(matches!(result, Err(wf::Error::Invalid(_))), "{result:?}");
}

#[test]
pub(super) fn a_clear_consumes_one_successful_copy_precharge() {
    let source = r#"core v1
sig g0 = (borrow mut(storage seq u8), u64) -> ()
sig g1 = (u64, u64, u64) -> ()
sig g2 = (borrow mut(storage seq u8), borrow view(place u8), u64) -> ()
inst n0 = sample@1/count/clear [] []
fn f0 = n0 g0 {
  slot s0 = u8
  addr a0 = s0 : u8
b0(v0: ptr(storage seq u8), v1: u64):
  live s0
  address a0
  v4: ptr(place u8) = pointer a0
  v2: u64 = const 0
  v3: u64 = const 12
  call rt.work_steps g1 (v1, v3, v2)
  call rt.zero_bytes g2 (v0, v4, v1)
  dead s0
  return
}
"#;
    wf::metering_with_budget(
        &load("clear", source),
        &crate::decode::DecodeBudget::fixture().debit(),
    )
    .unwrap();
    for bad in [
        source.replace("  call rt.work_steps g1 (v1, v3, v2)\n", ""),
        source.replace(
            "  dead s0\n  return",
            "  call rt.zero_bytes g2 (v0, v4, v1)\n  dead s0\n  return",
        ),
        source.replace("(v1, v3, v2)", "(v2, v3, v2)"),
    ] {
        assert!(matches!(
            wf::metering_with_budget(
                &load("clear", &bad),
                &crate::decode::DecodeBudget::fixture().debit()
            ),
            Err(wf::Error::Invalid(_))
        ));
    }
}

#[test]
pub(super) fn metering_checks_mutual_calls_across_function_bodies() {
    let source = r#"core v1
sig g0 = (bool) -> ()
inst n0 = sample@1/count/first [] []
inst n1 = sample@1/count/second [] []
fn f0 = n0 g0 {
b0(v0: bool):
  branch v0, b1, b2
b1:
  v1: bool = const false
  call f1 g0 (v1)
  jump b2
b2:
  return
}
fn f1 = n1 g0 {
b0(v0: bool):
  call f0 g0 (v0)
  return
}
"#;
    let verify = |s: &str| {
        wf::metering_with_budget(
            &load("mutual calls", s),
            &crate::decode::DecodeBudget::fixture().debit(),
        )
    };
    assert!(matches!(verify(source), Err(wf::Error::Invalid(_))));
    verify(&source.replace("  call f0", "  step\n  call f0")).unwrap();
}

#[test]
pub(super) fn local_step_scopes_classify_drops_and_unreachable_precisely() {
    for (field, fallible) in [
        ("rc t0", true),
        ("arc t0", true),
        ("shared t0", true),
        ("ownfn g5", true),
        ("held", true),
        ("rc t2", false),
        ("arc t2", false),
        ("shared t2", false),
        ("seq t2", false),
        ("array 0 ownfn g5", false),
    ] {
        for (mode, param, cleanup, release) in [
            ("take", "t1", "drop a0 t1", "\n  drop a0 t1"),
            ("mut", "t3", "seq_truncate a0, v2 t1", ""),
        ] {
            let fixture = format!(
                r#"core v1
type t0 = resource "Fallible" drop f1 {{ value: u64 }}
type t1 = own "Holder" {{ inner: {field} }}
type t2 = own "Plain" {{ value: u64 }}
type t3 = own "Holders" {{ items: seq t1 }}
sig g0 = (&{mode} {param}) -> ()
sig g1 = (borrow mut(node t0)) -> ()
sig g2 = (u64) -> (bool, u64)
sig g3 = () -> ()
sig g4 = () -> (bool, u64)
sig g5 = (borrow view(token env)) -> ()
inst n0 = p@0/m/step_drop [] []
inst n1 = core@1/scope_test/Fallible.drop [] []
fn f0 = n0 g0 {{
  addr a0 = v0 : {param}
b0(v0: ptr(place {param})):
  step
  address a0
  v1: u64 = const 8
  v2: u64 = const 0
  v3: bool, v4: u64 = call rt.step_enter g2 (v1)
  branch v3, b1, b3
b1:
  {cleanup} fail b2
  call rt.step_leave g3 ()
  return
b2:
  v5: bool, v6: u64 = call rt.step_catch g4 ()
  branch v5, b4, b5
b3:{release}
  return
b4:
  return
b5:
  propagate
}}
fn f1 = n1 g1 {{
b0(v0: ptr(node t0)):
  raise unwrap
}}
"#,
            );
            let explicit = load("step scope explicit drop", &fixture);
            wf::metering_with_budget(&explicit, &crate::decode::DecodeBudget::fixture().debit())
                .unwrap_or_else(|e| panic!("{cleanup} {field}: {e}"));
            let implicit = fixture
                .replace(" fail b2", "")
                .replace(
                    "b2:\n  v5: bool, v6: u64 = call rt.step_catch g4 ()\n  branch v5, b4, b5\n",
                    "",
                )
                .replace("b4:\n  return\nb5:\n  propagate\n", "")
                .replace("b3", "b2");
            let implicit = load("step scope implicit drop", &implicit);
            let checked = wf::metering_with_budget(
                &implicit,
                &crate::decode::DecodeBudget::fixture().debit(),
            );
            if fallible {
                assert!(
                    matches!(checked, Err(wf::Error::Invalid(ref why)) if why.contains("unbalanced local step scope")),
                    "{cleanup} {field}: {checked:?}"
                );
            } else {
                checked.unwrap_or_else(|e| panic!("{cleanup} {field}: {e}"));
            }
        }
    }

    let unreachable_after_diverging_call = r#"core v1
sig g0 = () -> ()
sig g1 = (u64) -> (bool, u64)
sig g2 = () -> (bool, u64)
inst n0 = p@0/m/step_unreachable [] []
inst n1 = p@0/m/diverge [] []
fn f0 = n0 g0 {
b0:
  step
  v0: u64 = const 8
  v1: bool, v2: u64 = call rt.step_enter g1 (v0)
  branch v1, b1, b3
b1:
  call f1 g0 () fail b2
  unreachable
b2:
  v3: bool, v4: u64 = call rt.step_catch g2 ()
  branch v3, b3, b4
b3:
  return
b4:
  propagate
}
fn f1 = n1 g0 {
b0:
  raise unwrap
}
"#;
    let module = load("step scope unreachable", unreachable_after_diverging_call);
    wf::metering_with_budget(&module, &crate::decode::DecodeBudget::fixture().debit()).unwrap();
}

#[test]
pub(super) fn failure_drain_requires_a_non_null_carrier_and_bounded_index() {
    let source = r#"core v1
type t0 = own "sample@1/count/Element" { x: u64 }
type t1 = own "sample@1/count/List" { items: seq t0 }
type t2 = own "sample@1/count/Drain" { items: seq t0 }
sig g0 = (u64, &view t1) -> ()
sig g1 = (u64, u64, u64) -> ()
inst n0 = sample@1/count/drain [] []
fn f0 = n0 g0 {
  slot s0 = u64
  slot s1 = t2
  addr a0 = s0 : u64
  addr a1 = s1 : t2
  addr a2 = v1 field 0 seq len : u64
  addr a3 = a1 field 0 deref index v2 : t0
  addr a4 = v1 field 0 deref index v2 : t0
  addr a5 = a1 field 0 deref index v10 : t0
  addr a6 = a1 field 0 seq data : ptr(storage seq t0)
b0(v0: u64, v1: ptr(place t1)):
  live s0
  live s1
  address a0
  address a1
  v2: u64 = const 0
  store a0, v2
  address a2
  v14: u64 = read a2
  v15: bool = le v0, v14
  branch v15, b8, b7
b1:
  carrier a1 block v7, v0, v0
  address a3
  address a4
  call rt.work_steps g1 (v6, v3, v2) fail b6
  move a3, a4, elements v0
  raise bounds cleanup b2
b2:
  jump b3
b3:
  v10: u64 = read a0
  v11: bool = lt v10, v0
  branch v11, b4, b5
b4:
  address a5
  v12: u64 = const 1
  v13: u64 = wrapping_add v10, v12
  store a0, v13
  drop a5 t0
  jump b3
b5:
  address a6
  v16: ptr(storage seq t0) = take a6
  free v16 charge v6
  propagate
b6:
  address a6
  v17: ptr(storage seq t0) = take a6
  free v17 charge v6
  propagate
b7:
  return
b8:
  v3: u64 = const 12
  v4: ptr(storage seq t0) = const 0x0
  v5: u64 = held_size t0
  v6: u64 = mul v0, v5
  call rt.work_steps g1 (v6, v3, v2)
  v7: ptr(storage seq t0), v8: u64 = alloc for seq t0 capacity v0 align 8 charge v6
  v9: bool = ne v7, v4
  branch v9, b1, b7
}
"#;
    let verify = |s: &str| {
        wf::metering_with_budget(
            &load("failure drain", s),
            &crate::decode::DecodeBudget::fixture().debit(),
        )
    };
    verify(source).unwrap();
    for (refused, expected) in [
        (source.replace("lt v10, v0", "lt v10, v6"), "storage index"),
        (
            source.replace("branch v9, b1, b7", "branch v9, b7, b1"),
            "carrier block v7 not proven non-null",
        ),
    ] {
        let result = verify(&refused);
        assert!(
            matches!(result, Err(wf::Error::Invalid(ref e)) if e.contains(expected)),
            "expected `{expected}`, got {result:?} for:\n{refused}"
        );
    }
}
