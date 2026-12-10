use hirsel_core_program_tests::SourceProgram;

hirsel_guard::install!();
include!("support/front_cases.rs");

#[test]
fn every_front_run_case_lowers_checked() {
    let repo = hirsel_core_program_tests::repo();
    let mut cases = 0;
    let mut failures = Vec::new();
    for path in front_run_paths() {
        let case = path.strip_prefix(&repo).unwrap_or(&path).display();
        let source = match std::fs::read_to_string(&path) {
            Ok(source) => source,
            Err(error) => {
                failures.push(format!("{case}: {error}"));
                continue;
            }
        };
        if !source
            .lines()
            .any(|line| line.trim_start().starts_with("// expect: run "))
        {
            continue;
        }
        cases += 1;
        if let Err(panic) = std::panic::catch_unwind(|| SourceProgram::lower(&source, Some("main")))
        {
            let error = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("non-string lowering panic");
            failures.push(format!("{case}: {error}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} Front run case(s) failed to lower:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(cases > 0, "no Front run cases found");
}
