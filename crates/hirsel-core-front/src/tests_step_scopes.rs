use crate::tests::program_inputs;
use crate::{Emitter, Program};
use hirsel_core_ir::decode::{DecodeBudget, DecodeLimits};
use hirsel_core_ir::wf;

#[test]
fn bound_steps_keeps_balanced_scopes_across_drops_maps_and_never_calls() {
    let (index, modules) = program_inputs(
        r#"
type Holder { items: List[u64] }

fn stop() -> Never {
    fail("stop")
}

fn checked(flag: bool) -> u64 {
    let r = bound steps 1000 {
        let mut h = Holder(items: list.new())
        list.push(mut h.items, 1u64)
        let mut m: Map[u64, u64] = map.new()
        let _ = map.insert(mut m, 1u64, 2u64)
        let got = map.get(m, 1u64)
        let mut s = string.with_capacity(4)
        let _ = string.fill_within(mut s, 'a', 2)
        if flag {
            stop()
        }
        match got {
            Some(v) => v + list.len(h.items) + list.len(string.as_bytes(s)),
            None => 0u64,
        }
    }
    match r {
        Ok(v) => v,
        Error(_) => 0u64,
    }
}
"#,
    );
    let program = Program::declare(&index, &modules);
    assert!(program.refusals.is_empty(), "{:?}", program.refusals);
    let f = program
        .fns
        .iter()
        .position(|f| f.path.0.name == "checked" && f.path.package_is("app", "1"))
        .unwrap();
    let mut emitter = Emitter::new();
    let check = program.check_lower(f, &mut emitter);
    assert!(
        check.refusals.is_empty() && check.gaps.is_empty(),
        "{check:?}"
    );
    emitter.seal();
    assert!(wf::metering::Checks::ADMISSION.scopes);
    wf::module(&emitter.module).unwrap();
    let budget = DecodeBudget::new(DecodeLimits {
        bytes: 4 << 30,
        members: 1 << 26,
        slots: 1 << 26,
        depth: hirsel_core_ir::decode::NESTING,
        deadline: None,
    });
    wf::metering_with_budget(&emitter.module, &budget.debit()).unwrap();
}
