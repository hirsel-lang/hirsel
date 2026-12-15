/// `int.div_wide` divides a general divisor with one x86-64 `divq`. The text
/// IR must verify, keep the 128-bit quotient and remainder at the
/// instruction's edges, and refuse `hi >= divisor` before it can fault.
#[test]
fn div_wide_keeps_the_wide_quotient_at_the_divide_instruction_edges() {
    let source = r#"
fn divide(hi: u64, lo: u64, d: u64) -> u64 {
    match int.div_wide(hi, lo, d) {
        Some(p) => {
            let (q, r) = p
            q ^ (r << 1)
        }
        None => 0x5A5Au64,
    }
}
"#;
    let (program, names) = hirsel_core_program_tests::SourceProgram::lower(source, None);
    for ir in program.llvm_texts(Target::X86_64Linux, false, false) {
        verify_ir(&ir);
    }
    const MAX: u64 = u64::MAX;
    // (hi, lo, divisor, q ^ (r << 1)), q and r from exact 128-bit division.
    let rows = [
        (0, 5, 0, 0x5A5A),
        (7, 7, 7, 0x5A5A),
        (6, MAX, 7, 18446744073709551603),
        (MAX - 1, MAX, MAX, 3),
        (1 << 63, 0, (1 << 63) + 1, 18446744073709551610),
        (0, MAX, 1, MAX),
        ((1 << 32) - 1, MAX, 1 << 32, 18446744065119617025),
        (
            0x9E3779B97F4A7C14,
            0xC2B2AE3D27D4EB4F,
            0x9E3779B97F4A7C15,
            4479867848688218423,
        ),
        ((1 << 63) - 1, MAX, 1 << 63, 1),
        (12345, 678, (1 << 40) + 3, 1024668465837),
        (999, MAX, 1000000007, 18446324373292),
    ];
    let cases = rows.map(|(hi, lo, d, _)| Case {
        function: names["divide"],
        args: vec![hi, lo, d],
        limit: 4096,
        injection: None,
    });
    for optimization in [Optimization::None, Optimization::Speed] {
        let reports = execute_optimized(&program, &cases, "", "", optimization);
        for (report, row) in reports.iter().zip(&rows) {
            assert_eq!(
                report.outcome,
                eval::Outcome::Returned(vec![row.3]),
                "{row:?} at {optimization:?}"
            );
        }
    }
}

#[test]
fn constant_divisors_keep_reachable_failures() {
    let source = r#"
fn by_minus_one(x: i64) -> i64 { x / -1i64 }
fn rem_minus_one(x: i64) -> i64 { x % -1i64 }
fn narrow_minus_one(x: u64) -> u64 {
    let n: i8 = int.truncate(x)
    let q: i8 = n / -1i8
    let w: u8 = int.truncate(q)
    int.widen(w)
}
fn by_zero(x: u64) -> u64 { x / 0u64 }
fn by_seven(x: i64) -> i64 { x / 7i64 + x % 7i64 }
"#;
    let (program, names) = hirsel_core_program_tests::SourceProgram::lower(source, None);
    let min = i64::MIN as u64;
    let calls = [
        ("by_minus_one", min),
        ("by_minus_one", 5),
        ("by_minus_one", -5i64 as u64),
        ("rem_minus_one", min),
        ("narrow_minus_one", 0x80),
        ("narrow_minus_one", 5),
        ("by_zero", 1),
        ("by_seven", min),
        ("by_seven", -15i64 as u64),
        ("by_seven", 15),
    ];
    let cases: Vec<_> = calls
        .iter()
        .map(|&(name, x)| Case {
            function: names[name],
            args: vec![x],
            limit: 1_000,
            injection: None,
        })
        .collect();
    let overflow = || eval::Outcome::Failed(vec!["Overflow".into()]);
    let expected = [
        overflow(),
        eval::Outcome::Returned(vec![-5i64 as u64]),
        eval::Outcome::Returned(vec![5]),
        eval::Outcome::Returned(vec![0]),
        overflow(),
        eval::Outcome::Returned(vec![0xFB]),
        eval::Outcome::Failed(vec!["Division".into()]),
        eval::Outcome::Returned(vec![(i64::MIN / 7 + i64::MIN % 7) as u64]),
        eval::Outcome::Returned(vec![-3i64 as u64]),
        eval::Outcome::Returned(vec![3]),
    ];
    let evaluated: Vec<_> = cases
        .iter()
        .zip(&expected)
        .map(|(case, outcome)| {
            let run = eval::run(&program, case.function, &case.args, case.limit);
            assert_eq!(&run.outcome, outcome, "f{}{:?}", case.function.0, case.args);
            run
        })
        .collect();
    let exports = calls.map(|(name, _)| names[name]);
    let cranelift = program.cranelift_object("x86_64-unknown-linux-gnu", false, false, false);
    let llvm = program.llvm_program(Target::X86_64Linux, false, false, &exports);
    for (optimization, object) in [(Optimization::None, cranelift), (Optimization::Speed, llvm)] {
        let reports = execute_object(&program, &cases, "", "", optimization, Some(object));
        for ((case, evaluated), native) in cases.iter().zip(&evaluated).zip(reports) {
            assert_eq!(
                native.outcome, evaluated.outcome,
                "f{}{:?}",
                case.function.0, case.args
            );
        }
    }
}
