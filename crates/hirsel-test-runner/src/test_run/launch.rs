use super::laws::{LawCapture, Sites};
use super::{CoverageCapture, InheritedSlots, LawReport, RunCoverage, TestOutcome};
use hirsel_core_driver::prelude::*;
use hirsel_core_ids::{DefPath, launch::TestSweep};
use hirsel_core_ir::coverage::Fragment;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[path = "launch_drive.rs"]
mod drive;
use drive::admitted_sweep_jobs;
pub use drive::{Plan, Steps, UNIT_STACK, drive};
#[path = "sweep.rs"]
pub(super) mod sweep;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct SealedCred {
    pub index: u32,
    pub policy: String,
    pub path: PathBuf,
}

pub(super) fn resolve_sealed_creds(
    product: &hirsel_core_driver::CheckProduct,
    test: &DefPath,
    options: &hirsel_core_driver::native::NativeOptions,
    entries: &std::collections::BTreeMap<String, PathBuf>,
) -> Result<Vec<SealedCred>, hirsel_core_driver::NativeStop> {
    let Some(Ok(decl)) = product.test_entry(test) else {
        return Ok(Vec::new());
    };
    let cred_kind = hirsel_pkg::grant::kind("Cred").unwrap();
    let cred_params: Vec<&str> = decl
        .parameters
        .iter()
        .filter(|p| hirsel_pkg::grant::kind_of_type(&p.ty) == Some(cred_kind))
        .map(|p| p.name.as_str())
        .collect();
    let mut resolved = Vec::with_capacity(entries.len());
    for (name, path) in entries {
        let Some(index) = cred_params.iter().position(|param| *param == name.as_str()) else {
            return Err(hirsel_core_driver::NativeStop::Entry(format!(
                "sealed_creds names {name:?}, which is not a Cred parameter of {test}"
            )));
        };
        let Some(grant) = options.cred_grants.iter().find(|g| g.parameter() == name) else {
            return Err(hirsel_core_driver::NativeStop::Entry(format!(
                "sealed_creds names {name:?}, which has no Cred grant on {test}"
            )));
        };
        if !matches!(grant.source(), hirsel_core_net::CredSource::Sealed(_)) {
            return Err(hirsel_core_driver::NativeStop::Entry(format!(
                "sealed_creds names {name:?}, whose Cred grant is not sealed: {:?}",
                grant.source().text()
            )));
        }
        resolved.push(SealedCred {
            index: index as u32,
            policy: grant.policy().text(),
            path: path.clone(),
        });
    }
    resolved.sort_by_key(|cred| cred.index);
    Ok(resolved)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct LaunchSpec {
    #[serde(skip)]
    pub(super) collection: Option<super::candidate::Collection>,
    pub(super) place_seed: Option<hirsel_pkg::package_dir::PlaceSeed>,
    #[serde(default)]
    pub(super) open_places: Vec<String>,
    #[serde(default)]
    pub(super) sealed_creds: Vec<SealedCred>,
    #[serde(default)]
    pub(super) compiler_args: Vec<String>,
    pub(super) test_sweep: Option<TestSweep>,
    pub(super) sweep_jobs: usize,
    #[serde(default)]
    pub(super) memory_budget: u64,
    pub(super) program: OsString,
    pub(super) args: Vec<OsString>,
    pub(super) env: Vec<(OsString, Option<OsString>)>,
    pub(super) slots: InheritedSlots,
    pub(super) image: Option<PathBuf>,
    pub(super) laws: Option<Sites>,
    pub(super) coverage: Option<Option<Fragment>>,
    pub(super) foreign: bool,
    pub(super) timeout: Option<Duration>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Ran {
    status: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    timed_out: bool,
    wall_time: Duration,
    laws: LawReport,
    coverage: RunCoverage,
    sweep_failure: Option<sweep::Failure>,
    #[serde(default)]
    outcome_record: Option<Vec<u8>>,
}

impl Ran {
    pub(super) fn outcome(self, test: &DefPath) -> TestOutcome {
        use std::os::unix::process::ExitStatusExt;
        TestOutcome {
            definition: test.clone(),
            output: Output {
                status: std::process::ExitStatus::from_raw(self.status),
                stdout: self.stdout,
                stderr: self.stderr,
            },
            timed_out: self.timed_out,
            wall_time: self.wall_time,
            corpus: None,
            laws: self.laws,
            coverage: self.coverage,
            recorded: None,
            tape: None,
            sweep_failure: self.sweep_failure,
            outcome_record: self.outcome_record,
            sim: None,
            host_grants: Vec::new(),
        }
    }
}

pub(super) struct Observe {
    pub laws: Option<Sites>,
    pub coverage: Option<Option<Fragment>>,
    pub foreign: bool,
}

impl LaunchSpec {
    pub(super) fn new(
        command: &Command,
        slots: InheritedSlots,
        observe: Observe,
        timeout: Option<Duration>,
    ) -> Self {
        Self {
            collection: None,
            place_seed: None,
            open_places: Vec::new(),
            sealed_creds: Vec::new(),
            compiler_args: Vec::new(),
            test_sweep: None,
            sweep_jobs: 1,
            memory_budget: 0,
            image: None,
            program: command.get_program().to_owned(),
            args: command.get_args().map(ToOwned::to_owned).collect(),
            env: command
                .get_envs()
                .map(|(name, value)| (name.to_owned(), value.map(ToOwned::to_owned)))
                .collect(),
            slots,
            laws: observe.laws,
            coverage: observe.coverage,
            foreign: observe.foreign,
            timeout,
        }
    }

    pub(super) fn with_image(mut self, image: PathBuf) -> Self {
        self.image = Some(image);
        self
    }

    pub(super) fn set_env(&mut self, name: &str, value: &str) {
        self.env.push((name.into(), Some(value.into())));
    }

    pub(super) fn remove_env(&mut self, name: &str) {
        self.env.push((name.into(), None));
    }

    pub fn run(self) -> io::Result<Ran> {
        if let Some(mode) = self.test_sweep {
            sweep::run(&self, mode)
        } else {
            self.run_once(None)
        }
    }

    fn run_once(&self, sweep: Option<(TestSweep, &Path, usize)>) -> io::Result<Ran> {
        self.run_once_with(sweep, None)
    }

    pub(super) fn run_bounded(self, budget: &OutputBudget) -> io::Result<Ran> {
        self.run_once_with(None, Some(budget))
    }

    fn run_once_with(
        &self,
        sweep: Option<(TestSweep, &Path, usize)>,
        budget: Option<&OutputBudget>,
    ) -> io::Result<Ran> {
        let setup = hirsel_meter::law_report::span("worker_preparation");
        #[expect(
            clippy::disallowed_methods,
            reason = "a test runs in the caller's own session, less the names test_command drops"
        )]
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        for (name, value) in &self.env {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        command.env_remove(hirsel_core_ids::launch::PLACES_ENV);
        command.env_remove(hirsel_core_net::secret_rights::SECRET_RIGHTS_ENV);
        if let Some((mode, path, ordinal)) = sweep {
            let [report_key, ordinal_key] = mode.environment();
            command.env(report_key, path);
            command.env(ordinal_key, ordinal.to_string());
        }
        if let Some(collection) = &self.collection {
            collection.omit_from_guest(&mut command);
        }
        let mut places = None;
        if let Some(path) = &self.image {
            let services = hirsel_launch::services(path)?;
            services.direct(&mut command)?;
            if services.compiler {
                command.args(&self.compiler_args);
            }
            if let Some(grants) = &services.places {
                let mut open_params = Vec::with_capacity(self.open_places.len());
                let declared = &grants.params;
                for name in &self.open_places {
                    let Some((position, _)) = declared.iter().find(|(_, param)| param == name)
                    else {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!(
                                "open_places names {name:?}, which is not a Places parameter of this test"
                            ),
                        ));
                    };
                    open_params.push(*position);
                }
                let fallback = hirsel_pkg::package_dir::PlaceSeed::default();
                let seed = self.place_seed.as_ref().unwrap_or(&fallback);
                let harness = hirsel_launch::places::Harness::start(
                    &places_harness()?,
                    &seed.key,
                    &seed.body,
                    &open_params,
                )?;
                places = Some((harness, grants.seed));
            } else if let Some(name) = self.open_places.first() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "open_places names {name:?}, which is not a Places parameter of this test"
                    ),
                ));
            }
        } else {
            command.env_remove(hirsel_core_net::resolver::INSTANCE_ENV);
        }
        let (sealed_writer, outcome_file, _fixture_floor) = attach_child_fds(
            &mut command,
            &self.slots,
            &self.sealed_creds,
            places.as_ref().map(|(h, seed)| (h, *seed)),
        )?;
        #[cfg(hirsel_fault_laws)]
        let fixture = if self.image.is_some() {
            hirsel_test_platform::fault::attach_test_fixture(&mut command, _fixture_floor)?
        } else {
            None
        };
        let _places = places;
        let directory = private_directory(&mut command)?;
        let laws = self
            .laws
            .as_ref()
            .map(|sites| LawCapture::attach(&mut command, sites))
            .transpose()?;
        let coverage = self
            .coverage
            .as_ref()
            .map(|map| CoverageCapture::attach(&mut command, map.as_ref()));
        drop(setup);
        let process = hirsel_meter::law_report::span("worker_process");
        if let Some(process) = &process {
            process.worker(&mut command);
        }
        let (output, timed_out, wall_time) = execute(&mut command, self.timeout, budget)?;
        hirsel_meter::cache::record(
            hirsel_meter::cache::CacheCount::ExecuteNs,
            wall_time.as_nanos().min(u64::MAX as u128) as u64,
        );
        #[cfg(hirsel_fault_laws)]
        if let Some(receipt) = fixture {
            drop(command);
            receipt.verify()?;
        }
        let outcome_record = read_outcome_fd(outcome_file);
        if let Some(writer) = sealed_writer {
            #[expect(
                clippy::disallowed_methods,
                reason = "the credential writer only feeds the child; the run's outcome comes from the child"
            )]
            let _ = writer.join();
        }
        drop(process);
        let _timing = hirsel_meter::law_report::span("worker_cleanup");
        let laws = if self.foreign {
            LawReport::Foreign
        } else {
            laws.as_ref()
                .map_or_else(LawReport::default, LawCapture::report)
        };
        let coverage_report = coverage
            .as_ref()
            .map_or_else(RunCoverage::default, CoverageCapture::report);
        drop(directory);
        use std::os::unix::process::ExitStatusExt;
        Ok(Ran {
            status: output.status.into_raw(),
            stdout: output.stdout,
            stderr: output.stderr,
            timed_out,
            wall_time,
            laws,
            coverage: coverage_report,
            sweep_failure: None,
            outcome_record,
        })
    }
}

