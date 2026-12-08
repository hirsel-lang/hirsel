use super::*;

#[test]
fn text_fixed_span_and_pointer_views_use_packed_unaligned_bytes() {
    let source = include_str!("../../../tests/core_runtime/text_span.core");
    let module = text::parse(source).unwrap();
    wf::module(&module).unwrap();
    let expected = eval::run(&module, FuncId(0), &[], 256);
    assert_eq!(
        expected.outcome,
        eval::Outcome::Returned(vec![3, 2, 22, 2_189_672])
    );
    agree_cases(
        &module,
        &[Case {
            function: FuncId(0),
            args: vec![],
            limit: 256,
            injection: None,
        }],
        true,
    );
}

/// A Locator's `at` word follows its `Seq(u8)` carrier at offset 24. With facts on,
/// the alignment of a read or store through `field 1` of a Locator is that offset's
/// in an 8-aligned slot, and the native run returns the stored word as the evaluator
/// does.
#[test]
fn locator_at_word_reads_back_with_facts() {
    let source = r#"core v1
type t0 = own "app@1/main/Cursor" { loc: locator text }
sig g0 = (u64) -> (u64)
inst n0 = app@1/main/at [] []
fn f0 = n0 g0 {
  slot s0 = t0
  addr a0 = s0 field 0 field 1 : u64
b0(v0: u64):
  live s0
  address a0
  store a0, v0
  v1: u64 = read a0
  return v1
}
"#;
    let module = text::parse(source).unwrap();
    wf::module(&module).unwrap();
    let cases = [0, 0x0123_4567_89ab_cdef].map(|at| Case {
        function: FuncId(0),
        args: vec![at],
        limit: 256,
        injection: None,
    });
    for case in &cases {
        assert_eq!(
            eval::run(&module, case.function, &case.args, case.limit).outcome,
            eval::Outcome::Returned(case.args.clone())
        );
    }
    agree_cases(&module, &cases, true);
}
