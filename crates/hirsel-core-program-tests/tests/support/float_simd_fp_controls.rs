use super::{FuncId, Output, SourceProgram};

pub(crate) fn verify(run: impl FnOnce(&SourceProgram, &[FuncId], &str) -> Output) {
    let source = include_str!("../../../../bench/float-simd/entry/main.hirsel");
    let (program, names) = hirsel_core_program_tests::SourceProgram::lower(source, None);
    let id = names["fp_checks"];
    let function = &program.functions[id.index()];
    let symbol = program.identity(function.instance).symbol();
    let sites = program.site_bindings();
    let host = include_str!("../../../../bench/float-simd/entry/host.c");
    let caller = format!("{sites}\n#define PROBE_ENTRY {symbol}\n{host}");
    let output = run(&program, &[id], &caller);
    print!("{}", String::from_utf8_lossy(&output.stdout));
    assert!(
        output.status.success(),
        "hostile FP control word: {:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
