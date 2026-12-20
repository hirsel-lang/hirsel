use std::ffi::OsString;
use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use super::admit::{Admission, launcher_envelope, write_envelope};
use super::bootstrap;
use super::cgroup::Lifecycle;
use super::stores::Stores;
use super::{Launcher, private_dir};

use crate::launch_settings as settings;

pub(super) fn run_dev(
    state_arg: PathBuf,
    control: PathBuf,
    mut operator: Option<PathBuf>,
    settings_file: Option<&Path>,
    assignments: &[&str],
) -> Result<std::convert::Infallible, Box<dyn std::error::Error>> {
    let mut settings = settings::Assignments::default();
    for assignment in assignments {
        settings.insert(assignment)?;
    }
    let mut file = settings_file
        .map(hirsel_config_schema::read_file::<hirsel_config_schema::host_v1::Host>)
        .transpose()?;
    let remote_operator = settings::merge(
        settings::OPERATOR_LISTEN,
        settings.take(settings::OPERATOR_LISTEN),
        file.as_mut().and_then(|host| host.operator_listen.take()),
    )?
    .map(|address| address.parse::<std::net::SocketAddr>())
    .transpose()
    .map_err(|_| format!("{} expects IP:PORT", settings::OPERATOR_LISTEN))?;
    if remote_operator.is_some() {
        crate::operator_cli::pairing::require_live()?;
    }
    hirsel_rt_kernel::wake_phases::enable_from_env();
    let super::activation::Activated {
        edge,
        operator: mut activated_operator,
    } = super::activation::open()?;
    if operator.is_none() && activated_operator.is_none() && edge.is_some() {
        operator = Some(state_arg.join(hirsel_pkg::bundled::OPERATOR_SOCKET));
    }
    let production = operator.is_some() || activated_operator.is_some();
    let envelope = launcher_envelope(
        &mut settings,
        file.as_ref().and_then(|host| host.admission.as_ref()),
    )?;
    let policy = if production {
        settings::HostPolicy::resolve(&mut settings, file.as_ref())?
    } else {
        settings::HostPolicy::resolve(&mut Default::default(), None)?
    };
    let bootstrap_spec = if production {
        let max_places = settings::merge(
            settings::MAX_PLACES.key,
            settings.number(settings::MAX_PLACES)?,
            file.as_ref().and_then(|s| s.max_places),
        )?
        .unwrap_or_else(|| settings::MAX_PLACES.default.expect("host default"));
        settings::MAX_PLACES.check(max_places)?;
        let idle_ms = settings::merge(
            settings::IDLE.key,
            settings.number(settings::IDLE)?,
            file.as_ref().and_then(|s| s.idle_ms),
        )?
        .unwrap_or(hirsel_config_schema::host_v1::DEFAULT_IDLE_MS);
        settings::duration(settings::IDLE, idle_ms)?;
        Some((operator, max_places, idle_ms))
    } else {
        None
    };
    let fleet_region = settings::merge(
        "host.fleet.region",
        settings.take("host.fleet.region"),
        file.as_mut()
            .and_then(|host| host.fleet.as_mut())
            .and_then(|fleet| fleet.region.take()),
    )?;
    if let Some(region) = &fleet_region {
        if bootstrap_spec.is_none() {
            return Err("host.fleet.region requires --operator-listen or LISTEN_FDS".into());
        }
        if region.is_empty() || region.len() > 128 || region == "-" {
            return Err("host.fleet.region requires a 1..128 byte label other than '-'".into());
        }
    }
    let fleet_listen = settings::merge(
        settings::FLEET_LISTEN,
        settings.take(settings::FLEET_LISTEN),
        file.as_mut()
            .and_then(|host| host.fleet.as_mut())
            .and_then(|fleet| fleet.listen.take()),
    )?;
    if let Some(listen) = &fleet_listen {
        if bootstrap_spec.is_none() {
            return Err(format!(
                "{} requires --operator-listen or LISTEN_FDS",
                settings::FLEET_LISTEN
            )
            .into());
        }
        listen
            .parse::<std::net::SocketAddr>()
            .map_err(|_| format!("{}: expects IP:PORT", settings::FLEET_LISTEN))?;
    }
    let controller_listen = settings.take("host.control_listen");
    if let Some(listen) = &controller_listen {
        if !matches!(bootstrap_spec, Some((Some(_), ..))) {
            return Err(
                "a dev Fleet founder requires --operator-listen STATE/operator.sock".into(),
            );
        }
        let address: std::net::SocketAddr = listen.parse()?;
        if !address.ip().is_loopback() || address.port() == 0 {
            return Err(
                "dev launcher requires a loopback host.control_listen with a nonzero port".into(),
            );
        }
    }
    let external_bucket = controller_listen.is_some()
        && (crate::operator_cli::control_bucket::Bootstrap::read(&state_arg)?.is_some()
            || crate::operator_cli::control_bucket::configured()?.is_some());
    let configured_bucket = settings::merge(
        settings::BUCKET_CRED,
        settings.take(settings::BUCKET_CRED),
        file.as_mut()
            .and_then(|host| host.bucket.take())
            .map(|bucket| bucket.cred),
    )?;
    let bucket = if bootstrap_spec.is_some() {
        super::seat::Credentials::resolve(configured_bucket, external_bucket, &state_arg)?
    } else if configured_bucket.is_some() || external_bucket {
        return Err("host.bucket requires --operator-listen or LISTEN_FDS".into());
    } else {
        None
    };
    let local_profile = if controller_listen.is_some() && !external_bucket {
        if bucket.is_some() {
            return Err("host.bucket.cred requires external Fleet bucket coordinates".into());
        }
        Some(super::loopback::profile(&mut settings)?)
    } else {
        if state_arg.join("bucket/port.json").try_exists()? {
            return Err("this host is already founded on local_bucket".into());
        }
        None
    };
    if remote_operator.is_some() && !production {
        return Err(format!(
            "{} requires --operator-listen or LISTEN_FDS",
            settings::OPERATOR_LISTEN
        )
        .into());
    }
    let specified_journal = super::journal::Config::resolve(
        &mut settings,
        file.as_mut().and_then(|host| host.journal.take()),
        production,
    )?;
    let journal_config = if local_profile.is_some() {
        if specified_journal.is_some() {
            return Err("local_bucket supplies the host journal plan".into());
        }
        let (_, max_places, _) = bootstrap_spec.as_ref().ok_or("no single-box Catalog")?;
        Some(super::journal::Config::local(*max_places)?)
    } else {
        if specified_journal.is_some() && bucket.is_none() {
            return Err("host.journal requires host.bucket.cred".into());
        }
        specified_journal
    };
    let waiters = super::ingress::wake_waiters(file.as_ref().and_then(|host| host.wake.as_ref()))?;
    settings.finish()?;
    let state = private_dir(state_arg)?;
    let edge_settings = file.as_mut().and_then(|host| host.edge.take());
    let keks = edge_settings
        .as_ref()
        .map_or_else(Vec::new, |edge| edge.kek.clone());
    if bootstrap_spec.is_some() {
        super::ingress::validate_edge_keks(&keks, &state)?;
    }
    let mut certs = match edge_settings {
        Some(settings) if policy.edge_keks != 0 && bootstrap_spec.is_some() => {
            let program = crate::operator_cli::installed("certs_host")?;
            if !program.is_file() {
                return Err(format!(
                    "host.edge.kek: the installation has no certs_host at {}",
                    program.display()
                )
                .into());
            }
            std::fs::create_dir_all(state.join("certs"))?;
            Some(super::EdgeHost {
                program,
                state: state.clone(),
                settings,
                certs: file.as_mut().and_then(|host| host.certs.take()),
            })
        }
        _ => None,
    };
    let bounds = production
        .then(|| crate::operator_cli::bounds::to_wire(&envelope, policy, &state))
        .transpose()?;
    let operator_endpoint = match &activated_operator {
        Some(listener) => Some(std::path::absolute(
            listener
                .local_addr()?
                .as_pathname()
                .ok_or("operator socket activation requires a pathname")?,
        )?),
        None => match &bootstrap_spec {
            Some((Some(path), ..)) => Some(std::path::absolute(path)?),
            _ => None,
        },
    };
    if local_profile.is_some()
        && operator_endpoint
            .as_ref()
            .is_none_or(|path| *path != state.join(hirsel_pkg::bundled::OPERATOR_SOCKET))
    {
        return Err("a dev Fleet founder requires --operator-listen STATE/operator.sock".into());
    }
    let compiler = crate::fixtures::identity_for_test();
    let mut admission = None;
    let mut launcher = Launcher::new_with(
        &state,
        operator_endpoint.as_deref(),
        Lifecycle::Leader,
        || {
            let mut stores = Stores::open(
                compiler,
                &state,
                std::time::Duration::from_secs(policy.publication_grace),
            )?;
            if let Some(edge) = certs.take() {
                stores.host_edge(edge);
            }
            if production {
                write_envelope(&state, &envelope, policy)?;
            }
            admission = Some(open_admission(
                compiler,
                &state,
                stores.records(),
                envelope,
                policy,
                production,
            )?);
            Ok(stores)
        },
        super::cgroup::delegated,
    )?;
    let cores = file.as_ref().and_then(|host| host.cores.as_ref());
    launcher.supervisor.cores = super::cores_settings::Leases::new(cores)?;
    launcher.supervisor.retired_code_bytes = policy.retired_code_bytes;
    launcher.supervisor.pack_slots =
        super::supervision::PackSlots::new(policy.place_pack_processes);
    if let Some(profile) = &local_profile {
        launcher.start_local_bucket(&state, profile)?;
    } else {
        launcher.supervisor.bucket = bucket;
    }
    launcher.supervisor.flight = super::flight::Recorder::from_host(
        file.as_ref()
            .and_then(|host| host.registry_readiness.as_ref()),
    )?;
    launcher.admit_with(admission.expect("opened with the stores"))?;
    launcher.listen(bind_control(&control)?)?;
    if let Some(addr) = remote_operator {
        launcher.remote_operator = Some(super::operator_remote::Remote::start(
            &launcher.poll,
            addr,
            &state,
        )?);
    }
    if let Some((operator, max_places, idle_ms)) = bootstrap_spec {
        let bounds = bounds.expect("platform host has operator bounds");
        let name = control
            .file_name()
            .filter(|_| control.parent().and_then(|p| p.canonicalize().ok()) == Some(state.clone()))
            .ok_or("--control must name a socket directly in --state")?;
        let Some(program) = super::embedded_host::PlatformHost::resolve(None)? else {
            eprintln!("hirsel launcher: the executable has no embedded platform host");
            std::process::exit(hirsel_host_tools::envelope::ExitClass::NoPlatformHost.code());
        };
        if let super::embedded_host::PlatformHost::Program(path) = &program
            && !path.is_file()
        {
            eprintln!(
                "hirsel launcher: the installation has no platform host at {}",
                path.display()
            );
            std::process::exit(hirsel_host_tools::envelope::ExitClass::NoPlatformHost.code());
        }
        launcher.supervise_telemetry(
            compiler,
            file.as_ref().and_then(|host| host.telemetry.as_ref()),
            hirsel_host_tools::compiler_executable()?,
            state.clone(),
        )?;
        launcher.supervise_ingress(program.clone(), state.clone(), edge, keks, waiters)?;
        if let Ok(pack_host) = crate::operator_cli::installed("pack_host") {
            launcher.supervise_pack_host(
                pack_host,
                policy.place_workspace,
                max_places,
                state.clone(),
            );
        }
        let (operator_name, operator_listener) = match (operator, activated_operator.take()) {
            (Some(path), Some(listener)) => {
                let abs = std::path::absolute(path)?;
                let name = abs
                    .file_name()
                    .ok_or("--operator-listen must name a socket")?
                    .to_owned();
                (name, listener)
            }
            (None, Some(listener)) => (
                OsString::from(hirsel_pkg::bundled::OPERATOR_SOCKET),
                listener,
            ),
            (Some(path), None) => {
                let abs = std::path::absolute(path)?;
                let name = abs
                    .file_name()
                    .ok_or("--operator-listen must name a socket")?
                    .to_owned();
                (name, bind_control(&abs)?)
            }
            (None, None) => unreachable!("platform host has operator socket"),
        };
        let operator_listener = bootstrap::Operator::new(operator_listener)?;
        if let Some(listen) = fleet_listen.as_deref() {
            let link = crate::operator_cli::installed("fleet_link")?;
            if !link.is_file() {
                return Err(format!(
                    "{}: the installation has no fleet_link at {}",
                    settings::FLEET_LISTEN,
                    link.display()
                )
                .into());
            }
            let place_batch = crate::fleet_settings::count(3, "HIRSEL_FLEET_PLACE_BATCH")?;
            launcher.supervise_link(super::link::Link::new(
                Some((link, listen.parse()?, place_batch)),
                state.clone(),
            ));
        }
        let streamed = journal_config.is_some();
        if let Some(config) = journal_config {
            let janitor = crate::operator_cli::installed("fleet_janitor")?;
            if !janitor.is_file() {
                return Err(format!(
                    "{}: the installation has no fleet_janitor at {}",
                    settings::JOURNAL,
                    janitor.display()
                )
                .into());
            }
            launcher.supervise_journal(janitor, config, state.clone());
        }
        launcher.supervise_catalog(
            program,
            state.clone(),
            name.to_owned(),
            (operator_name, Some(operator_listener)),
            policy,
            bootstrap::CatalogSettings {
                compiler,
                bounds,
                max_places,
                idle_ms,
                fleet_listen: fleet_listen.as_deref(),
                fleet_region: fleet_region.as_deref(),
                streamed,
                mode: bootstrap::CatalogMode::Development,
            },
        )?;
    }
    if let Some(listen) = controller_listen.as_deref() {
        launcher.start_founder(&state, listen)?;
    }
    loop {
        launcher.wait_turn(None)?;
        if let Some(code) = launcher.bootstrap.as_ref().and_then(|b| b.stopped()) {
            eprintln!("hirsel launcher: the platform host ended with status {code}");
            drop(launcher);
            std::process::exit(code);
        }
    }
}

