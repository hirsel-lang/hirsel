use super::super::code_store::publication::law_module;
use super::*;
use crate::test_fixtures::admission::run_law;

// Fix expected refusals independently. Both verifiers see the same
// canonical body, including its writer-assigned local numbers.
fn oracle(source: &str, expected: &str, scratch: Option<[usize; 22]>) -> Vec<u8> {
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
    if let Some(peaks) = scratch {
        scratch_boundaries(decoded.module, peaks);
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
    let cases = run_law(module, *entry, law, &[1, 0, 0], &bodies);
    let cases = std::str::from_utf8(&cases).unwrap();
    let mut fields = cases.split_terminator('\0');
    let mut rejected = 0;
    for _ in 0..count {
        let source = fields.next().unwrap();
        let reason = fields.next().unwrap();
        let peaks = (law == "tests/scratch_budget")
            .then(|| std::array::from_fn(|_| fields.next().unwrap().parse().unwrap()));
        let raw = oracle(source, reason, peaks);
        rejected += usize::from(!reason.is_empty());
        bodies.extend(ObjectKind::Body.hash(&raw).0);
        bodies.extend((raw.len() as u64).to_le_bytes());
        bodies.extend(raw);
    }
    assert_eq!(rejected, refusals);
    let mut replies = Vec::new();
    let refused = (0..releases)
        .filter(|_| check_release(&mut fields, &mut replies))
        .count();
    assert_eq!(refused, invalid);
    if releases != 0 {
        replies.append(&mut bodies);
        bodies = replies;
    }
    assert_eq!(fields.next(), None);
    assert!(run_law(module, *entry, law, &[0, 0, 0], &bodies).is_empty());
}

fn scratch_boundaries(mut module: hirsel_core_ir::Module, peaks: [usize; 22]) {
    use hirsel_core_ir::decode::{DecodeBudget, DecodeLimit, DecodeLimits};
    use hirsel_core_ir::wf;
    assert_eq!(size_of::<hirsel_core_layout::Recipe>(), 328);
    assert_eq!(size_of::<hirsel_core_layout::FieldDrop>(), 40);
    assert_eq!(size_of::<Option<String>>(), 24);
    assert_eq!(size_of::<usize>(), 8);
    assert_eq!(size_of::<u32>() + size_of::<bool>(), 5);
    assert!(peaks.is_sorted_by(|a, b| a < b));
    assert_eq!(peaks[21], 8297);
    let budget = |bytes| {
        DecodeBudget::new(DecodeLimits {
            bytes,
            members: 4096,
            slots: 4096,
            depth: 32,
            deadline: None,
        })
    };
    for (i, total) in peaks.into_iter().enumerate() {
        if i == 15 {
            let external = module.functions[1].clone();
            assert!(external.body.is_none());
            module.functions.resize(1024, external);
        }
        let short = budget(total - 1);
        let result = wf::metering_with_budget(&module, &short.debit());
        let Err(wf::Error::Limit(DecodeLimit::Bytes { used, limit })) = result else {
            panic!("expected scratch limit at {total}, got {result:?}");
        };
        assert_eq!((used, limit), (total as u64, total as u64 - 1));
        assert_eq!(short.used_bytes(), 0);
    }
    let exact = budget(8297);
    wf::metering_with_budget(&module, &exact.debit()).unwrap();
    assert_eq!(exact.used_bytes(), 0);
}