fn attach_child_fds(
    command: &mut Command,
    slots: &InheritedSlots,
    sealed_creds: &[SealedCred],
    places: Option<(&hirsel_launch::places::Harness, bool)>,
) -> io::Result<(Option<std::thread::JoinHandle<()>>, std::fs::File, i32)> {
    slots.pass(command)?;
    let mut next_slot = slots.above();
    let sealed_writer = attach_sealed_creds(sealed_creds, next_slot, command)?;
    if !sealed_creds.is_empty() {
        next_slot += 1;
    }
    let outcome_file = attach_outcome_fd(next_slot, command)?;
    next_slot += 1;
    // `Harness::connect` allocates with `F_DUPFD_CLOEXEC` at or above `floor`,
    // so every fixed `dup2` target slot must be reserved and attached first.
    if let Some((harness, seed)) = places {
        harness.connect(command, next_slot, seed)?;
    }
    Ok((sealed_writer, outcome_file, next_slot))
}

fn attach_outcome_fd(slot: i32, command: &mut Command) -> io::Result<std::fs::File> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;

    let file = tempfile::tempfile()?;
    // SAFETY: fcntl duplicates the temp file descriptor at or above slot+1 with CLOEXEC.
    let raw = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_DUPFD_CLOEXEC, slot + 1) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: F_DUPFD_CLOEXEC returned a fresh descriptor owned by this scope.
    let child_fd = unsafe { OwnedFd::from_raw_fd(raw) };
    command.env(
        hirsel_observation_format::outcome::OUTCOME_FD_ENV,
        slot.to_string(),
    );
    // SAFETY: dup2 is async-signal-safe and `child_fd` stays owned by the closure until drop.
    unsafe {
        command.pre_exec(move || {
            if libc::dup2(child_fd.as_raw_fd(), slot) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(file)
}

fn read_outcome_fd(mut file: std::fs::File) -> Option<Vec<u8>> {
    use std::io::Seek;
    file.seek(io::SeekFrom::Start(0)).ok()?;
    let mut bytes = Vec::new();
    let limit = hirsel_observation_format::outcome::MAX_OUTCOME_BYTES as u64;
    file.take(limit).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

fn attach_sealed_creds(
    creds: &[SealedCred],
    slot: i32,
    command: &mut Command,
) -> io::Result<Option<std::thread::JoinHandle<()>>> {
    use hirsel_core_net::secret_rights::{self, ENTRY_CRED, SECRET_RIGHTS_ENV, SecretRight};
    use std::io::Write;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;

    if creds.is_empty() {
        return Ok(None);
    }
    let mut rights = Vec::with_capacity(creds.len());
    for cred in creds {
        let material = std::fs::read(&cred.path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("sealed_creds fixture {}: {error}", cred.path.display()),
            )
        })?;
        rights.push(SecretRight {
            label: secret_rights::label(ENTRY_CRED, cred.index),
            policy: cred.policy.clone(),
            material: material.into(),
        });
    }
    let bytes = secret_rights::encode(&rights)?;
    let (read_end, mut write_end) = io::pipe()?;
    // SAFETY: fcntl duplicates an open descriptor at or above slot+1 with CLOEXEC.
    let raw = unsafe { libc::fcntl(read_end.as_raw_fd(), libc::F_DUPFD_CLOEXEC, slot + 1) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: F_DUPFD_CLOEXEC returned a fresh descriptor owned by this scope.
    let read = unsafe { OwnedFd::from_raw_fd(raw) };
    drop(read_end);
    command.env(
        SECRET_RIGHTS_ENV,
        secret_rights::designation(std::process::id() as i32, slot),
    );
    // SAFETY: dup2 is async-signal-safe and `read` stays owned by the closure until drop.
    unsafe {
        command.pre_exec(move || {
            if libc::dup2(read.as_raw_fd(), slot) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    if bytes.len() <= 4096 {
        write_end.write_all(&bytes)?;
        drop(write_end);
        Ok(None)
    } else {
        Ok(Some(std::thread::spawn(move || {
            let _ = write_end.write_all(&bytes);
        })))
    }
}

fn places_harness() -> io::Result<PathBuf> {
    let executable = hirsel_host_tools::compiler_executable()?;
    hirsel_core_driver::installation::Installed::discover(&executable)?
        .map(|installed| installed.libexec("places_harness"))
        .filter(|helper| helper.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "the test needs the places harness, which this hirsel installation does not ship",
            )
        })
}

fn private_directory(command: &mut Command) -> io::Result<tempfile::TempDir> {
    let directory = tempfile::Builder::new().prefix("hirsel-test-").tempdir()?;
    command.current_dir(directory.path());
    Ok(directory)
}

fn execute(
    command: &mut Command,
    timeout: Option<Duration>,
    budget: Option<&OutputBudget>,
) -> io::Result<(Output, bool, Duration)> {
    let start = Instant::now();
    let (output, timed_out) = capture_with(command, timeout, budget)?;
    Ok((output, timed_out, start.elapsed()))
}

pub fn capture(command: &mut Command, timeout: Option<Duration>) -> io::Result<(Output, bool)> {
    capture_with(command, timeout, None)
}

pub(super) struct OutputBudget {
    per_stream: usize,
    remaining: AtomicUsize,
}

impl OutputBudget {
    pub(super) fn new(per_stream: usize, total: usize) -> Self {
        Self {
            per_stream,
            remaining: AtomicUsize::new(total),
        }
    }

    fn read(&self, stream: &mut dyn Read, bytes: &mut Vec<u8>) -> io::Result<()> {
        let mut chunk = [0; 8192];
        loop {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Ok(());
            }
            if bytes.len() + n > self.per_stream
                || self
                    .remaining
                    .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                        left.checked_sub(n)
                    })
                    .is_err()
            {
                return Err(io::Error::other(
                    "remote test output exceeded its byte allowance",
                ));
            }
            bytes.extend_from_slice(&chunk[..n]);
        }
    }
}

