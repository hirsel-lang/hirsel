use super::{
    Opt, Outcome, OutputKind, PackageInput, Path, Request, report_request_error,
    run_compiler_request, test_command,
};

pub(super) fn check_registry_member(
    compiler: hirsel_core_ids::CompilerIdentity,
    resolution: &hirsel_pkg_registry::package_resolve::Resolution,
    id: &hirsel_pkg::package_content::Id,
    libraries: Option<&str>,
    scratch: Option<&Path>,
) -> hirsel_cli_package::registry_publish::contract::Result<()> {
    use hirsel_cli_package::registry_publish::contract::Refusal;
    use hirsel_envelope::RefusalCode;
    let manifest = &resolution.workspace.members[id].manifest_path;
    let refused = || {
        Refusal::refused(
            RefusalCode::RegistryCheckFailed,
            format!("publish: {} does not check", manifest.display()),
        )
    };
    let app = resolution
        .package_dir(
            id,
            false,
            hirsel_core_driver::installation::installed_packages,
        )
        .map_err(|error| Refusal::refused(RefusalCode::RegistryCheckFailed, error))?;
    let has_examples = !test_command::examples(&app.package)
        .map_err(|error| Refusal::refused(RefusalCode::RegistryCheckFailed, error.to_string()))?
        .is_empty();
    let command = if has_examples { "test" } else { "check" };
    let check = hirsel_cli_args::COMMANDS
        .iter()
        .find(|spec| spec.name == command)
        .unwrap();
    let mut options = Vec::new();
    if has_examples {
        options.push(Opt::TestDoc);
    }
    if let Some(path) = libraries {
        options.push(Opt::Libraries(path.to_owned()));
    }
    if let Some(path) = scratch {
        options.push(Opt::Store(
            path.join("compiler").to_string_lossy().into_owned(),
        ));
    }
    let invocation = Request {
        command: check,
        positional: Some(manifest.parent().unwrap().to_string_lossy().into_owned()),
        options,
        arguments: Vec::new(),
        typed: Vec::new(),
    };
    let (checked, printed) = hirsel_guard::output::capture(|| {
        match run_compiler_request(
            compiler,
            invocation,
            check.name,
            OutputKind::Executable,
            false,
            None,
            None,
            PackageInput::Captured(app),
            None,
            Default::default(),
            None,
            None,
            None,
        ) {
            Ok(Outcome::Test(session)) => match session.conclude() {
                Ok(0) => Ok(Outcome::Exit(0)),
                Ok(_) => Err(refused()),
                Err(error) => {
                    report_request_error(error.as_ref());
                    Err(refused())
                }
            },
            Ok(outcome) => Ok(outcome),
            Err(error) => {
                let diags = error
                    .downcast_ref::<std::io::Error>()
                    .and_then(|io_err| {
                        io_err.get_ref().and_then(|c| {
                            c.downcast_ref::<hirsel_core_driver::checked::RejectedCheck>()
                        })
                    })
                    .and_then(|rejected| rejected.product.all_machine_diagnostics().ok())
                    .unwrap_or_default();
                report_request_error(error.as_ref());
                Err(refused().with_diagnostics(diags))
            }
        }
    });
    for bytes in [&printed.err, &printed.out] {
        eprint!("{}", String::from_utf8_lossy(bytes));
    }
    match checked {
        Ok(Ok(Outcome::Exit(0))) => Ok(()),
        Ok(Err(refusal)) => Err(refusal),
        Ok(Ok(_)) => Err(refused()),
        Err(_) => Err(Refusal::internal(
            "the publish check terminated unexpectedly",
        )),
    }
}
