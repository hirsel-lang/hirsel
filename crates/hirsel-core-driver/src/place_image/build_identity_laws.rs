use super::*;

fn options() -> NativeOptions {
    let mut options = NativeOptions::development(
        hirsel_core_ids::CompilerIdentity::new(ContentHash([1; 32])),
        crate::host::HOST_TARGET.triple().to_owned(),
        std::path::PathBuf::from("/runtime.a"),
        Link::Driver(std::path::PathBuf::from("/cc")),
        std::path::PathBuf::from("/out/module"),
        std::path::PathBuf::from("/cas"),
    );
    options.output_kind = OutputKind::Module;
    options
}

#[test]
fn every_code_affecting_option_changes_the_identity_and_no_other_option_does() {
    let base = code_inputs(&options(), None).unwrap();
    let changed: [(&str, fn(&mut NativeOptions)); 11] = [
        ("compiler", |o| {
            o.compiler = hirsel_core_ids::CompilerIdentity::new(ContentHash([2; 32]))
        }),
        ("profiling", |o| o.profiling = true),
        ("recording", |o| o.recording = true),
        ("capture", |o| o.capture = true),
        ("store teardown", |o| o.store_teardown = true),
        ("debug lines", |o| o.debug_lines = true),
        ("place allowance", |o| o.place_allowance = Some(4096)),
        ("stack reserve", |o| o.stack_reserve += 4096),
        ("runtime digest", |o| {
            o.registered_runtime_digest = Some(ContentHash([3; 32]))
        }),
        ("output kind", |o| o.output_kind = OutputKind::Executable),
        ("charge observation", |o| {
            o.logical_charge_report = Some("/report".into())
        }),
    ];
    for (name, change) in changed {
        let mut options = options();
        change(&mut options);
        assert_ne!(code_inputs(&options, None).unwrap(), base, "{name}");
    }
    assert_ne!(
        code_inputs(&options(), Some(ContentHash([4; 32]))).unwrap(),
        base,
        "installed library"
    );
    let unchanged: [(&str, fn(&mut NativeOptions)); 11] = [
        ("source worker", |o| {
            o.source_worker = std::sync::Arc::new(std::sync::OnceLock::from(
                crate::native::options::SourceRegistration {
                    target: o.target.clone(),
                    digest: Ok(Some(ContentHash([7; 32]))),
                },
            ));
        }),
        ("output", |o| o.output = "/elsewhere".into()),
        ("cas", |o| o.cas = "/other-cas".into()),
        ("Place scratch", |o| o.use_place_scratch("/scratch".into())),
        ("runtime path", |o| o.runtime = "/moved/runtime.a".into()),
        ("contained runtime", |o| {
            o.bind_runtime_pair(
                crate::native::RuntimeArchive::explicit("/runtime.a".into()),
                Some(crate::native::RuntimeArchive {
                    path: "/contained.a".into(),
                    registered: Some(ContentHash([5; 32])),
                }),
            )
        }),
        ("link driver", |o| {
            o.link = Link::Driver("/usr/bin/cc".into())
        }),
        ("keep image", |o| o.keep_image = !o.keep_image),
        ("workers", |o| o.workers = Some(7)),
        ("hub entries", |o| {
            o.hub_entries.insert("tenant".into(), "tenant-entry".into());
        }),
        ("verdict epochs", |o| {
            o.verdict_epochs.insert("remote".into(), 9);
        }),
    ];
    for (name, change) in unchanged {
        let mut options = options();
        change(&mut options);
        assert_eq!(code_inputs(&options, None).unwrap(), base, "{name}");
    }
}
