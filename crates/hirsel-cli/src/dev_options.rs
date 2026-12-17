use super::*;

pub(super) struct Options {
    pub(super) name: String,
    pub(super) workspace: bool,
    pub(super) sdk: Vec<workspace::Output>,
    pub(super) timing: DevTiming,
    pub(super) server: PathBuf,
    pub(super) workdir: PathBuf,
    pub(super) assets: Option<Arc<launcher::DevAssets>>,
    build: Vec<OsString>,
    runtime: Option<String>,
    pub(super) build_root: Option<u64>,
    /// The release memory a checked App's `app.limits` admits for this Place.
    pub(super) release_memory: Option<u64>,
    pub(super) policy: launcher::DevPolicy,
    net: bool,
    cli_grants: hirsel_pkg::package_dir::grants::Grants,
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

pub(super) struct SessionSettings {
    timing: DevTiming,
    pub(super) settings: crate::launch_settings::Assignments,
    pub(super) policy: launcher::DevPolicy,
}

impl SessionSettings {
    pub(super) fn read(options: &[Opt]) -> Result<Self, Error> {
        use crate::launch_settings as settings;
        use hirsel_config_schema::host_v1::DevSession;
        let mut settings = settings::Assignments::default();
        let mut host = settings::Assignments::default();
        let mut file = None;
        let mut compiler = Vec::new();
        for option in options {
            match option {
                Opt::SettingsFile(path) => {
                    if file.is_some() {
                        return Err("repeated --settings for dev".into());
                    }
                    file =
                        Some(hirsel_config_schema::read_file::<DevSession>(Path::new(path))?.host);
                }
                Opt::Setting(assignment) => {
                    let key = assignment
                        .split_once('=')
                        .ok_or("--set requires KEY=VALUE")?
                        .0;
                    if key == settings::MODULE_RETIRED.key || key.starts_with("host.places.") {
                        host.insert(assignment)?;
                    } else if crate::request::flags::compiler_settings::accepts(assignment) {
                        compiler.push(assignment.clone());
                    } else {
                        settings.insert(assignment)?;
                    }
                }
                _ => {}
            }
        }
        let policy = settings::HostPolicy::development(&mut host, file.as_ref())?;
        host.finish()?;
        if let Some(check) = file
            .as_ref()
            .and_then(|h| h.registry.as_ref())
            .and_then(|r| r.check.as_ref())
        {
            for (name, value) in [
                ("cpu_seconds", check.cpu_seconds),
                ("wall_ms", check.wall_ms),
                ("memory_bytes", check.memory_bytes),
            ] {
                if let Some(n) = value {
                    compiler.push(format!("host.registry.check.{name}={n}"));
                }
            }
        }
        let compiler_args = crate::request::flags::compiler_settings::arguments(None, compiler)?;
        Ok(Self {
            timing: DevTiming::resolve(&mut settings, file.as_ref().and_then(|h| h.dev.as_ref()))?,
            settings,
            policy: launcher::DevPolicy {
                host: policy,
                compiler_args,
            },
        })
    }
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
        let SessionSettings {
            timing,
            mut settings,
            policy,
        } = SessionSettings::read(&invocation.options)?;
        let (mut provider, mut approval) = (None, None);
        for option in &invocation.options {
            match option {
                Opt::DriverProvider(path) => provider = Some(Path::new(path)),
                Opt::DriverApproval(text) => approval = Some(text.as_str()),
                _ => {}
            }
        }
        let mut options = Self {
            release_memory: None,
            policy,
            timing,
            workdir: if workspace {
                server.clone()
            } else {
                std::env::current_dir()?
            },
            server,
            name,
            workspace,
            sdk: Vec::new(),
            assets: None,
            build: Vec::new(),
            runtime: None,
            build_root: None,
            net: false,
            cli_grants: hirsel_pkg::package_dir::grants::Grants::default(),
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
                    let _ = options.cli_grants.grant(&value);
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
                Opt::Runtime(value) => {
                    options.runtime = Some(value.clone());
                    ("--runtime", Some(value))
                }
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

    pub(super) fn bind_app_limits(
        &mut self,
        app: &hirsel_core_driver::app::CheckedPlan,
        manifest: &hirsel_pkg::package_manifest::ManifestLaunch,
    ) -> Result<(), Error> {
        use crate::launch_settings::{self as settings, BUILD_ROOT, DEV_PLACE_ROOT, PLACE_BYTES};
        self.release_memory = app.own.memory_for(&self.name);
        let explicit = settings::merge(BUILD_ROOT.key, self.build_root, manifest.root_limit)?;
        if let Some(root) = crate::app_cli::app_root(
            &self.name,
            app.root_limits.get(&self.name).copied(),
            explicit,
            DEV_PLACE_ROOT,
            self.release_memory,
        )? {
            settings::check_bounds(&[(PLACE_BYTES, self.n_place), (BUILD_ROOT, root)])?;
            self.build_root = Some(root);
            self.build
                .extend(["--set".into(), format!("{}={root}", BUILD_ROOT.key).into()]);
        }
        Ok(())
    }

    pub(super) fn validate_arguments(&self) -> Result<(), Error> {
        crate::launcher::spawn::check_program_arguments(&self.arguments)?;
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

    pub(super) fn libraries(&self) -> Option<String> {
        self.build
            .windows(2)
            .find(|pair| pair[0] == "--libraries")
            .and_then(|pair| pair[1].to_str().map(str::to_owned))
    }

    pub(super) fn exec_args(&self, inputs: &Sources) -> Vec<String> {
        inputs.exec.iter().chain(&self.exec).cloned().collect()
    }

    pub(super) fn dedicated_reason(&self, inputs: &Sources) -> Option<&'static str> {
        if inputs.has_driver {
            return None;
        }
        inputs
            .manifest_dedicated
            .or_else(|| self.cli_grants.dev_dedicated_reason())
    }

    pub(super) fn build_args(
        &self,
        directory: &directory::Directory,
        output: &Path,
        inputs: &Sources,
    ) -> Result<Vec<String>, Error> {
        self.args(directory, output, inputs, &[])
    }

    /// The admitted recipe already binds the target, backend, grants and limits.
    pub(super) fn install_args(
        &self,
        directory: &directory::Directory,
        output: &Path,
        root: ContentHash,
    ) -> Result<Vec<String>, Error> {
        let mut args = vec![
            "build".into(),
            "--recipe".into(),
            root.to_string(),
            "--code-store".into(),
            directory
                .code()
                .to_str()
                .ok_or("dev code path must be UTF-8")?
                .into(),
            "--output".into(),
            output
                .to_str()
                .ok_or("dev output path must be UTF-8")?
                .into(),
        ];
        if let Some(runtime) = &self.runtime {
            args.extend(["--runtime".into(), runtime.clone()]);
        }
        Ok(args)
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
        [OsString::from("build"), self.server.clone().into()]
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

pub(super) mod classes {
    use super::super::Error;
    use crate::launcher::session::Wire;
    use crate::operator::ClassLine;
    use std::io::{BufRead, Write};
    use std::path::PathBuf;

    const FIELDS: [&str; 14] = [
        "class",
        "roots",
        "publications",
        "recipe",
        "ceiling",
        "children",
        "memory",
        "asset_bytes",
        "room",
        "fork",
        "origin",
        "retire",
        "delegation",
        "net_allowances",
    ];

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct Widening {
        pub(crate) member: String,
        pub(crate) class: String,
        pub(crate) field: &'static str,
    }

    pub(crate) trait Record {
        fn approved(&self, member: &str) -> Result<Vec<ClassLine>, Error>;
        fn approve(&mut self, member: &str, lines: &[ClassLine]) -> Result<(), Error>;
    }

    pub(crate) struct CatalogRecord {
        pub(crate) state: PathBuf,
        pub(crate) members: u64,
    }

    impl Record for CatalogRecord {
        fn approved(&self, member: &str) -> Result<Vec<ClassLine>, Error> {
            Ok(crate::launcher::dev::dev_class_approval(
                &self.state,
                member,
            )?)
        }
        fn approve(&mut self, member: &str, lines: &[ClassLine]) -> Result<(), Error> {
            crate::launcher::dev::approve_dev_classes(
                &self.state,
                self.members,
                member,
                lines.to_vec(),
            )
            .map_err(|why| refusal(member, &why.to_string()))
        }
    }

    fn run_worker(input: Vec<u8>) -> Result<Vec<u8>, Error> {
        let reply = hirsel_core_eval::validate::run_program(
            "hirsel.dev-classes.v1",
            include_bytes!(concat!("../dev-classes.", "ir")),
            include_bytes!(concat!("../dev-classes.", "digest")),
            input,
        )?;
        (reply.first() == Some(&0))
            .then_some(reply)
            .ok_or_else(|| "malformed dev-classes reply".into())
    }

    fn push_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        out.extend_from_slice(bytes);
    }

    fn take_u64(reply: &[u8], at: &mut usize) -> Result<u64, Error> {
        let raw = reply
            .get(*at..*at + 8)
            .ok_or("truncated dev-classes word")?;
        *at += 8;
        Ok(u64::from_le_bytes(raw.try_into().unwrap()))
    }

    fn take_str(reply: &[u8], at: &mut usize) -> Result<String, Error> {
        let len = usize::try_from(take_u64(reply, at)?)?;
        let raw = reply
            .get(*at..*at + len)
            .ok_or("truncated dev-classes string")?;
        *at += len;
        Ok(std::str::from_utf8(raw)?.to_owned())
    }

    #[cfg(test)]
    pub(crate) fn widened(checked: &ClassLine, approved: Option<&ClassLine>) -> Vec<&'static str> {
        let mut input = vec![0u8];
        push_bytes(&mut input, &checked.encode());
        input.push(u8::from(approved.is_some()));
        if let Some(line) = approved {
            push_bytes(&mut input, &line.encode());
        }
        let reply = run_worker(input).expect("dev-classes worker");
        let mut at = 1;
        let count = take_u64(&reply, &mut at).expect("widened count") as usize;
        reply[at..at + count]
            .iter()
            .map(|&id| FIELDS[usize::from(id)])
            .collect()
    }

    #[derive(Debug)]
    pub(crate) struct Review {
        pending: Vec<(String, Vec<ClassLine>)>,
        pub(crate) widened: Vec<Widening>,
        has_pinned: bool,
        pub(crate) digest: String,
        lines: Vec<String>,
    }

    impl Review {
        pub(crate) fn new(
            record: &impl Record,
            requests: &[(String, Vec<ClassLine>)],
        ) -> Result<Self, Error> {
            let mut input = vec![1u8];
            input.extend_from_slice(&(requests.len() as u64).to_le_bytes());
            for (member, lines) in requests {
                push_bytes(&mut input, member.as_bytes());
                input.extend_from_slice(&(lines.len() as u64).to_le_bytes());
                for line in lines {
                    push_bytes(&mut input, &line.encode());
                    push_bytes(
                        &mut input,
                        line.ceiling
                            .lines()
                            .collect::<Vec<_>>()
                            .join(", ")
                            .as_bytes(),
                    );
                }
                let approved = record.approved(member)?;
                input.extend_from_slice(&(approved.len() as u64).to_le_bytes());
                for line in &approved {
                    push_bytes(&mut input, &line.encode());
                }
            }
            let reply = run_worker(input)?;
            let mut at = 1;
            let has_pinned = *reply.get(at).ok_or("truncated dev-classes flag")? == 1;
            at += 1;
            let digest = take_str(&reply, &mut at)?;
            let mut pending = Vec::new();
            for _ in 0..take_u64(&reply, &mut at)? {
                let idx = usize::try_from(take_u64(&reply, &mut at)?)?;
                pending.push(requests.get(idx).ok_or("invalid pending member")?.clone());
            }
            let mut widened = Vec::new();
            for _ in 0..take_u64(&reply, &mut at)? {
                let idx = usize::try_from(take_u64(&reply, &mut at)?)?;
                let member = requests.get(idx).ok_or("invalid widened member")?.0.clone();
                let class = take_str(&reply, &mut at)?;
                let id = usize::from(*reply.get(at).ok_or("truncated field id")?);
                at += 1;
                widened.push(Widening {
                    member,
                    class,
                    field: *FIELDS.get(id).ok_or("invalid field id")?,
                });
            }
            let mut lines = Vec::new();
            for _ in 0..take_u64(&reply, &mut at)? {
                lines.push(take_str(&reply, &mut at)?);
            }
            if at != reply.len() {
                return Err("trailing dev-classes reply bytes".into());
            }
            Ok(Self {
                pending,
                widened,
                has_pinned,
                digest,
                lines,
            })
        }

        pub(crate) fn is_clear(&self) -> bool {
            self.pending.is_empty()
        }

        pub(crate) fn event(&self) -> serde_json::Value {
            let pending: Vec<_> = self
                .widened
                .iter()
                .map(
                    |w| serde_json::json!({"member": w.member, "class": w.class, "field": w.field}),
                )
                .collect();
            serde_json::json!({"event": "class-approval", "digest": self.digest, "pending": pending, "lines": self.lines})
        }
    }

    pub(crate) enum Answer<R, W> {
        Digest(String),
        Prompt(R, W),
        None,
    }

    fn refusal(member: &str, why: &str) -> Error {
        Box::new(crate::app_cli::refusal("APP-APPROVAL", why, member, ""))
    }

    pub(crate) fn settle<R: BufRead, W: Write>(
        review: &Review,
        record: &mut impl Record,
        answer: Answer<R, W>,
        announce: impl FnOnce(&Review) -> std::io::Result<()>,
    ) -> Result<(), Error> {
        if review.is_clear() && (!review.has_pinned || !matches!(&answer, Answer::Digest(_))) {
            return Ok(());
        }
        if !review.is_clear() {
            announce(review)?;
        }
        let approved = match answer {
            Answer::Digest(d) if d == review.digest => true,
            Answer::Digest(_) => {
                return Err(refusal(
                    "",
                    &format!(
                        "--approve-classes names another review; this review is {}",
                        review.digest
                    ),
                ));
            }
            Answer::Prompt(mut r, mut w) => {
                for line in &review.lines {
                    writeln!(w, "{line}")?;
                }
                for x in &review.widened {
                    writeln!(w, "{}/{} widens {}", x.member, x.class, x.field)?;
                }
                hirsel_cli_output::input::read_verdict(&mut r, &mut w)?
                    == hirsel_config_schema::host_v1::Verdict::Approve
            }
            Answer::None => false,
        };
        if !approved {
            let named = review
                .widened
                .iter()
                .map(|w| format!("{}/{} {}", w.member, w.class, w.field))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(refusal(
                "",
                &format!(
                    "dev classes exceed the developer's approval ({named}); approve with --approve-classes {} or answer the prompt on a terminal",
                    review.digest
                ),
            ));
        }
        for (member, lines) in &review.pending {
            record.approve(member, lines)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_publication_and_compiler_settings_reach_their_owners() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = Opt::SettingsFile(file.path().to_str().unwrap().into());
        for (cpu, wall, memory, image) in [
            (3, 3000, 256 << 20, 64 << 20),
            (40, 60000, 640 << 20, 192 << 20),
        ] {
            let config = format!(
                "host_v1.DevSession(host: DevHost(places: Some(PlacesSettings(image_bytes: Some({image}), publish: Some(PlacesPublishSettings(cpu_seconds: Some({cpu}), wall_ms: Some({wall}), memory_bytes: Some({memory}))))), registry: Some(DevRegistry(check: Some(DevCheck(cpu_seconds: Some({cpu}), wall_ms: Some({wall}), memory_bytes: Some({memory})))))))"
            );
            fs::write(file.path(), config).unwrap();
            let from_file = SessionSettings::read(std::slice::from_ref(&path)).unwrap();
            let mut cli = vec![Opt::Setting(format!("host.places.image_bytes={image}"))];
            for prefix in ["host.registry.check", "host.places.publish"] {
                for (key, value) in [
                    ("cpu_seconds", cpu),
                    ("wall_ms", wall),
                    ("memory_bytes", memory),
                ] {
                    let flag = Opt::Setting(format!("{prefix}.{key}={value}"));
                    assert!(
                        SessionSettings::read(&[path.clone(), flag.clone()])
                            .err()
                            .unwrap()
                            .to_string()
                            .contains(key)
                    );
                    cli.push(flag);
                }
            }
            let from_cli = SessionSettings::read(&cli).unwrap();
            for settings in [&from_file, &from_cli] {
                assert_eq!(settings.policy.host.place_image_bytes, image);
                assert_eq!(settings.policy.host.place_publish_cpu_seconds, cpu);
                assert_eq!(settings.policy.host.place_publish_wall_ms, wall);
                assert_eq!(settings.policy.host.place_publish_memory_bytes, memory);
                assert_eq!(
                    settings.policy.compiler_args,
                    [
                        format!("--hirsel-compiler-set=host.registry.check.cpu_seconds={cpu}"),
                        format!("--hirsel-compiler-set=host.registry.check.wall_ms={wall}"),
                        format!("--hirsel-compiler-set=host.registry.check.memory_bytes={memory}"),
                    ]
                );
            }
        }
        for key in [
            "host.registry.check.wall_ms",
            "host.places.publish.cpu_seconds",
            "host.places.image_bytes",
            "host.places.unknown",
        ] {
            assert!(
                SessionSettings::read(&[Opt::Setting(format!("{key}=0"))])
                    .err()
                    .unwrap()
                    .to_string()
                    .contains(key)
            );
        }
    }

    #[test]
    fn dedicated_reason_follows_manifest_and_command_line_grants_unless_a_driver_serves() {
        let server = PathBuf::from("/server");
        let command = hirsel_cli_args::COMMANDS
            .iter()
            .find(|spec| spec.name == "dev")
            .unwrap();
        let read_options = |opts: Vec<Opt>| {
            Options::read(
                hirsel_core_ids::CompilerIdentity::new(hirsel_core_ids::ContentHash([1; 32])),
                &Request {
                    command,
                    options: opts,
                    positional: None,
                    arguments: Vec::new(),
                    typed: Vec::new(),
                },
                server.clone(),
                "server".into(),
                false,
                &hirsel_pkg::package_manifest::ManifestLaunch::default(),
            )
            .unwrap()
        };
        let base_inputs = Sources {
            files: Vec::new(),
            protected: Vec::new(),
            has_grants: false,
            has_driver: false,
            manifest_dedicated: None,
            root_limit: None,
            exec: Vec::new(),
        };
        let plain = read_options(Vec::new());
        assert_eq!(plain.dedicated_reason(&base_inputs), None);

        let manifest_exec = Sources {
            manifest_dedicated: Some("the release serves in a dedicated process"),
            ..base_inputs.clone()
        };
        assert_eq!(
            plain.dedicated_reason(&manifest_exec),
            Some("the release serves in a dedicated process")
        );

        let driver_with_exec = Sources {
            has_driver: true,
            ..manifest_exec.clone()
        };
        assert_eq!(plain.dedicated_reason(&driver_with_exec), None);

        let cli_exec = read_options(vec![Opt::Grant("Exec=profiles.hcfg probe".into())]);
        assert_eq!(
            cli_exec.dedicated_reason(&base_inputs),
            Some("the release serves in a dedicated process")
        );
        assert_eq!(cli_exec.dedicated_reason(&driver_with_exec), None);

        let cli_handover = read_options(vec![Opt::Grant("Handover".into())]);
        assert_eq!(
            cli_handover.dedicated_reason(&base_inputs),
            Some("Handover requires a dedicated process")
        );
    }
}