pub(super) fn open_admission(
    compiler: hirsel_core_ids::CompilerIdentity,
    state: &Path,
    records: std::sync::Arc<super::objects::Records>,
    envelope: hirsel_code_admission::AdmissionLimits,
    policy: settings::HostPolicy,
    production: bool,
) -> io::Result<Admission> {
    let staging = envelope.object_bytes;
    let mut opened = Admission::open(compiler, state, records, envelope, staging, policy)?;
    if let Some(installation) = hirsel_code_admission::installation::Installed::discover(
        &hirsel_host_tools::compiler_executable()?,
    )? {
        opened.writer = Some(crate::packed_writer::Writer::start(
            &installation,
            Some(std::path::absolute(state.join("assemble"))?),
        )?);
    }
    if production {
        opened.tree_limits = super::admit::TreeLimits::admitted();
    }
    Ok(opened)
}

pub(crate) fn bind_control(path: &Path) -> io::Result<UnixListener> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if !meta.file_type().is_socket() || UnixStream::connect(path).is_ok() {
            return Err(io::ErrorKind::AddrInUse.into());
        }
        std::fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

// Exercise the same managed clone3(CLONE_PIDFD | CLONE_INTO_CGROUP), exec and
// reap path as a workload, with the service UID and AppArmor policy in effect.
// Like a workload, the probe runs in a leaf: the root may enable controllers in
// its subtree_control, and cgroup v2 then refuses processes in the root itself.
pub(super) fn preflight_child(state: &Path, root: &Path) -> io::Result<()> {
    let leaf = root.join("preflight");
    match std::fs::create_dir(&leaf) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let probe = (|| {
        let directory = std::fs::File::open(&leaf)?;
        #[expect(
            clippy::disallowed_methods,
            reason = "spawn::start passes only the names set on a command, so this probe has none"
        )]
        let command = std::process::Command::new("/usr/bin/true");
        let child = super::spawn::start(&command, state, Vec::<(_, super::spawn::layout::Stdio)>::new(), Some(&directory), false)
            .map_err(|error| {
                let path = leaf.display();
                let message = format!(
                    "managed clone3/exec in {path}: {error}; enable cgroup v2 delegation and permit clone3 in the service AppArmor and seccomp profiles"
                );
                io::Error::new(error.kind(), message)
            })?;
        if !super::wait_pid(child.pid())?.success() {
            return Err(io::Error::other("managed clone3 probe child failed"));
        }
        Ok(())
    })();
    let removed = std::fs::remove_dir(&leaf);
    probe?;
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::session::Wire;
    use crate::operator::{Answer, Ask};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    struct DevLauncher(Child);

    impl Drop for DevLauncher {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn operator_quota_survives_catalog_restart() {
        let dir = crate::operator_cli::test_root::operator_test_root();
        let state = dir.path().join("state");
        let config = dir.path().join("config");
        let fixture = |name| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(std::env::var_os(name).unwrap())
                .canonicalize()
                .unwrap()
        };
        let binary = fixture("HIRSEL_PLACE_TEST_INSTALL").join("hirsel");
        let platform = fixture("HIRSEL_PLACE_TEST_HOST").join("platform_main");
        let command = || {
            let mut command = Command::new(&binary);
            command
                .current_dir(dir.path())
                .env("XDG_CONFIG_HOME", &config);
            command
        };
        let start = || {
            let mut host = DevLauncher(
                command()
                    .args(["dev", "launcher", "--state"])
                    .arg(&state)
                    .arg("--control")
                    .arg(state.join("launcher.sock"))
                    .arg("--operator-listen")
                    .arg(state.join("operator.sock"))
                    .arg("--platform-host")
                    .arg(&platform)
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                if let Ok(mut conn) = crate::operator::connect(&state) {
                    conn.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                    if conn.send(&Ask::Identify).is_ok()
                        && matches!(conn.recv(), Ok(Some(Answer::Catalog(..))))
                    {
                        return host;
                    }
                }
                assert!(host.0.try_wait().unwrap().is_none(), "dev launcher exited");
                assert!(Instant::now() < deadline, "operator socket did not answer");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let host = start();
        let login = command()
            .args(["login", "--local"])
            .arg(&state)
            .output()
            .unwrap();
        assert!(
            login.status.success(),
            "{}",
            String::from_utf8_lossy(&login.stderr)
        );

        let quota = |verb, options: &[&str], exit| {
            let out = command()
                .args([
                    "host",
                    "quota",
                    verb,
                    "orders",
                    "--context",
                    "local",
                    "--json",
                ])
                .args(options)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(exit), "{out:?}");
            serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
        };
        let get = || quota("get", &[], 0);
        let absent = get();
        let usage = serde_json::json!({
            "groups": "0", "live": "0", "template_bytes": "0",
            "deploy_until_ms": "0", "deploy_calls": "0",
            "fork_capture_bytes": "0", "fork_reseal_bytes": "0", "fork_workers": "0",
        });
        assert_eq!(absent["contract"], "read");
        assert_eq!(
            absent["result"],
            serde_json::json!({
                "tenant": "orders", "limits": null, "usage": usage,
            })
        );
        for invalid in [
            vec!["--groups", "0"],
            vec!["--groups", "0", "--live", "0", "--fork-workers", "1"],
            vec!["--groups", "+0", "--live", "0"],
            vec!["--groups", "0", "--live", "0", "--deploy-calls", "0"],
            vec![
                "--groups",
                "0",
                "--live",
                "0",
                "--deploy-calls",
                "0",
                "--window-ms",
                "0",
            ],
        ] {
            let answer = quota("set", &invalid, 2);
            assert_eq!(answer["contract"], "submit");
            assert_eq!(answer["outcome"]["effect"], "none");
        }
        assert_eq!(get()["result"], absent["result"]);
        let saved = quota(
            "set",
            &[
                "--groups",
                "0",
                "--live",
                "18446744073709551615",
                "--template-bytes",
                "0",
                "--deploy-calls",
                "0",
                "--window-ms",
                "30000",
                "--fork-capture-bytes",
                "9000",
                "--fork-reseal-bytes",
                "12000",
                "--fork-workers",
                "2",
                "--fork-job-capture-bytes",
                "3000",
                "--fork-job-reseal-bytes",
                "4000",
            ],
            0,
        );
        assert_eq!(saved["contract"], "submit");
        assert_eq!(saved["outcome"]["effect"], "committed");
        assert_eq!(
            saved["result"],
            serde_json::json!({
                "tenant": "orders",
                "limits": {
                    "groups": "0", "live": "18446744073709551615", "template_bytes": "0",
                    "deploy_rate": {"calls": "0", "window_ms": "30000"},
                    "fork": {"capture_bytes": "9000", "reseal_bytes": "12000", "workers": "2",
                        "job_capture_bytes": "3000", "job_reseal_bytes": "4000"},
                },
                "usage": usage,
            })
        );
        {
            let mut socket = crate::operator::connect(&state).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            socket.send(&Ask::Identify).unwrap();
            let Some(Answer::Catalog(hi, lo)) = socket.recv().unwrap() else {
                panic!("expected catalog identity");
            };
            socket
                .send(&Ask::Pinned(
                    hi,
                    lo ^ 1,
                    Ask::QuotaClear("orders".into()).encode(),
                ))
                .unwrap();
            assert_eq!(
                socket.recv().unwrap(),
                Some(Answer::Error(
                    crate::operator::Class::Conflict,
                    "catalog identity changed".into(),
                )),
            );
        }
        assert_eq!(get()["result"], saved["result"]);
        drop(host);
        let _host = start();
        assert_eq!(get()["result"], saved["result"]);
        let replaced = quota("set", &["--groups", "1", "--live", "1"], 0);
        assert_eq!(
            replaced["result"]["limits"],
            serde_json::json!({
                "groups": "1", "live": "1", "template_bytes": null, "deploy_rate": null, "fork": null,
            })
        );
        assert_eq!(get()["result"], replaced["result"]);
        for _ in 0..2 {
            let cleared = quota("clear", &[], 0);
            assert_eq!(cleared["outcome"]["effect"], "committed");
            assert_eq!(cleared["result"], absent["result"]);
        }
        assert_eq!(get()["result"], absent["result"]);
    }

    #[test]
    fn dev_launcher_local_founder_enrolls_and_starts_the_journal() {
        let dir = crate::operator_cli::test_root::operator_test_root();
        let state = dir.path().join("state");
        let install = dir.path().join("install");
        let fixture = |name| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(std::env::var_os(name).unwrap())
                .canonicalize()
                .unwrap()
        };
        let place_install = fixture("HIRSEL_PLACE_TEST_INSTALL");
        let helpers = install.join("libexec/hirsel");
        std::fs::create_dir_all(&helpers).unwrap();
        for file in ["hirsel", "hirsel-core-toolchain.json"] {
            std::fs::copy(place_install.join(file), install.join(file)).unwrap();
        }
        for (helper, source) in [
            (
                "local_bucket",
                place_install.join("libexec/hirsel/local_bucket"),
            ),
            ("pack_host", place_install.join("libexec/hirsel/pack_host")),
            (
                "supervisor",
                place_install.join("libexec/hirsel/supervisor"),
            ),
            (
                "fleet_control",
                fixture("HIRSEL_FLEET_TEST_CONTROL").join("fleet_control"),
            ),
            (
                "fleet_janitor",
                fixture("HIRSEL_FLEET_TEST_JANITOR").join("fleet_janitor"),
            ),
        ] {
            std::os::unix::fs::symlink(source.canonicalize().unwrap(), helpers.join(helper))
                .unwrap();
        }
        let platform = fixture("HIRSEL_PLACE_TEST_HOST").join("platform_main");
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let listen = socket.local_addr().unwrap();
        drop(socket);
        let launcher = Command::new(install.join("hirsel"))
            .args(["dev", "launcher", "--state"])
            .arg(&state)
            .arg("--control")
            .arg(state.join("launcher.sock"))
            .arg("--operator-listen")
            .arg(state.join(hirsel_pkg::bundled::OPERATOR_SOCKET))
            .arg("--platform-host")
            .arg(platform)
            .args(["--set", &format!("host.control_listen={listen}")])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut launcher = DevLauncher(launcher);
        let deadline = Instant::now() + Duration::from_secs(30);
        let node = loop {
            if let Ok(mut conn) = crate::operator::connect(&state) {
                conn.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                if conn.send(&Ask::Node).is_ok()
                    && let Ok(Some(Answer::Node(node))) = conn.recv()
                    && node.enrolled == Some(1)
                    && node.journal_ready
                {
                    break node;
                }
            }
            assert!(
                launcher.0.try_wait().unwrap().is_none(),
                "dev launcher exited"
            );
            assert!(
                Instant::now() < deadline,
                "the Catalog did not start its journal"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        let bucket = node.seed.expect("local Fleet seed").bucket;
        let port: u16 =
            serde_json::from_slice(&std::fs::read(state.join("bucket/port.json")).unwrap())
                .unwrap();
        assert_eq!(bucket.endpoint, format!("http://127.0.0.1:{port}"));
    }

    #[test]
    fn dev_launcher_local_founder_refuses_an_object_cache() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        let message = run_dev(
            state.clone(),
            state.join("launcher.sock"),
            Some(state.join("operator.sock")),
            None,
            &[
                "host.control_listen=127.0.0.1:7443",
                "host.objects_cache_bytes=1",
            ],
        )
        .unwrap_err()
        .to_string();
        assert!(
            message.contains("objects-cache=0 invariant violated"),
            "{message}"
        );
        assert!(!state.exists());
    }

    #[test]
    fn launcher_cli_fails_fast_on_missing_edge_kek_without_binding_sockets() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        let control = state.join("control.sock");
        let operator = state.join("operator.sock");
        let settings_file = dir.path().join("host.hcfg");
        std::fs::write(
            &settings_file,
            "host_v1.Host(edge: Some(EdgeSettings(kek: [1])))",
        )
        .unwrap();

        let error = run_dev(
            state.clone(),
            control.clone(),
            Some(operator.clone()),
            Some(&settings_file),
            &[],
        )
        .unwrap_err();
        let message = error.to_string();
        let expected_kek = state.join("sealed").join("values").join("edge.1");
        assert!(
            message.contains(&expected_kek.display().to_string()),
            "expected missing KEK path {} in startup error: {message}",
            expected_kek.display()
        );
        assert!(
            message.contains("edge KEK generation 1"),
            "expected generation context in startup error: {message}"
        );
        assert!(
            message.contains("hirsel secret set edge.1 --encrypted"),
            "expected provisioning guidance in startup error: {message}"
        );
        assert!(
            !control.exists(),
            "control socket must not be bound when edge KEK startup validation fails"
        );
        assert!(
            !operator.exists(),
            "operator socket must not be bound when edge KEK startup validation fails"
        );
        assert!(
            !state.join("certs").exists(),
            "certs dir must not be created before edge KEK startup validation passes"
        );
    }
}
