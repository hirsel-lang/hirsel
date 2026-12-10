use hirsel_core_program_tests::SourceProgram;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

hirsel_guard::install!();
include!("support/front_cases.rs");

#[test]
fn lazy_failure_expressions() {
    let source = include_str!("../../../core/front/cases/body/lazy-failure-expressions.hirsel");
    let (program, names) = SourceProgram::lower(source, None);
    for (name, arg, value) in [
        ("asserted", 2, 2),
        ("owned_message", 0, 3),
        ("result_value", 0, 501),
        ("result_value", 1, 17),
        ("option_value", 0, 501),
        ("option_value", 1, 19),
        ("option_nullary", 1, 29),
        ("owned_variant", 0, 5),
        ("owned_variant", 1, 23),
    ] {
        let report = hirsel_core_eval::run(&program, names[name], &[arg], 1_000_000);
        assert_eq!(
            report.outcome,
            hirsel_core_eval::Outcome::Returned(vec![value]),
            "{name}({arg})"
        );
        assert_eq!(report.used, 0, "{name}({arg})");
    }
}

#[test]
fn every_front_run_case_lowers_checked() {
    let repo = hirsel_core_program_tests::repo();
    let paths = front_run_paths();
    let next = AtomicUsize::new(0);
    let cases = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    // Each case re-checks the core packages, so the cases lower on parallel workers.
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let case = path
                        .strip_prefix(&repo)
                        .unwrap_or(path)
                        .display()
                        .to_string();
                    let source = match std::fs::read_to_string(path) {
                        Ok(source) => source,
                        Err(error) => {
                            failures.lock().unwrap().push(format!("{case}: {error}"));
                            continue;
                        }
                    };
                    if !source
                        .lines()
                        .any(|line| line.trim_start().starts_with("// expect: run "))
                    {
                        continue;
                    }
                    cases.fetch_add(1, Ordering::Relaxed);
                    if let Err(panic) =
                        std::panic::catch_unwind(|| SourceProgram::lower(&source, Some("main")))
                    {
                        let error = panic
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| panic.downcast_ref::<&str>().copied())
                            .unwrap_or("non-string lowering panic");
                        failures.lock().unwrap().push(format!("{case}: {error}"));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} Front run case(s) failed to lower:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(cases.into_inner() > 0, "no Front run cases found");
}
