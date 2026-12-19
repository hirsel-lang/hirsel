use crate::package_update::plan::{Plan, digest};
use hirsel_cli_args::results::{PackageEdit, PackageEditRefused};
use hirsel_cli_args::{
    AddOption, ParseError, RemoveOption, Request, UpdateOption, UpgradeOption, VersionOption,
};
use hirsel_cli_output::{ContractMode, Envelope, Failure};
use hirsel_core_driver::installation::{self, Installed};
use hirsel_distribution::{
    Channel, Code, Failure as InstallFailure, Identity, Install, VersionFacts, display_path,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::io;
use std::path::{Path, PathBuf};

/// Only presentation facts cross this boundary. JSON receipts and their
/// digest inputs are independent of terminal wording.
pub(crate) fn render(kind: &str, facts: impl Serialize) -> Result<String, String> {
    let input =
        hirsel_core_ids::encoding::encode_fixed(&(kind, facts)).map_err(|e| e.to_string())?;
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.package-report.v1",
        include_bytes!(concat!("../package-report.", "ir")),
        include_bytes!(concat!("../package-report.", "digest")),
        input,
    )?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

fn observe_install(
    executable: &Path,
    installed: Option<&Installed>,
    query_managers: bool,
) -> io::Result<Install> {
    let metadata = hirsel_host_tools::compiler_executable_metadata(executable)?;
    Ok(Install::observe(
        &Identity {
            executable,
            executable_metadata: &metadata,
            registered_root: installed.map(|installed| installed.root.as_path()),
            version: installation::version()?,
            target: hirsel_core_driver::host::HOST_TARGET.triple(),
        },
        query_managers,
    ))
}

pub fn resolve_install(query_managers: bool) -> Result<Install, InstallFailure> {
    let executable = hirsel_host_tools::compiler_executable().map_err(|error| {
        if error.kind() == io::ErrorKind::Unsupported {
            InstallFailure::input("installation", error.to_string())
        } else {
            InstallFailure::new(
                Code::Filesystem,
                "cannot locate the running Hirsel executable",
            )
        }
    })?;
    let registration = match Installed::discover(&executable) {
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {
            return Err(InstallFailure::input("installation", error.to_string()));
        }
        result => result.ok().flatten(),
    };
    observe_install(&executable, registration.as_ref(), query_managers).map_err(|_| {
        InstallFailure::new(
            Code::Filesystem,
            "cannot inspect the running Hirsel executable",
        )
    })
}

pub fn version(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: Request<VersionOption>,
) -> Result<i32, String> {
    let machine = request.options.contains(&VersionOption::Json);
    let mut envelope = Envelope::read("version");
    let identity = compiler.0.to_string();
    let facts = match version_facts(&identity) {
        Ok(facts) => facts,
        Err(failure) => return fail_install(envelope, failure, machine),
    };
    if machine {
        envelope.set_result(json!(facts));
        return Ok(envelope.render(true));
    }

    print!("{}", version_text(&facts)?);
    Ok(0)
}

fn version_facts(compiler: &str) -> Result<VersionFacts<'_>, InstallFailure> {
    let install = resolve_install(false)?;
    let version = installation::version()
        .map_err(|error| InstallFailure::new(Code::IntegrityFailure, error.to_string()))?;
    Ok(VersionFacts {
        version,
        commit: install.commit,
        compiler,
        toolchain_sha256: install
            .receipt
            .as_ref()
            .map(|(_, receipt)| receipt.archive_sha256),
        target: hirsel_core_driver::host::HOST_TARGET.triple(),
        install_prefix: install.prefix,
        install_method: install.method,
        receipt: install.receipt.map(|(path, _)| path),
    })
}

fn version_text(facts: &VersionFacts<'_>) -> Result<String, String> {
    render(
        "version",
        (
            facts.version,
            &facts.commit,
            facts.compiler,
            facts.toolchain_sha256,
            facts.target,
            facts.install_prefix.as_deref().map(display_path),
            facts.install_method,
            facts.receipt.as_deref().map(display_path),
        ),
    )
}

fn upgrade_contract(check: bool, dry_run: bool) -> ContractMode {
    if check {
        ContractMode::Read
    } else if dry_run {
        ContractMode::Plan
    } else {
        ContractMode::Submit
    }
}

pub fn invalid_install(
    command: &str,
    args: &[String],
    error: ParseError,
    machine: bool,
) -> Result<i32, String> {
    let mut envelope = Envelope::read(command.to_owned());
    if command == "upgrade" {
        envelope.contract = upgrade_contract(
            args.iter().any(|a| a == "--check"),
            args.iter().any(|a| a == "--dry-run"),
        );
    }
    let field = match error {
        ParseError::Duplicate { option, .. } => option.trim_start_matches('-'),
        _ => "arguments",
    };
    fail_install(
        envelope,
        InstallFailure::input(field, error.into_detail()),
        machine,
    )
}

