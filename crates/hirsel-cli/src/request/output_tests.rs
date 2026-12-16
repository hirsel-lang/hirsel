use super::{default_path, flavour, is_recordable, meter, output_kind, recipe_backend, take_emit};
use hirsel_cli_args::CompilerOption as Opt;
use hirsel_core_driver::installation::Observation;
use hirsel_core_driver::native::Backend;
use hirsel_core_ir::release_recipe::Backend as RecipeBackend;
use hirsel_core_layout::OutputKind;

#[test]
fn terminal_diagnostics_preserve_order_and_scalar_columns() {
    use hirsel_core_driver::{
        CheckRequest, Diagnostic, DiagnosticKind, RefusalCode, SourceFiles, SourceSite,
    };
    let temp = tempfile::tempdir().unwrap();
    let request = CheckRequest::library_request(None, temp.path()).unwrap();
    let files = SourceFiles::of(&request, Default::default());
    let row = |kind, line: &str| {
        let mut d = Diagnostic::error(kind, RefusalCode::CheckRefused, "message");
        d.rule = Some("R".into());
        d.primary = Some(SourceSite {
            module: "test".into(),
            span: hirsel_envelope::Span { start: 4, end: 6 },
            line: Some(12),
            column: Some(3),
            end_line: Some(12),
            end_column: Some(5),
            line_text: Some(line.into()),
        });
        d
    };
    let (result, printed) = hirsel_guard::output::capture(|| {
        super::super::launch::render_diagnostics(
            &files,
            &[row(DiagnosticKind::Refusal, "猫\tab\r\n")],
            &[row(DiagnosticKind::Gap, " \u{2003}\t")],
            &[row(DiagnosticKind::Resource, "x")],
        )
    });
    result.unwrap().unwrap();
    assert!(printed.out.is_empty());
    assert_eq!(
        String::from_utf8(printed.err).unwrap(),
        concat!(
            "test 4..6: R message\n  12 | 猫   ab\n     |     ^~\n",
            "test 4..6: incomplete message\n",
            "test 4..6: resource message\n  12 | x\n     |  ^\n",
        )
    );
}

#[test]
fn sealed_output_planning_enforces_emit_recordable_flavour_and_backend() {
    assert!(is_recordable(
        true, true, "build", false, false, true, true, true, false, false
    ));
    assert!(!is_recordable(
        true, true, "image", false, false, true, true, true, false, false
    ));
    assert!(!is_recordable(
        true, true, "build", true, false, true, true, true, false, false
    ));

    assert_eq!(output_kind("check", None), Ok(OutputKind::Executable));
    assert_eq!(
        output_kind("build", Some("staticlib")),
        Ok(OutputKind::StaticLibrary)
    );
    assert_eq!(output_kind("build", Some("module")), Ok(OutputKind::Module));
    assert_eq!(
        output_kind("sdk swift", Some("exe")),
        Err("sdk swift refuses --emit".into())
    );
    assert_eq!(
        output_kind("run", Some("module")),
        Err("run: --emit module is only supported by build".into())
    );
    assert_eq!(
        default_path(OutputKind::Executable).to_str(),
        Some("program")
    );
    assert_eq!(
        default_path(OutputKind::StaticLibrary).to_str(),
        Some("libprogram.a")
    );
    assert_eq!(
        default_path(OutputKind::Module).to_str(),
        Some("program.hirsel-mod")
    );

    let mut opts = vec![Opt::Emit("recipe".into()), Opt::OptGoal("speed".into())];
    assert_eq!(
        take_emit(&mut opts),
        Err("--opt-goal is unavailable for --emit recipe".into())
    );

    let flav = flavour(true, false, None, false, OutputKind::StaticLibrary).unwrap();
    assert!(flav.observation == Observation::Prof);
    assert!(!flav.record);
    assert!(flav.embedded);

    assert_eq!(
        recipe_backend(RecipeBackend::Llvm, Some(Backend::Llvm)),
        Ok(Backend::Llvm)
    );
    assert_eq!(
        recipe_backend(RecipeBackend::Llvm, Some(Backend::Cranelift)),
        Err("--backend differs from the recipe".into())
    );

    assert!(meter(false, false).is_ok());
}
