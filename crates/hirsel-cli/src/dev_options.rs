use super::*;

pub(super) struct Options {
    pub(super) name: String,
    pub(super) workspace: bool,
    pub(super) sdk: Vec<workspace::Output>,
    pub(super) timing: DevTiming,
    pub(super) server: PathBuf,
    pub(super) workdir: PathBuf,
    build: Vec<OsString>,
    pub(super) build_root: Option<u64>,
    /// The release memory a checked App's `app.limits` admits for this Place.
    pub(super) release_memory: Option<u64>,
    pub(super) policy: crate::launch_settings::HostPolicy,
    net: bool,
    pub(super) exec: Vec<String>,
    pub(super) arguments: Vec<String>,
    pub(super) store: Option<PathBuf>,
    pub(super) fresh: bool,
    pub(super) n_place: u64,
    pub(super) json: bool,
    pub(super) link: bool,
    pub(super) port: u16,
    pub(super) no_reload: bool,
    pub(super) platform_host: Option<PathBuf>,
    pub(super) driver: super::driver::DriverInputs,
    /// The compiler this dev session runs, whose identity admits its packed Places.
    pub(super) compiler: hirsel_core_ids::CompilerIdentity,
    /// An App member's dev state root and its session's shared Catalog; `None` for a
    /// package session, which keeps both under its Place package's `.hirsel-dev`.
    pub(super) app: Option<packed::AppMember>,
    /// The class lines an App Hub member's checked plan requests, each within the developer's
    /// approval.
    pub(super) classes: Vec<crate::operator::ClassLine>,
    /// The attested templates bound for this session.
    pub(super) recipes: hirsel_cli_launcher::operator_cli::config::DevRecipes,
}

impl Options {
    pub(super) fn read(
        compiler: hirsel_core_ids::CompilerIdentity,
        invocation: &Request<Opt>,
        server: PathBuf,
        name: String,
        workspace: bool,
        manifest: &hirsel_pkg::package_manifest::ManifestLaunch,
    ) -> Result<Self, Error> {
        use crate::launch_settings as settings;
        let mut settings = settings::Assignments::default();
        let mut host = settings::Assignments::default();
        let mut timing_file = None;
        let (mut provider, mut approval) = (None, None);
        for option in &invocation.options {
            match option {
                Opt::DriverProvider(path) => provider = Some(Path::new(path)),
                Opt::DriverApproval(text) => approval = Some(text.as_str()),
                Opt::SettingsFile(path) => {
                    if timing_file.is_some() {
                        return Err("repeated --settings for dev".into());
                    }
                    timing_file = Some(hirsel_config_schema::read_file::<
                        hirsel_config_schema::host_v1::DevSession,
                    >(Path::new(path))?);
                }
                Opt::Setting(assignment) => {
                    let key = assignment.split_once('=').map(|(key, _)| key);
                    if [
                        settings::MODULE_RETIRED,
                        settings::PLACE_IMAGE_BYTES,
                        settings::PLACE_PUBLISH_MEMORY,
                    ]
                    .iter()
                    .any(|field| Some(field.key) == key)
                    {
                        host.insert(assignment)?;
                    } else {
                        settings.insert(assignment)?;
                    }
                }
                _ => {}
            }
        }
        let mut options = Self {
            release_memory: None,
            policy: settings::HostPolicy::resolve(&mut host, None)?,
            timing: DevTiming::resolve(
                &mut settings,
                timing_file.as_ref().and_then(|s| s.host.dev.as_ref()),
            )?,
            workdir: if workspace {
                server.clone()
            } else {
                std::env::current_dir()?
            },
            server,
            name,
            workspace,
            sdk: Vec::new(),
            build: Vec::new(),
            build_root: None,
            net: false,
            exec: Vec::new(),
            arguments: invocation.arguments.clone(),
            store: None,
            fresh: false,
            n_place: settings::PLACE_DEFAULT_BYTES,
            json: false,
            link: false,
            port: 0,
            no_reload: false,
            platform_host: None,
            driver: super::driver::DriverInputs::read(provider, approval)?,
            compiler,
            app: None,
            recipes: Default::default(),
            classes: Vec::new(),
        };
        for option in invocation.options.iter().cloned() {
            let (flag, value) = match option {
                Opt::SettingsFile(_)
                | Opt::Setting(_)
                | Opt::DevMember(_)
                | Opt::DevAttach(_)
                | Opt::DevDisconnected
                | Opt::DevRecord
                | Opt::DriverProvider(_)
                | Opt::DriverApproval(_)
                | Opt::MemberRecipe(_)
                | Opt::CodeStore(_)
                | Opt::DevPrepare
                | Opt::DevPrepareClass(_)
                | Opt::DevApproveClasses(_) => {
                    continue;
                }
                Opt::Json => {
                    options.json = true;
                    continue;
                }
                Opt::Store(value) => {
                    options.store = Some(PathBuf::from(value));
                    continue;
                }
                Opt::DevPort(value) => {
                    options.port = value
                        .parse()
                        .map_err(|_| "--port must be a whole number from 0 to 65535")?;
                    continue;
                }
                Opt::Link => {
                    options.link = true;
                    continue;
                }
                Opt::PlatformHost(value) => {
                    options.platform_host = Some(PathBuf::from(value));
                    continue;
                }
                Opt::Fresh => {
                    options.fresh = true;
                    continue;
                }
                Opt::NoReload => {
                    options.no_reload = true;
                    continue;
                }
                Opt::Grant(value) => {
                    options.net |= value.starts_with("Net");
                    if let Some(request) = value
                        .strip_prefix("Exec=")
                        .or_else(|| value.strip_prefix("InstalledExec="))
                    {
                        let request = hirsel_core_net::exec::Request::parse(request)?;
                        options
                            .exec
                            .push(format!("--hirsel-exec={}", request.text()));
                    } else if value == "Exec" {
                        return Err(hirsel_core_net::exec::GRANT_SYNTAX.into());
                    }
                    ("--grant", Some(value))
                }
                Opt::Dir(value) => ("--dir", Some(value)),
                Opt::Backend(value) => ("--backend", Some(value)),
                Opt::Libraries(value) => ("--libraries", Some(value)),
                Opt::Runtime(value) => ("--runtime", Some(value)),
                Opt::SourceCore => ("--source-core", None),
                Opt::SourceStd => ("--source-std", None),
            };
            options.build.push(flag.into());
            options.build.extend(value.map(OsString::from));
        }
        let place = settings.number(settings::PLACE_BYTES)?;
        options.n_place = settings::merge(settings::PLACE_BYTES.key, place, manifest.n_place)?
            .unwrap_or(settings::PLACE_DEFAULT_BYTES);
        let root = settings.number(settings::BUILD_ROOT)?;
        settings::require_loopback_cache_off(&mut settings)?;
        settings.finish()?;
        options.build_root = root;
        if let Some(bytes) = place {
            options.build.extend([
                "--set".into(),
                format!("{}={bytes}", settings::PLACE_BYTES.key).into(),
            ]);
        }
        if let Some(root) = root {
            options.build.extend([
                "--set".into(),
                format!("{}={root}", settings::BUILD_ROOT.key).into(),
            ]);
        }
        settings::check_bounds(&[
            (settings::PLACE_BYTES, options.n_place),
            (
                settings::BUILD_ROOT,
                root.or(manifest.root_limit)
                    .unwrap_or(settings::DEV_PLACE_ROOT),
            ),
        ])?;
        if options.fresh && options.store.is_some() {
            return Err(
                "--fresh starts a dev-owned store; it cannot be combined with --store".into(),
            );
        }
        Ok(options)
    }

