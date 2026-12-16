#[test]
fn wide_variant_moves_through_a_mutable_call() {
    let source = r#"
scoped type Packet { samples: Inline[u64, 64], scale: View[u64], label: Bytes, parts: Inline[Bytes, 2] }
scoped type Window { packet: Packet, weights: Inline[u64, 8] }

fn edit(mut input: Option[Packet], visit: scoped[view] fn(mut Window) -> u64) -> u64 {
    let Some(take p) = replace(mut input, None) else { fail("empty") }
    let mut w = Window(packet: take p, weights: [3; 8])
    let n = visit(mut w)
    let Window(packet: take q, ..) = take w
    input = Some(take q)
    n
}

pub fn run(n: u64) -> u64 {
    let mut input = Some(Packet(samples: [n; 64], scale: view n, label: clone(b"abc"), parts: [clone(b"a"), clone(b"bc")]))
    let answer = edit(mut input, scoped fn(mut w: Window) -> u64 {
        w.packet.samples[63u64] += w.weights[7u64]
        if w.packet.samples[0u64] == 0 { fail("callback") }
        w.packet.samples[63u64]
    })
    let Some(take p) = take input else { fail("lost") }
    assert(p.label == b"abc" && p.parts[1u64] == b"bc" && p.samples[63u64] == answer)
    answer + p.samples[0u64]
}
"#;
    let (mut program, names) = SourceProgram::lower(source, None);
    wf::module(&program).unwrap();
    let runs = [(names["run"], vec![5]), (names["run"], vec![0])];
    let reports: Vec<_> = runs
        .iter()
        .map(|(f, args)| eval::run(&program, *f, args, 1_000_000))
        .collect();
    assert_eq!(reports[0].outcome, Outcome::Returned(vec![13]));
    assert_eq!(reports[1].outcome, Outcome::Failed(vec!["Fail".into()]));
    assert!(reports.iter().all(|r| r.used == 0));
    for unit in &mut program.modules {
        for b in unit.functions.iter_mut().filter_map(|f| f.body.as_mut()) {
            extent::share_slots(b, &unit.signatures);
        }
    }
    let ir = program.llvm_texts(NATIVE, false, false).join("\n");
    let body = emitted_body(&ir, &hirsel_llvm::core::symbol(&program, names["edit"]));
    let copies: Vec<_> = body
        .lines()
        .filter(|l| l.contains("@llvm.memmove") || l.contains("@llvm.memcpy"))
        .collect();
    assert_eq!(copies.len(), 2, "{copies:?}");
    assert!(copies.iter().all(|l| l.contains("i64 592,")), "{copies:?}");
    for backend in [Backend::Cranelift, Backend::Llvm] {
        let engine = Engine {
            program: &program,
            backend,
        };
        execute_reports(&engine, &runs, true, 1_000_000, None, Some(&reports));
    }
}
