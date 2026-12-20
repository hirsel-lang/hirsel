use super::*;

#[test]
fn developer_diagnostics_follow_the_compiler_build_profile() {
    let enabled = cfg!(any(debug_assertions, feature = "dev-diagnostics"));
    let setting = DevDiag::TraceRequestPhases;
    assert_eq!(
        setting.key(),
        enabled.then_some("HIRSEL_TRACE_REQUEST_PHASES")
    );
    let expected = enabled
        .then(|| std::env::var_os("HIRSEL_TRACE_REQUEST_PHASES"))
        .flatten();
    assert_eq!(setting.get(), expected);
}