    pub(super) fn validate_arguments(&self) -> Result<(), Error> {
        if self.arguments.iter().any(|arg| {
            arg == "--hirsel-install"
                || arg.starts_with("--hirsel-activation=")
                || arg.starts_with("--hirsel-held")
        }) {
            return Err("dev chooses the store activation; remove the launch selection from the program arguments".into());
        }
        Ok(())
    }

    fn grants(&self, store: &Path, inputs: &Sources) -> Vec<OsString> {
        if inputs.has_grants {
            return self.build.clone();
        }
        let mut build = vec!["--dir".into(), store.into()];
        build.extend(self.build.iter().cloned());
        if self.build_root.is_none() && inputs.root_limit.is_none() {
            use crate::launch_settings::{BUILD_ROOT, DEV_PLACE_ROOT};
            build.extend([
                "--set".into(),
                format!("{}={DEV_PLACE_ROOT}", BUILD_ROOT.key).into(),
            ]);
        }
        for grant in ["Clock", "Random", "Telemetry", "Tasks", "Process", "Stderr"] {
            build.extend(["--grant".into(), grant.into()]);
        }
        if !self.net {
            build.extend(["--grant".into(), "Net=Listen 127.0.0.1/32 0-65535".into()]);
        }
        build
    }

    pub(super) fn exec_args(&self, inputs: &Sources) -> Vec<String> {
        inputs.exec.iter().chain(&self.exec).cloned().collect()
    }

    pub(super) fn build_args(
        &self,
        directory: &directory::Directory,
        output: &Path,
        inputs: &Sources,
    ) -> Result<Vec<String>, Error> {
        self.args(directory, output, inputs, &[])
    }

    pub(super) fn module_args(
        &self,
        directory: &directory::Directory,
        output: &Path,
        inputs: &Sources,
    ) -> Result<Vec<String>, Error> {
        let module = [
            "--emit".into(),
            "module".into(),
            "--code-store".into(),
            directory.code().into(),
        ];
        self.args(directory, output, inputs, &module)
    }

    fn args(
        &self,
        directory: &directory::Directory,
        output: &Path,
        inputs: &Sources,
        emit: &[OsString],
    ) -> Result<Vec<String>, Error> {
        [
            OsString::from("build"),
            self.server.clone().into(),
            "--store".into(),
            directory.root.join("compiler").into(),
        ]
        .into_iter()
        .chain(self.grants(&directory.store.join("app"), inputs))
        .chain(emit.iter().cloned())
        .chain(["--output".into(), output.into()])
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "dev build arguments must be UTF-8".into())
        })
        .collect()
    }
}
