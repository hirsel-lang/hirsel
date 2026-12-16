use super::{Module, eval, residue};
use eval::Report;

pub(super) fn plan(m: &Module) -> Module {
    let mut specialized = m.clone();
    residue::specialize(&mut specialized, None);
    residue::version(&mut specialized);
    specialized
}

pub(super) fn agree(name: &str, run: &str, got: &Report, planned: &Report) {
    assert_eq!(
        planned.outcome, got.outcome,
        "{name}: {run}: planned outcome"
    );
    assert_eq!(planned.sites, got.sites, "{name}: {run}: planned sites");
    assert_eq!(planned.steps, got.steps, "{name}: {run}: planned steps");
    assert_eq!(
        planned.step_refusal, got.step_refusal,
        "{name}: {run}: planned refusal"
    );
    assert_eq!(planned.trace, got.trace, "{name}: {run}: planned cleanup");
    assert_eq!(planned.stdout, got.stdout, "{name}: {run}: planned stdout");
    assert_eq!(planned.stderr, got.stderr, "{name}: {run}: planned stderr");
}

#[test]
fn copy_and_count_preserve_the_prefix_refusal_and_slice() {
    use crate::{Core, Outcome, StepMeter, WorldInput, event, run_world};
    use hirsel_core_ir::FuncId;
    let checked =
        hirsel_core_ir::text::parse(include_str!("../../../hirsel-core-ir/samples/steps.core"))
            .unwrap();
    let planned = plan(&checked);
    for (phase, budget, prefix, site, slices) in [
        (0, 0, 99, Some(3), 0),
        (0, 1, 0, Some(10), 0),
        (0, 2, 1, Some(20), 0),
        (0, 6, 3, Some(20), 0),
        (0, 7, 3, None, 0),
        (0, 8, 3, None, 0),
        (65528, 70000, 3, None, 0),
        (65529, 70000, 3, None, 1),
        (65535, 70000, 3, None, 1),
    ] {
        let run = |module| {
            run_world(
                module,
                FuncId(10),
                &[phase, budget],
                1_000_000,
                WorldInput {
                    core: Core {
                        meter: Some(StepMeter { allowance: None }),
                        ..Core::default()
                    },
                    events: true,
                    ..WorldInput::default()
                },
            )
            .0
        };
        let original = run(&checked);
        let fused = run(&planned);
        assert_eq!(original.outcome, Outcome::Returned(vec![prefix]));
        assert_eq!(original.step_refusal.map(|a| a.start), site);
        assert_eq!(
            original
                .events
                .iter()
                .filter(|e| e.kind == event::STEP_SLICE)
                .count(),
            slices
        );
        agree(
            "fill and count",
            &format!("phase {phase}, budget {budget}"),
            &original,
            &fused,
        );
        assert_eq!(original.events, fused.events);
    }
}

#[test]
fn unbounded_room_stops_before_the_turn_even_across_a_scope() {
    let module = Module::default();
    let mut machine = eval::Machine::new(&module, vec![], 64, &eval::WorldInput::default());
    let mut task = machine.root_task(0);
    assert!(machine.step_room(&task, 65_535));
    assert!(!machine.step_room(&task, 65_536));
    machine.take_steps(&mut task, 65_530).unwrap();
    assert_eq!(task.slice_steps, 65_530);
    assert!(machine.step_enter(&mut task, 3).unwrap());
    assert!(!machine.step_room(&task, 3));
    machine.take_steps(&mut task, 2).unwrap();
    machine.step_leave(&mut task);
    assert_eq!(task.slice_steps, 65_532);
    assert!(machine.step_room(&task, 3));
    assert!(!machine.step_room(&task, 4));
}

fn with_events(module: &Module, function: u32, args: &[u64]) -> Report {
    eval::run_world(
        module,
        hirsel_core_ir::FuncId(function),
        args,
        1_000_000,
        eval::WorldInput {
            events: true,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn unbounded_counted_loop_and_bulk_tail_take_the_same_turns_after_planning() {
    use hirsel_core_ir::{Callee, RtOp, text};
    // Start the counted loop inside a turn. The partial last quantum of the
    // bulk charge counts too. The loop can finish exactly at the next turn.
    let source = include_str!("../../../hirsel-core-ir/samples/steps.core").replacen(
        "  jump b1(v1)",
        "  v6: u64 = const 262149\n  v7: u64 = const 2\n  call rt.work_steps g7 (v6, v7, v1)\n  jump b1(v1)",
        1,
    );
    let checked = text::parse(&source).unwrap();
    let planned = plan(&checked);
    assert!(
        planned.functions[0]
            .body
            .as_ref()
            .unwrap()
            .calls
            .iter()
            .any(|c| c.callee == Callee::Runtime(RtOp::StepRoom))
    );
    for (count, turns) in [(0, 1), (65_533, 1), (65_534, 2), (65_535, 2)] {
        let original = with_events(&checked, 0, &[count]);
        let optimized = with_events(&planned, 0, &[count]);
        assert_eq!(original.outcome, eval::Outcome::Returned(vec![count]));
        assert_eq!(original.steps, 65_538 + count);
        assert_eq!(
            original
                .events
                .iter()
                .filter(|e| e.kind == eval::event::STEP_SLICE)
                .count(),
            turns
        );
        agree("unbounded loop", &count.to_string(), &original, &optimized);
        assert_eq!(original.events, optimized.events);
    }
}

#[test]
fn turn_inside_unbounded_work_leaves_cancellation_for_the_checkpoint() {
    use eval::event::{CANCEL, CANCELLED, STEP_SLICE};
    let source = include_str!("../../../hirsel-core-ir/samples/custody.core")
        .replace(
            "pointee p0 =",
            "sig g14 = (borrow view p3) -> ()
sig g15 = (u64, u64, u64) -> ()
pointee p0 =",
        )
        .replacen(
            "  v10: u8, v11: ptr p4 = call rt.join",
            "  call rt.cancel g14 (v4)
  v10: u8, v11: ptr p4 = call rt.join",
            1,
        )
        .replace(
            "  call rt.check_cancel",
            "  v8: u64 = const 131072
  v9: u64 = const 0
  call rt.work_steps g15 (v8, v9, v9) fail b3
  step fail b3
  call rt.check_cancel",
        );
    let module = hirsel_core_ir::text::parse(&source).unwrap();
    hirsel_core_ir::wf::module(&module).unwrap();
    let report = with_events(&module, 2, &[7, 100]);
    assert_eq!(report.outcome, eval::Outcome::Returned(vec![2, 0, 0]));
    assert_eq!(report.steps, 131_073);
    assert_eq!(
        report
            .events
            .iter()
            .map(|e| e.kind)
            .filter(|&k| matches!(k, CANCEL | STEP_SLICE | CANCELLED))
            .collect::<Vec<_>>(),
        [CANCEL, STEP_SLICE, STEP_SLICE, CANCELLED]
    );
}
