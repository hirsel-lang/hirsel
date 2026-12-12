use crate::tests::program_inputs;
use crate::{Emitter, Program};
use hirsel_core_ir::wf;

#[test]
fn nested_probe_in_place_preserves_steps_and_pattern_loans() {
    let source = r#"
type Listener = Tcp(String) | Closed
type Outer = Wrap(Listener) | Empty

fn pick[T](a: Option[T], b: View[T]) -> Option[View[T]] in b {
    Some(b)
}

fn nested_probe_repro(mut listener: Listener) -> u64 {
    let chosen = match listener {
        Closed => None,
        Tcp(mut s) => {
            let v = pick(None, {
                let _ = view s
                view s
            })
            let checked: Option[View[String]] in listener = v
            checked
        },
    }
    match chosen {
        Some(s) => string.byte_len(s),
        None => 0u64,
    }
}

fn nested_escape_releases_outer_after_block(mut outer: Outer) -> u64 {
    let len = {
        let chosen = match outer {
            Empty => None,
            Wrap(mut listener) => match listener {
                Closed => None,
                Tcp(mut s) => Some(view s),
            },
        }
        match chosen {
            Some(s) => string.byte_len(s),
            None => 0u64,
        }
    }
    outer = Empty
    len
}

fn nested_escape_refuses_mutating_scrutinee_while_viewed(mut outer: Outer) -> u64 {
    let chosen = match outer {
        Empty => None,
        Wrap(mut listener) => match listener {
            Closed => None,
            Tcp(mut s) => Some(view s),
        },
    }
    outer = Empty
    match chosen {
        Some(s) => string.byte_len(s),
        None => 0u64,
    }
}
"#;
    let (index, modules) = program_inputs(source);
    let program = Program::declare(&index, &modules);
    assert!(
        program.refusals.is_empty() && program.gaps.is_empty(),
        "{:?} {:?}",
        program.refusals,
        program.gaps
    );
    let mut emitter = Emitter::new();
    for (f, fd) in program.fns.iter().enumerate() {
        if !fd.path.package_is("app", "1") {
            continue;
        }
        let check = program.check_lower(f, &mut emitter);
        if fd.path.0.name == "nested_escape_refuses_mutating_scrutinee_while_viewed" {
            let rules: Vec<_> = check.refusals.iter().map(|r| r.rule.as_str()).collect();
            assert_eq!(rules, vec!["OWN-10"], "{}: {check:?}", fd.path);
            assert!(check.gaps.is_empty(), "{}: {check:?}", fd.path);
        } else {
            assert!(
                check.refusals.is_empty() && check.gaps.is_empty(),
                "{}: {check:?}",
                fd.path
            );
        }
    }
    emitter.seal();
    wf::module(&emitter.module).unwrap();
}
