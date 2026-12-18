use super::request;
use hirsel_core_driver::{Driver, Meter};
use hirsel_core_eval as eval;
use hirsel_core_ids::DefPath;

#[test]
fn prog8_unrelated_parse_failure_does_not_suppress_other_results() {
    let dir = tempfile::tempdir().unwrap();
    let source = "fn answer() -> u64 { 42 }\nfn independently_bad() -> u64 { true }\n";
    let mut req = request(source, dir.path());
    let bad = dir.path().join("broken.hirsel");
    std::fs::write(&bad, "fn broken(\n").unwrap();
    req.inputs.packages[0]
        .sources
        .push(hirsel_core_resolve::ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file: bad,
            modules: vec!["broken".into()],
            signatures: false,
        });
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    assert!(!product.accepted());
    let diagnostics = product.machine_diagnostics().unwrap();
    assert!(
        diagnostics.len() >= 2,
        "{}",
        serde_json::to_string(&diagnostics).unwrap()
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| d.rule.as_deref() == Some("LANG-11")
                && d.primary.as_ref().is_some_and(|p| p.module == "app@1/main"
                    && &source[p.span.start as usize..p.span.end as usize] == "true"))
    );
    let answer = DefPath::from_full("app@1/main/answer").unwrap();
    let d = product.demand(&answer).unwrap();
    assert_eq!(
        eval::run(d.ir().unwrap(), d.check.function.unwrap(), &[], 1_000_000).outcome,
        eval::Outcome::Returned(vec![42])
    );
}

#[test]
fn prog7_invalid_utf8_diagnostics_keep_raw_byte_spans() {
    let dir = tempfile::tempdir().unwrap();
    let req = request("", dir.path());
    std::fs::write(dir.path().join("main.hirsel"), [0xf0, 0x28, 0x8c, 0x28]).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    let diagnostics = product.machine_diagnostics().unwrap();
    assert!(!diagnostics.is_empty());
    let primary = diagnostics[0].primary.as_ref().unwrap();
    assert_eq!(primary.module, "app@1/main");
    assert_eq!((primary.span.start, primary.span.end), (0, 1));
}

#[test]
fn parser_nesting_exhaustion_keeps_its_file_site_and_limit() {
    let dir = tempfile::tempdir().unwrap();
    let limit = hirsel_core_syntax::PARSER_NESTING_LIMIT;
    let source = format!(
        "// header\ntype T = {}u64{}",
        "List[".repeat(limit),
        "]".repeat(limit)
    );
    let at = source.find("u64").unwrap() as u32;
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request(&source, dir.path()), &mut Meter::new(false))
        .unwrap();
    assert!(!product.accepted());
    assert!(product.diagnostics.is_empty());
    assert!(product.incomplete.is_empty());
    let resource = product
        .resources
        .iter()
        .find(|r| r.message.starts_with("parser resource refusal:"))
        .unwrap();
    assert_eq!(resource.primary.item, u32::MAX);
    assert_eq!(
        resource.primary.span,
        hirsel_core_syntax::Span {
            start: at,
            end: at + 3
        }
    );
    assert!(
        resource
            .message
            .contains(&format!("nesting limit of {limit}"))
    );
}
