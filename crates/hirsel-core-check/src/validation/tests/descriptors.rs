use super::super::{admit, closed_ops};
use super::product;

#[test]
fn closed_descriptors_keep_their_body_but_never_authorize_spawn() {
    use hirsel_core_ir::{Callee, Inst, RtOp, TypeId};
    let (_store, p) = product(
        r#"fn propagate(take cs: Causes) -> u64 {
    let mut count: u64 = 0
    for _ in cs { count = count + 1 }
    if count > 0 { fail_causes(take cs) }
    count
}
@validate(check_input)
type Input { n: u64 }
fn check_input(p: Input, mut c: std.data.Check[Input]) -> () {
    let f: fn(take Causes) -> u64 = propagate
    let _ = f
}
"#,
    );
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    assert!(p.validation[0].digests.iter().all(Option::is_some));
    let target = hirsel_core_layout::BuildTarget::Native(crate::host::HOST_TARGET);
    let Ok((_, m, entry)) = p.joined(&p.validation[0].hook, target) else {
        panic!("missing hook");
    };
    admit(&m, entry).unwrap();
    let body = m.functions[entry.index()].body.as_ref().unwrap();
    let at = body
        .insts
        .iter()
        .position(|op| matches!(op, Inst::DescriptorRef { spawn: Some(_), .. }))
        .unwrap();
    let Inst::DescriptorRef {
        function,
        spawn: Some(types),
        ..
    } = body.insts[at]
    else {
        unreachable!()
    };
    let original = format!("{m:?}");
    closed_ops::lower(&m, entry).unwrap();
    assert_eq!(format!("{m:?}"), original);
    for change in 0..5 {
        let mut bad = m.clone();
        let body = bad.functions[entry.index()].body.as_mut().unwrap();
        let Inst::DescriptorRef {
            function,
            identity,
            spawn: Some(types),
            ..
        } = &mut body.insts[at]
        else {
            unreachable!()
        };
        match change {
            0 => types.x = TypeId(u32::MAX),
            1 => types.r = TypeId(u32::MAX),
            2 => *function = entry,
            3 => identity.0 = u32::MAX,
            _ => function.0 = u32::MAX,
        }
        assert!(closed_ops::lower(&bad, entry).is_err(), "change {change}");
    }
    let (x, r) = (types.x, types.r);
    for op in [
        RtOp::Spawn { x, r },
        RtOp::SpawnUnit { x, r },
        RtOp::SpawnUnitOn { x, r },
    ] {
        let mut bad = m.clone();
        // The wrapper is referenced but never called by the hook.
        bad.functions[function.index()].body.as_mut().unwrap().calls[0].callee =
            Callee::Runtime(op);
        let reason = admit(&bad, entry).unwrap_err();
        assert!(
            reason.starts_with(&format!("it reaches a granted authority ({op:?}), in ")),
            "{reason}"
        );
        assert!(
            reason.ends_with(" called by app@1/main/check_input"),
            "{reason}"
        );
    }
}
