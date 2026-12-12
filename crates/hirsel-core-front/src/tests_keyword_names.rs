use crate::tests::program_inputs;
use crate::{Emitter, Program};
use hirsel_core_eval as eval;
use hirsel_core_ir::wf;

#[test]
fn reserved_keywords_work_as_record_fields() {
    let (index, modules) = program_inputs(
        "type Row { bytes: u64, region: u64 }
         fn amount(bytes count: u64) -> u64 { count }
         fn read() -> u64 {
             let row = Row(bytes: amount(bytes bytes[u64]), region: 2)
             let from_fields = (row.bytes, row.region)
             let Row(bytes: size, region: code) = row
             1000 * from_fields.0 + 100 * from_fields.1 + 10 * size + code
         }",
    );
    let program = Program::declare(&index, &modules);
    assert!(program.refusals.is_empty(), "{:?}", program.refusals);
    let function = |name| {
        program
            .fns
            .iter()
            .position(|f| f.path.package_is("app", "1") && f.path.0.name == name)
            .unwrap()
    };
    let mut emitter = Emitter::new();
    let amount = program.check_lower(function("amount"), &mut emitter);
    assert!(
        amount.refusals.is_empty() && amount.gaps.is_empty(),
        "{amount:?}"
    );
    let check = program.check_lower(function("read"), &mut emitter);
    assert!(
        check.refusals.is_empty() && check.gaps.is_empty(),
        "{check:?}"
    );
    emitter.seal();
    wf::module(&emitter.module).unwrap();
    assert_eq!(
        eval::run(&emitter.module, check.function.unwrap(), &[], 10_000).outcome,
        eval::Outcome::Returned(vec![8282])
    );
}
