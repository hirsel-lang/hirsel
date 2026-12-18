use super::super::code_store::publication::law_module;
use super::*;

// Fix expected refusals independently. Both verifiers see the same
// canonical body, including its writer-assigned local numbers.
fn oracle(source: &str, expected: &str, scratch: bool) -> Vec<u8> {
    use hirsel_core_ir::{decode::DecodeBudget, text, wf};
    let module = text::parse(source).unwrap_or_else(|e| panic!("{}: {}", e.line, e.message));
    let positions = hirsel_core_ir::source::SourceMap::default();
    let (body, _) = normal::encode_with_annex(&module, FuncId(0), &positions.positions());
    let budget = DecodeBudget::fixture();
    let decoded = normal::decode(&body.bytes, &budget.debit()).unwrap();
    let result = wf::metering_with_budget(&decoded.module, &budget.debit());
    if expected.is_empty() {
        result.unwrap();
    } else {
        assert_eq!(result.unwrap_err().to_string(), expected, "{source}");
    }
    if scratch {
        scratch_boundaries(decoded.module);
    }
    body.bytes
}

pub(super) fn host_catalogue() {
    let law = "tests/host_catalogue";
    let program = law_module("", &["tests/body", law]);
    for group in hirsel_core_ir::HostOp::ALL.chunks(64) {
        let mut names = (group.len() as u64).to_le_bytes().to_vec();
        for op in group {
            for name in [op.name(), &format!("{op:?}")] {
                names.extend((name.len() as u64).to_le_bytes());
                names.extend(name.as_bytes());
            }
        }
        compare(law, &program, names, (group.len(), group.len()), (0, 0));
    }
}

pub(super) fn differential(law: &str, count: usize, refusals: usize) {
    let program = law_module("", &["tests/body", "tests/differential", law]);
    compare(law, &program, Vec::new(), (count, refusals), (0, 0));
}

// Each pair fixes (total, refused) independently for canonical bodies
// and the full releases read locally, over the socket or in strict mode.
pub(super) fn releases(law: &str, cases: (usize, usize), releases: (usize, usize)) {
    let program = law_module(
        "",
        &[
            "tests/body",
            "tests/resource_helpers",
            "tests/release_examples",
            law,
        ],
    );
    compare(law, &program, Vec::new(), cases, releases);
}

fn compare(
    law: &str,
    (module, entry): &(hirsel_core_ir::Module, FuncId),
    mut bodies: Vec<u8>,
    (count, refusals): (usize, usize),
    (releases, invalid): (usize, usize),
) {
    use hirsel_core_eval::{Outcome, run_stdio};
    let run = |generate: bool, input: &[u8]| {
        let report = run_stdio(
            module,
            *entry,
            &[generate.into(), 0, 0],
            32 << 20,
            input,
            None,
        );
        assert!(
            matches!(&report.outcome, Outcome::Returned(v) if v.as_slice() == [0]),
            "{law}: {:?}",
            report.outcome
        );
        String::from_utf8(report.stdout).unwrap()
    };
    let cases = run(true, &bodies);
    let mut fields = cases.split_terminator('\0');
    let mut rejected = 0;
    for _ in 0..count {
        let source = fields.next().unwrap();
        let reason = fields.next().unwrap();
        let raw = oracle(source, reason, law == "tests/scratch_budget");
        rejected += usize::from(!reason.is_empty());
        bodies.extend(ObjectKind::Body.hash(&raw).0);
        bodies.extend((raw.len() as u64).to_le_bytes());
        bodies.extend(raw);
    }
    assert_eq!(rejected, refusals);
    assert_eq!(
        (0..releases).filter(|_| check_release(&mut fields)).count(),
        invalid
    );
    assert_eq!(fields.next(), None);
    assert!(run(false, &bodies).is_empty());
}

fn scratch_boundaries(module: hirsel_core_ir::Module) {
    use hirsel_core_ir::decode::{DecodeBudget, DecodeLimit, DecodeLimits};
    use hirsel_core_ir::wf;
    // Name table, layout base, recipe, offsets and drop rows, layout
    // facts, pointees, runtime-only marks, signatures, colors and stack.
    let recipe = size_of::<hirsel_core_layout::Recipe>();
    let short = |module: &hirsel_core_ir::Module, total: usize| {
        let budget = DecodeBudget::new(DecodeLimits {
            bytes: total - 1,
            members: 4096,
            slots: 4096,
            depth: 32,
            deadline: None,
        });
        let result = wf::metering_with_budget(module, &budget.debit());
        let Err(wf::Error::Limit(DecodeLimit::Bytes { used, limit })) = result else {
            panic!("expected scratch limit at {total}, got {result:?}");
        };
        assert_eq!((used, limit), (total as u64, total as u64 - 1));
        assert_eq!(budget.used_bytes(), 0);
    };
    let mut total = 0;
    for charge in [32, 41, recipe, 56, 24, 32, 3, 96, 4, 16, 32] {
        total += charge;
        short(&module, total);
    }
    // Growing the signature stack releases its old allocation. The
    // next peaks are the address walk, disagreement, hops and path.
    total -= 16;
    total += size_of::<u32>() + size_of::<bool>();
    for charge in [
        120,
        size_of::<Option<String>>(),
        size_of::<usize>(),
        size_of::<usize>(),
    ] {
        total += charge;
        short(&module, total);
    }
    // Make graph storage dominate the structural peak. The extra rows
    // are extern declarations and have no blocks or work of their own.
    let mut graph = module;
    let external = graph.functions[1].clone();
    assert!(external.body.is_none());
    graph.functions.resize(1024, external);
    for total in [8192, 8240, 8256, 8264, 8288, 8289, 8297] {
        short(&graph, total);
    }
    let exact = DecodeBudget::new(DecodeLimits {
        bytes: 8297,
        members: 4096,
        slots: 4096,
        depth: 32,
        deadline: None,
    });
    wf::metering_with_budget(&graph, &exact.debit()).unwrap();
    assert_eq!(exact.used_bytes(), 0);
    assert_eq!(recipe, 328);
    assert_eq!(size_of::<hirsel_core_layout::FieldDrop>(), 40);
}