pub fn upgrade(request: Request<UpgradeOption>) -> Result<i32, String> {
    use UpgradeOption as Opt;
    let flags = &request.options;
    let mut envelope = Envelope::read("upgrade");
    envelope.contract = upgrade_contract(
        flags.contains(&Opt::UpgradeCheck),
        flags.contains(&Opt::UpgradeDryRun),
    );
    let failure = match Channel::for_upgrade(flags).and_then(|_| resolve_install(true)) {
        Ok(install) => install.refusal,
        Err(failure) => failure,
    };
    if failure.code != Code::InvalidInput {
        envelope.set_target(json!(hirsel_core_driver::host::HOST_TARGET.triple()));
    }
    fail_install(envelope, failure, flags.contains(&Opt::Json))
}

pub fn distribution_failure(failure: &InstallFailure) -> Failure {
    let (refusal, diagnostics, next) = failure.to_envelope_parts();
    Failure::with_diagnostics(refusal, diagnostics).with_next(next)
}

fn fail_install(
    mut envelope: Envelope,
    failure: InstallFailure,
    machine: bool,
) -> Result<i32, String> {
    if machine {
        envelope.outcome.effect = failure.effect.envelope_effect();
        envelope.fail(distribution_failure(&failure));
        return Ok(envelope.render(true));
    }
    let message = render(
        "install_failure",
        (
            failure.code.name(),
            failure.detail,
            failure.effect.name(),
            failure.next,
        ),
    )?;
    eprint!("{message}");
    Ok(failure.code.exit())
}