fn capture_with(
    command: &mut Command,
    timeout: Option<Duration>,
    budget: Option<&OutputBudget>,
) -> io::Result<(Output, bool)> {
    if timeout.is_none() && budget.is_none() {
        return command.output().map(|output| (output, false));
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let started = Instant::now();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let output_error = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let read = |stream: &mut dyn Read| {
            let mut bytes = Vec::new();
            if let Some(budget) = budget {
                if let Err(error) = budget.read(stream, &mut bytes) {
                    output_error.store(true, Ordering::Relaxed);
                    return Err(error);
                }
            } else {
                stream.read_to_end(&mut bytes)?;
            }
            Ok::<_, io::Error>(bytes)
        };
        let out = scope.spawn(move || read(&mut stdout));
        let err = scope.spawn(move || read(&mut stderr));
        let (status, timed_out) = loop {
            if let Some(status) = child.try_wait()? {
                break (status, false);
            }
            let expired = timeout.is_some_and(|timeout| started.elapsed() >= timeout);
            if expired || output_error.load(Ordering::Relaxed) {
                child.kill()?;
                break (child.wait()?, expired);
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        Ok((
            Output {
                status,
                stdout: out
                    .join()
                    .map_err(|_| io::Error::other("test stdout reader panicked"))??,
                stderr: err
                    .join()
                    .map_err(|_| io::Error::other("test stderr reader panicked"))??,
            },
            timed_out,
        ))
    })
}