/// Fixed encoding shared with toolchain() in package_report.hirsel.
/// Paths here are display strings, including for non-UTF-8 host paths.
#[derive(Serialize)]
pub enum ToolchainRefusal<'a> {
    NoSupplier(String, Vec<String>, Option<String>),
    NoRegistration(&'a str, Vec<String>, &'a str),
    MissingInstalledInput(&'a str, String),
    MissingLinkInput(String),
    NoInstalledLink(&'a str, String),
    NoLinkDriver(&'a str),
    MissingLinkDriver(String),
    NoRuntime {
        archive: RuntimeArchive,
        target: &'a str,
        shipped: bool,
        allow_override: bool,
    },
    MissingExplicitRuntime(RuntimeArchive, String),
    MissingInstalledRuntime(RuntimeArchive, &'a str, String),
    UnsupportedTarget(&'a str),
    MissingArchive(String),
    MissingTempDir(String, String),
    MissingSweepProbes(&'a str, String),
    WrongProfilingMode(bool, String),
    MissingChargeProbe(String),
}

#[derive(Serialize)]
pub struct RuntimeArchive {
    pub sweep: &'static str,
    pub prof: bool,
    pub charge: bool,
    pub record: bool,
    pub embedded: bool,
}

impl ToolchainRefusal<'_> {
    pub fn render(self) -> String {
        render("toolchain", self).unwrap_or_else(|error| error)
    }
}

pub fn no_supplier(package: &hirsel_pkg::package_content::Id) -> String {
    let compiler = hirsel_host_tools::compiler_executable().ok();
    let executable = compiler.as_deref();
    let installed = executable.and_then(|path| Installed::discover(path).ok().flatten());
    let prefixes = match &installed {
        Some(found) => vec![found.root.display().to_string()],
        None => executable
            .into_iter()
            .flat_map(installation::registration_paths)
            .filter_map(|path| path.parent().map(|prefix| prefix.display().to_string()))
            .collect(),
    };
    let digest = executable
        .and_then(|path| observe_install(path, installed.as_ref(), false).ok())
        .and_then(|install| install.receipt)
        .map(|(_, receipt)| receipt.archive_sha256.to_string());
    ToolchainRefusal::NoSupplier(package.to_string(), prefixes, digest).render()
}

pub(crate) struct EditReceipt {
    envelope: Envelope,
    json: bool,
    intent: Option<Intent>,
    summary: Option<String>,
    result: Option<PackageEdit>,
    consent: Option<(Value, String)>,
}

impl EditReceipt {
    pub(crate) fn new(
        command: impl Into<std::borrow::Cow<'static, str>>,
        plan: bool,
        json: bool,
    ) -> Self {
        let mut envelope = Envelope::read(command);
        envelope.contract = if plan {
            hirsel_cli_output::ContractMode::Plan
        } else {
            hirsel_cli_output::ContractMode::Submit
        };
        Self {
            envelope,
            json,
            intent: None,
            summary: None,
            result: None,
            consent: None,
        }
    }

    pub(crate) fn target(
        &mut self,
        workspace: &Path,
        member: Option<String>,
    ) -> Result<(), Failure> {
        let workspace = workspace
            .to_str()
            .ok_or_else(|| Failure::input("workspace", "the path must be UTF-8"))?;
        self.envelope
            .set_target(json!({"kind":"workspace", "path":workspace, "member":member}));
        self.envelope
            .set_operation(json!({"evidence":"local_only"}));
        Ok(())
    }

    pub(crate) fn describe(
        &mut self,
        change: &str,
        plan: &Plan,
        evidence: Value,
    ) -> Result<(), Failure> {
        if !self.json {
            let text = plan.terminal().map_err(|e| Failure::input("plan", e))?;
            print!("{text}");
        }
        let plan = serde_json::to_value(plan).map_err(|e| Failure::input("plan", e))?;
        let intent = serde_json::to_value(&self.intent).map_err(|e| Failure::input("intent", e))?;
        let action = self.envelope.command.as_ref();
        let hash = plan_digest(action, &intent, &plan);
        self.result = Some(PackageEdit {
            change: change.to_owned(),
            plan,
            plan_digest: hash,
            action: action.to_owned(),
            intent,
            committed: Vec::new(),
            pending: Vec::new(),
            evidence,
            consent: None,
        });
        self.envelope
            .set_outcome("Planned", hirsel_cli_output::Effect::None);
        Ok(())
    }

    pub(crate) fn authorize(&mut self, expansion: bool) -> Result<(), Failure> {
        if expansion {
            self.review(true);
            return Err(Failure::decision_required(
                "reachable package authority expands",
            ));
        }
        Ok(())
    }

    pub(crate) fn review(&mut self, expansion: bool) {
        if expansion {
            let plan_digest = self.result.as_ref().map(|edit| edit.plan_digest.clone());
            self.envelope.next.push(hirsel_cli_output::next_op_decide(
                "@RECEIPT.json",
                plan_digest,
            ));
        }
    }

    pub(crate) fn add_intent(&mut self, cwd: &Path, req: &Request<AddOption>) {
        self.envelope.rerun = Some(req.rerun());
        self.intent = Some(Intent::new(cwd, req, |option, args| match option {
            AddOption::PackagePlan | AddOption::Json => {}
            AddOption::AddAs(value) => pair(args, "--as", value),
            AddOption::AddAllow(value) => pair(args, "--allow", value),
            AddOption::AddRoot(value) => pair(args, "--root", value),
            AddOption::Setting(value) => pair(args, "--set", value),
            AddOption::PackageStore(value) => pair(args, "--package-store", value),
            AddOption::Libraries(value) => pair(args, "--libraries", value),
            AddOption::AddWorkspace => args.push("--workspace".into()),
            AddOption::Locked => args.push("--locked".into()),
            AddOption::TestDependency => args.push("--test".into()),
            AddOption::Offline => args.push("--offline".into()),
            AddOption::Frozen => args.push("--frozen".into()),
        }));
    }

    pub(crate) fn remove_intent(&mut self, cwd: &Path, req: &Request<RemoveOption>) {
        self.envelope.rerun = Some(req.rerun());
        self.intent = Some(Intent::new(cwd, req, |option, args| match option {
            RemoveOption::PackagePlan | RemoveOption::Json => {}
            RemoveOption::Setting(value) => pair(args, "--set", value),
            RemoveOption::PackageStore(value) => pair(args, "--package-store", value),
            RemoveOption::Libraries(value) => pair(args, "--libraries", value),
            RemoveOption::TestDependency => args.push("--test".into()),
            RemoveOption::Offline => args.push("--offline".into()),
        }));
    }

    pub(crate) fn update_intent(&mut self, cwd: &Path, req: &Request<UpdateOption>) {
        self.envelope.rerun = Some(req.rerun());
        self.intent = Some(Intent::new(cwd, req, |option, args| match option {
            UpdateOption::PackagePlan | UpdateOption::Json => {}
            UpdateOption::Setting(value) => pair(args, "--set", value),
            UpdateOption::PackageStore(value) => pair(args, "--package-store", value),
            UpdateOption::Libraries(value) => pair(args, "--libraries", value),
            UpdateOption::Locked => args.push("--locked".into()),
            UpdateOption::Offline => args.push("--offline".into()),
            UpdateOption::Frozen => args.push("--frozen".into()),
            _ => {} // Source proposals have a separate, local acceptance path.
        }));
    }

    pub(crate) fn apply(&mut self, committed: &[PathBuf], pending: &[PathBuf]) {
        if let Some(edit) = &mut self.result {
            edit.committed = committed.to_vec();
            edit.pending = pending.to_vec();
        }
        self.envelope.set_outcome(
            if committed.is_empty() {
                "Unchanged"
            } else {
                "Applied"
            },
            if committed.is_empty() {
                hirsel_cli_output::Effect::None
            } else if pending.is_empty() {
                hirsel_cli_output::Effect::Committed
            } else {
                hirsel_cli_output::Effect::Partial
            },
        );
    }

    pub(crate) fn consent(&mut self, consent: Value, text: String) {
        self.consent = Some((consent, text));
    }

    pub(crate) fn take_consent(&mut self) -> Option<(Value, String)> {
        self.consent.take()
    }

    pub(crate) fn restore_consent(&mut self, consent: Option<(Value, String)>) {
        if consent.is_some() {
            self.consent = consent;
        }
    }

    pub(crate) fn summary(&mut self, summary: String) {
        self.summary = Some(summary);
    }

    pub(crate) fn machine(&self) -> bool {
        self.json
    }

    pub(crate) fn finish(mut self, outcome: Result<(), Box<dyn std::error::Error>>) -> i32 {
        if let Err(error) = outcome {
            let failure = match error.downcast::<Failure>() {
                Ok(failure) => *failure,
                Err(error) => match error.downcast::<crate::package_audit::PackageCheckError>() {
                    Ok(pkg_err) => {
                        let refusal = hirsel_envelope::Refusal::new(
                            hirsel_envelope::RefusalCode::PackageCheckFailed,
                            hirsel_envelope::ExitClass::Invalid,
                            pkg_err.to_string(),
                            hirsel_envelope::RetryPolicy::None,
                            None,
                        );
                        Failure::with_diagnostics(refusal, pkg_err.diagnostics)
                    }
                    Err(error) => Failure::input("package", error),
                },
            };
            let needs_decision = failure.needs_decision();
            self.envelope.fail(failure);
            if needs_decision {
                self.envelope.outcome.kind = "AwaitDecision".into();
            }
        }
        let (consent, text) = self.consent.take().unzip();
        let consent = consent.filter(|_| self.json);
        let result = match (self.result.take(), consent) {
            (Some(edit), consent) => Some(serde_json::to_value(PackageEdit { consent, ..edit })),
            (None, Some(consent)) => Some(serde_json::to_value(PackageEditRefused { consent })),
            (None, None) => None,
        };
        if let Some(result) = result {
            self.envelope
                .set_result(result.expect("a package edit result serializes"));
        }
        if let Some(text) = text.filter(|_| !self.json) {
            print!("{text}");
        }
        if !self.json
            && self.envelope.exit != 0
            && self
                .envelope
                .error
                .as_ref()
                .is_some_and(|e| e.code == hirsel_envelope::RefusalCode::PackageCheckFailed)
        {
            for diag in &self.envelope.diagnostics {
                if let Some(rendered) = &diag.rendered {
                    eprint!("{rendered}");
                }
            }
        }
        if !self.json
            && self.envelope.exit == 2
            && self.envelope.result.is_none()
            && let Some(error) = &self.envelope.error
        {
            eprintln!("hirsel: {}", error.message);
            return self.envelope.exit;
        }
        if !self.json
            && self.envelope.exit == 0
            && self.envelope.outcome.kind != "Declined"
            && let Some(summary) = &self.summary
        {
            println!("{summary}");
        }
        self.envelope.render(self.json)
    }
}

pub fn invalid(
    command: impl Into<std::borrow::Cow<'static, str>>,
    plan: bool,
    json: bool,
    detail: String,
) -> i32 {
    let receipt = EditReceipt::new(command, plan, json);
    receipt.finish(Err(Failure::input("arguments", detail).into()))
}

fn pair(args: &mut Vec<String>, option: &str, value: &str) {
    args.extend([option.to_owned(), value.to_owned()]);
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    directory: PathBuf,
    arguments: Vec<String>,
}

impl Intent {
    fn new<T>(cwd: &Path, req: &Request<T>, option: impl Fn(&T, &mut Vec<String>)) -> Self {
        let mut arguments = vec![req.command.name.to_owned()];
        arguments.extend(req.positional.iter().chain(&req.arguments).cloned());
        for value in &req.options {
            option(value, &mut arguments);
        }
        Self {
            directory: cwd.to_path_buf(),
            arguments,
        }
    }
}

fn plan_digest(command: &str, intent: &Value, plan: &Value) -> String {
    digest(
        &serde_json::to_vec(&("hirsel.package-edit-plan.v1", command, intent, plan))
            .expect("a package edit receipt serializes"),
    )
}
