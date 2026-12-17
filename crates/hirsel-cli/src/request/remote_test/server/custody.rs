use super::{
    Key, Reply, build, results,
    signing::{Signer, Submission},
};
use crate::request::remote_test::Error;
use hirsel_config_schema::runner_profile_v1::RunnerProfileV1;
use hirsel_pkg::package_files::{open_directory, walk};
use std::collections::HashSet;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

const TEST_ATTEMPT: &str = "hirsel-test-attempt.service";
const BUILD_ATTEMPT: &str = "hirsel-build-attempt.service";
const VOLUME: &str = "run-hirselwork.mount";
const RUNTIME: &str = "/run/hirsel-runner";
const STATE: &str = "/var/lib/hirsel-runner";
const RECORDS: usize = 1 << 20;

pub(super) type Publisher = Arc<dyn Fn(&[u8], &[u8]) -> io::Result<()> + Send + Sync>;
type Publication = Receiver<io::Result<()>>;

/// A runner serves one role. Its attempt unit and input name never
/// overlap with the other role's.
pub(super) enum Role {
    Test(Option<Signer>),
    Build(Publisher),
}

impl Role {
    fn unit(&self) -> &'static str {
        match self {
            Role::Test(_) => TEST_ATTEMPT,
            Role::Build(_) => BUILD_ATTEMPT,
        }
    }

    fn input(&self) -> &'static str {
        match self {
            Role::Test(_) => "input",
            Role::Build(_) => "build-input",
        }
    }
}

enum Done {
    Results,
    Published,
    Failed(Vec<u8>),
}

enum Phase {
    Upload,
    Running(Instant),
    Publishing(Publication),
    Ready(Done),
    Retiring {
        upload_open: bool,
        publication: Option<Publication>,
    },
}

enum Work {
    Pending,
    Test(Submission),
    /// The supervisor's own descriptor for the admitted request, so the
    /// bytes it publishes are the bytes the worker compiled.
    Build(File),
}

struct Slot {
    _installation: File,
    key: Key,
    phase: Phase,
    work: Work,
    expires: Instant,
}

impl Slot {
    fn deadline(&self) -> Instant {
        match self.phase {
            Phase::Running(execution) => self.expires.min(execution),
            _ => self.expires,
        }
    }

    fn retire(&mut self) {
        self.phase = match std::mem::replace(&mut self.phase, Phase::Upload) {
            Phase::Upload => Phase::Retiring {
                upload_open: true,
                publication: None,
            },
            Phase::Publishing(publication) => Phase::Retiring {
                upload_open: false,
                publication: Some(publication),
            },
            retiring @ Phase::Retiring { .. } => retiring,
            Phase::Running(_) | Phase::Ready(_) => Phase::Retiring {
                upload_open: false,
                publication: None,
            },
        };
    }

    /// A retiring slot stays admitted until its upload closes and any
    /// publication finishes: a cancelled build can still publish, but never
    /// overlaps the next attempt.
    fn held(&mut self) -> bool {
        let Phase::Retiring {
            upload_open,
            publication,
        } = &mut self.phase
        else {
            return true;
        };
        if let Some(pending) = publication {
            match pending.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(Err(error)) => eprintln!("runner build publication: {error}"),
                _ => {}
            }
            *publication = None;
        }
        *upload_open
    }
}

pub(super) struct Custody {
    _lock: File,
    role: Role,
    journal: File,
    used: HashSet<Key>,
    slot: Option<Slot>,
    runtime: PathBuf,
    scratch: PathBuf,
    execution: Duration,
    custody: Duration,
}

enum Worker {
    Pending,
    Exited,
    Failed,
}

fn manager(args: &[&str]) -> io::Result<()> {
    #[expect(
        clippy::disallowed_methods,
        reason = "a fixed system tool, run in the operator's own session"
    )]
    let status = Command::new("/usr/bin/systemctl")
        .env_remove("NOTIFY_SOCKET")
        .arg("--no-ask-password")
        .args(args)
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "systemctl {}: {status}",
            args.join(" ")
        )));
    }
    Ok(())
}

fn retire(unit: &str) -> io::Result<()> {
    manager(&["stop", unit])?;
    match fs::read_to_string(format!("/sys/fs/cgroup/system.slice/{unit}/cgroup.events")) {
        Ok(events) if events.lines().any(|line| line == "populated 0") => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(io::Error::other("attempt cgroup has not emptied")),
    }
}

fn discard(unit: &str) -> io::Result<()> {
    retire(unit)?;
    manager(&["stop", VOLUME])?;
    for path in [
        Path::new(RUNTIME).join("input"),
        Path::new(RUNTIME).join("build-input"),
        Path::new(STATE).join("collected"),
    ] {
        match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            other => other?,
        }
    }
    Ok(())
}

fn worker(unit: &str) -> Result<Worker, Error> {
    #[expect(
        clippy::disallowed_methods,
        reason = "a fixed system tool, run in the operator's own session"
    )]
    let output = Command::new("/usr/bin/systemctl")
        .env_remove("NOTIFY_SOCKET")
        .args([
            "show",
            "-p",
            "ActiveState",
            "-p",
            "Job",
            "-p",
            "SubState",
            "-p",
            "Result",
            "--",
            unit,
        ])
        .output()?;
    if !output.status.success() {
        return Err("cannot inspect attempt custody".into());
    }
    let state = std::str::from_utf8(&output.stdout)?;
    let has = |field| state.lines().any(|line| line == field);
    // The manager can queue the start behind the scratch mount. An
    // inactive unit with a pending job has not finished its attempt.
    if has("ActiveState=activating")
        || state
            .lines()
            .any(|line| line.strip_prefix("Job=").is_some_and(|job| !job.is_empty()))
    {
        Ok(Worker::Pending)
    } else if has("ActiveState=active") && has("SubState=exited") && has("Result=success") {
        Ok(Worker::Exited)
    } else {
        Ok(Worker::Failed)
    }
}

fn spool(scratch: &Path, name: &str, limit: usize) -> Result<Vec<u8>, Error> {
    Ok(walk(&open_directory(scratch)?, Path::new(name))
        .and_then(|entry| entry.read_vec(limit))
        .map_err(|e| e.explain("build attempt", name))?
        .0)
}

fn retained(request: &File) -> io::Result<Vec<u8>> {
    let length = usize::try_from(request.metadata()?.len())
        .ok()
        .filter(|length| (1..=build::REQUEST_BYTES).contains(length))
        .ok_or_else(|| io::Error::other("retained build request changed size"))?;
    let mut bytes = vec![0; length];
    request.read_exact_at(&mut bytes, 0)?;
    Ok(bytes)
}

/// Only after the attempt cgroup is empty: nothing can still write the
/// result the supervisor signs.
fn built(scratch: &Path, work: &Work, exited: bool) -> Result<(Vec<u8>, Vec<u8>), Vec<u8>> {
    if !exited {
        return Err(spool(scratch, build::DIAGNOSTIC, build::DIAGNOSTIC_BYTES)
            .unwrap_or_else(|_| b"the build worker stopped without a diagnostic".to_vec()));
    }
    let Work::Build(request) = work else {
        return Err(b"the runner retained no build request".to_vec());
    };
    let request = retained(request).map_err(|e| build::bounded(e.to_string()))?;
    let result = spool(scratch, build::RESULT, build::RESULT_BYTES)
        .map_err(|e| build::bounded(format!("the build worker left no admissible result: {e}")))?;
    Ok((request, result))
}

fn publish(publisher: &Publisher, request: Vec<u8>, result: Vec<u8>) -> Publication {
    let (done, publication) = mpsc::sync_channel(1);
    let publisher = publisher.clone();
    // A failed spawn drops the sender, which reads as a failed publication.
    let _ = std::thread::Builder::new()
        .name("build-publisher".into())
        .spawn(move || {
            let _ = done.send(publisher(&request, &result));
        });
    publication
}

impl Custody {
    pub(super) fn recover(role: Role, profile: &RunnerProfileV1) -> Result<Self, Error> {
        let state = Path::new(STATE);
        let lock = File::open(state)?;
        lock.try_lock()?;
        discard(role.unit())?;
        let journal = File::options()
            .create(true)
            .read(true)
            .append(true)
            .open(state.join("admitted"))?;
        lock.sync_all()?;
        let mut keys = Vec::new();
        (&journal)
            .take((32 * RECORDS + 1) as u64)
            .read_to_end(&mut keys)?;
        if keys.len() % 32 != 0 {
            return Err("invalid or over-budget runner admission journal".into());
        }
        let used: HashSet<_> = keys
            .chunks_exact(32)
            .map(|key| key.try_into().unwrap())
            .collect();
        if used.len() != keys.len() / 32 {
            return Err("duplicate entry in runner admission journal".into());
        }
        Ok(Self {
            _lock: lock,
            role,
            journal,
            used,
            slot: None,
            runtime: RUNTIME.into(),
            scratch: "/run/hirselwork/attempt".into(),
            execution: Duration::from_millis(profile.execution_ms),
            custody: Duration::from_millis(profile.custody_ms),
        })
    }

    pub(super) fn reserve(
        &mut self,
        key: Key,
        now: Instant,
    ) -> Result<(tempfile::NamedTempFile, Instant), u16> {
        if self.used.contains(&key) {
            return Err(409);
        }
        if self.slot.is_some() {
            return Err(429);
        }
        if self.used.len() >= RECORDS {
            return Err(503);
        }
        let installation = File::open(self.runtime.join("admission.lock")).map_err(|_| 503u16)?;
        installation
            .try_lock_shared()
            .map_err(|error| match error {
                TryLockError::WouldBlock => 429u16,
                TryLockError::Error(_) => 503u16,
            })?;
        let expires = now.checked_add(self.custody).ok_or(503u16)?;
        let file = tempfile::Builder::new()
            .prefix("upload-")
            .tempfile_in(&self.runtime)
            .map_err(|_| 503u16)?;
        // Persist before the manager can run anything. A partial write or sync
        // failure requires restart and recovery before further admission.
        self.journal
            .write_all(&key)
            .and_then(|_| self.journal.sync_data())
            .unwrap_or_else(|e| {
                eprintln!("runner admission journal: {e}");
                std::process::exit(1)
            });
        self.used.insert(key);
        self.slot = Some(Slot {
            _installation: installation,
            key,
            phase: Phase::Upload,
            work: Work::Pending,
            expires,
        });
        Ok((file, expires))
    }

    /// `upload` is the server's verdict on the received body: 400 when it
    /// is incomplete, 422 when a build request fails validation.
    pub(super) fn uploaded(
        &mut self,
        key: Key,
        input: tempfile::NamedTempFile,
        upload: Result<(), u16>,
    ) -> Result<Instant, u16> {
        let unit = self.role.unit();
        let started = self.start(key, input, upload, Instant::now, || {
            manager(&["start", "--no-block", unit])
        });
        if started.is_err() {
            self.cancel(key)?;
        }
        started
    }

    fn start(
        &mut self,
        key: Key,
        input: tempfile::NamedTempFile,
        upload: Result<(), u16>,
        now: impl Fn() -> Instant,
        launch: impl FnOnce() -> io::Result<()>,
    ) -> Result<Instant, u16> {
        let slot = self.slot.as_mut().filter(|s| s.key == key).ok_or(409u16)?;
        let uploading = matches!(slot.phase, Phase::Upload);
        slot.phase = Phase::Retiring {
            upload_open: false,
            publication: None,
        };
        if !uploading || now() >= slot.expires {
            return Err(503);
        }
        upload?;
        slot.work = match &self.role {
            Role::Test(Some(_)) => {
                Work::Test(Submission::read(input.as_file()).map_err(|_| 400u16)?)
            }
            Role::Test(None) => Work::Pending,
            Role::Build(_) => Work::Build(input.as_file().try_clone().map_err(|_| 503u16)?),
        };
        input
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o640))
            .map_err(|_| 503u16)?;
        #[expect(
            clippy::disallowed_methods,
            reason = "/run is tmpfs: publishes nothing a reader trusts after a crash"
        )]
        input
            .persist(self.runtime.join(self.role.input()))
            .map_err(|_| 503u16)?;
        let started = now();
        if started >= slot.expires {
            return Err(503);
        }
        let execution_deadline = started.checked_add(self.execution).ok_or(503u16)?;
        launch().map_err(|_| 503u16)?;
        slot.phase = Phase::Running(execution_deadline);
        Ok(slot.expires)
    }

    pub(super) fn refresh(&mut self) -> Result<(), Error> {
        let unit = self.role.unit();
        self.refresh_at(
            Instant::now,
            || worker(unit),
            || retire(unit),
            || discard(unit),
        )
    }

    fn refresh_at(
        &mut self,
        now: impl Fn() -> Instant,
        observe: impl FnOnce() -> Result<Worker, Error>,
        reap: impl FnOnce() -> io::Result<()>,
        cleanup: impl FnOnce() -> io::Result<()>,
    ) -> Result<(), Error> {
        let Some(slot) = &mut self.slot else {
            return Ok(());
        };
        if now() >= slot.deadline() {
            slot.retire();
        }
        match &slot.phase {
            Phase::Retiring { .. } => return self.finish_retiring(cleanup).map_err(Into::into),
            Phase::Publishing(publication) => {
                let done = match publication.try_recv() {
                    Err(TryRecvError::Empty) => return Ok(()),
                    Ok(Ok(())) => Done::Published,
                    Ok(Err(error)) => {
                        Done::Failed(build::bounded(format!("build publication failed: {error}")))
                    }
                    Err(TryRecvError::Disconnected) => {
                        Done::Failed(b"build publication stopped".to_vec())
                    }
                };
                slot.phase = Phase::Ready(done);
                return Ok(());
            }
            Phase::Running(_) => {}
            _ => return Ok(()),
        }
        let worker = observe()?;
        if now() >= slot.deadline() {
            slot.retire();
            return self.finish_retiring(cleanup).map_err(Into::into);
        }
        let exited = match worker {
            Worker::Pending => return Ok(()),
            Worker::Exited => true,
            Worker::Failed => false,
        };
        match &self.role {
            Role::Build(publisher) => {
                reap()?;
                let work = std::mem::replace(&mut slot.work, Work::Pending);
                let outcome = built(&self.scratch, &work, exited);
                if now() >= slot.expires {
                    slot.retire();
                    return self.finish_retiring(cleanup).map_err(Into::into);
                }
                slot.phase = match outcome {
                    Ok((request, result)) => Phase::Publishing(publish(publisher, request, result)),
                    Err(diagnostic) => Phase::Ready(Done::Failed(diagnostic)),
                };
            }
            Role::Test(signer) if exited => {
                reap()?;
                if let (Some(signer), Work::Test(submission)) =
                    (signer, std::mem::replace(&mut slot.work, Work::Pending))
                {
                    if let Err(error) = signer.completed(submission) {
                        eprintln!("runner withheld tester signature: {error}");
                    }
                    let _ = fs::remove_file(Path::new(STATE).join("collected"));
                }
                if now() < slot.expires {
                    slot.phase = Phase::Ready(Done::Results);
                } else {
                    slot.retire();
                    self.finish_retiring(cleanup)?;
                }
            }
            Role::Test(_) => {
                slot.retire();
                self.finish_retiring(cleanup)?;
            }
        }
        Ok(())
    }

    pub(super) fn refresh_in(&self) -> Duration {
        let poll = Duration::from_millis(250);
        self.slot
            .as_ref()
            .filter(|slot| !matches!(slot.phase, Phase::Retiring { .. }))
            .map_or(poll, |slot| {
                poll.min(slot.deadline().saturating_duration_since(Instant::now()))
            })
    }

    fn finish_retiring(&mut self, cleanup: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        if self
            .slot
            .as_mut()
            .is_some_and(|s| matches!(s.phase, Phase::Retiring { .. }) && !s.held())
        {
            cleanup()?;
            self.slot = None;
        }
        Ok(())
    }

    pub(super) fn cancel(&mut self, key: Key) -> Result<(), u16> {
        let unit = self.role.unit();
        self.cancel_at(key, || discard(unit))
    }

    fn cancel_at(&mut self, key: Key, cleanup: impl FnOnce() -> io::Result<()>) -> Result<(), u16> {
        if let Some(slot) = self.slot.as_mut().filter(|s| s.key == key) {
            slot.retire();
            self.finish_retiring(cleanup).map_err(|_| 503u16)?;
        } else if !self.used.contains(&key) {
            return Err(404);
        }
        Ok(())
    }

    pub(super) fn read(&self, key: Key, resource: &str) -> (Reply, Option<Instant>) {
        match self.read_slot(key, resource, Instant::now()) {
            Ok((reply, expires)) => (reply, Some(expires)),
            Err(status) => (Err(status), None),
        }
    }

    fn read_slot(&self, key: Key, resource: &str, now: Instant) -> Result<(Reply, Instant), u16> {
        let slot = self.slot.as_ref().filter(|s| s.key == key).ok_or_else(|| {
            if self.used.contains(&key) {
                503u16
            } else {
                404
            }
        })?;
        let deadline = slot.deadline();
        if now >= deadline || matches!(slot.phase, Phase::Retiring { .. }) {
            return Err(503);
        }
        let reply = match (&self.role, &slot.phase) {
            (Role::Build(_), _) if !resource.is_empty() => Err(404),
            (Role::Build(_), Phase::Ready(Done::Published)) => Ok((200, vec![])),
            (Role::Build(_), Phase::Ready(Done::Failed(diagnostic))) => {
                Ok((422, diagnostic.clone()))
            }
            (Role::Build(_), _) => Ok((202, vec![])),
            (Role::Test(_), Phase::Ready(_)) => results::read(resource, &self.scratch),
            (Role::Test(_), _)
                if resource
                    .strip_prefix("results?after=")
                    .is_some_and(|n| n.parse::<usize>().is_ok()) =>
            {
                Ok((204, vec![]))
            }
            (Role::Test(_), _) => Err(404),
        };
        Ok((reply, deadline))
    }
}

#[test]
fn runner_profile_absolute_deadline_covers_upload_execution_and_results() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let fence = path.join("admission.lock");
    File::create(&fence).unwrap();
    let installer = File::open(&fence).unwrap();
    let journal = path.join("admitted");
    let mut custody = Custody {
        _lock: File::open(path).unwrap(),
        role: Role::Test(None),
        journal: File::create(&journal).unwrap(),
        used: HashSet::new(),
        slot: None,
        runtime: path.to_owned(),
        scratch: path.join("scratch"),
        execution: Duration::from_secs(30),
        custody: Duration::from_secs(30),
    };
    let start = Instant::now();
    let at = |seconds| start + Duration::from_secs(seconds);
    let key = [1; 32];
    let (input, expires) = custody.reserve(key, at(0)).unwrap();
    assert_eq!(expires, at(30));
    assert!(matches!(
        installer.try_lock(),
        Err(TryLockError::WouldBlock)
    ));

    let expires = custody
        .start(key, input, Ok(()), || at(20), || Ok(()))
        .unwrap();
    let head = super::Response::new((202, vec![]), Some(expires))
        .head(at(20))
        .unwrap();
    assert!(
        head.contains("\r\nHirsel-Custody-Remaining-Ms: 10000\r\n"),
        "{head}"
    );
    assert_eq!(
        super::Response::new((202, vec![]), Some(expires)).head(at(30)),
        Err(503)
    );
    custody
        .refresh_at(
            || at(25),
            || Ok(Worker::Exited),
            || Ok(()),
            || panic!("early cleanup"),
        )
        .unwrap();
    fs::create_dir(&custody.scratch).unwrap();
    fs::write(custody.scratch.join("terminal.json"), br#"{"rows":0,"status":2,"diagnostic":"ready sentinel","target":"test","snapshot":"test","compiler":"test","checker":"test"}"#).unwrap();
    let (reply, until) = custody.read_slot(key, "results?after=0", at(29)).unwrap();
    let (status, body) = reply.unwrap();
    assert_eq!(status, 200);
    assert!(
        std::str::from_utf8(&body)
            .unwrap()
            .contains("ready sentinel")
    );
    assert_eq!(until, at(30));
    assert_eq!(
        custody
            .read_slot(key, "results?after=0", at(30))
            .unwrap_err(),
        503
    );

    let retired = custody.refresh_at(
        || at(30),
        || panic!("expired"),
        || panic!("expired"),
        || Err(io::Error::other("cgroup still populated")),
    );
    assert_eq!(retired.unwrap_err().to_string(), "cgroup still populated");
    assert!(matches!(
        installer.try_lock(),
        Err(TryLockError::WouldBlock)
    ));
    assert_eq!(custody.reserve([2; 32], at(30)).unwrap_err(), 429);
    custody
        .refresh_at(
            || at(31),
            || panic!("retiring"),
            || panic!("retiring"),
            || {
                fs::remove_dir_all(path.join("scratch"))?;
                fs::remove_file(path.join("input"))
            },
        )
        .unwrap();
    installer.try_lock().unwrap();
    assert_eq!(custody.reserve([2; 32], at(31)).unwrap_err(), 429);
    assert_eq!(fs::read(&journal).unwrap(), key);
    installer.unlock().unwrap();

    let (input, _) = custody.reserve([2; 32], at(31)).unwrap();
    custody
        .refresh_at(
            || at(61),
            || panic!("upload"),
            || panic!("upload"),
            || panic!("upload is still open"),
        )
        .unwrap();
    assert!(matches!(
        installer.try_lock(),
        Err(TryLockError::WouldBlock)
    ));
    assert_eq!(
        custody.start(
            [2; 32],
            input,
            Ok(()),
            || at(61),
            || panic!("expired upload must never start")
        ),
        Err(503)
    );
    custody.finish_retiring(|| Ok(())).unwrap();
    assert!(!path.join("input").exists());
    installer.try_lock().unwrap();
    assert_eq!(custody.reserve(key, at(61)).unwrap_err(), 409);
}

#[cfg(test)]
mod build_tests {
    use super::*;
    use std::sync::Mutex;

    struct Bench {
        _dir: tempfile::TempDir,
        custody: Custody,
        seen: Arc<Mutex<Vec<(Vec<u8>, Vec<u8>)>>>,
        release: mpsc::Sender<io::Result<()>>,
        start: Instant,
    }

    impl Bench {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().to_owned();
            File::create(path.join("admission.lock")).unwrap();
            fs::create_dir(path.join("scratch")).unwrap();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let (release, gate) = mpsc::channel();
            let gate = Mutex::new(gate);
            let record = seen.clone();
            let publisher: Publisher = Arc::new(move |request: &[u8], result: &[u8]| {
                record
                    .lock()
                    .unwrap()
                    .push((request.to_vec(), result.to_vec()));
                gate.lock().unwrap().recv().unwrap()
            });
            let custody = Custody {
                _lock: File::open(&path).unwrap(),
                role: Role::Build(publisher),
                journal: File::create(path.join("admitted")).unwrap(),
                used: HashSet::new(),
                slot: None,
                runtime: path.clone(),
                scratch: path.join("scratch"),
                execution: Duration::from_secs(30),
                custody: Duration::from_secs(60),
            };
            Self {
                _dir: dir,
                custody,
                seen,
                release,
                start: Instant::now(),
            }
        }

        fn at(&self, seconds: u64) -> Instant {
            self.start + Duration::from_secs(seconds)
        }

        fn admit(&mut self, key: Key, request: &[u8]) {
            let (mut input, _) = self.custody.reserve(key, self.at(0)).unwrap();
            input.write_all(request).unwrap();
            let at = self.at(1);
            self.custody
                .start(key, input, Ok(()), || at, || Ok(()))
                .unwrap();
        }

        fn get(&self, key: Key, seconds: u64) -> Result<(u16, Vec<u8>), u16> {
            self.custody.read_slot(key, "", self.at(seconds))?.0
        }

        fn exited(&mut self, seconds: u64, reap: io::Result<()>) -> Result<(), Error> {
            let at = self.at(seconds);
            self.custody.refresh_at(
                || at,
                || Ok(Worker::Exited),
                || reap,
                || panic!("a finished build keeps custody"),
            )
        }

        fn settle(&mut self, key: Key, seconds: u64) -> (u16, Vec<u8>) {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let at = self.at(seconds);
                self.custody
                    .refresh_at(
                        || at,
                        || panic!("publishing"),
                        || panic!("publishing"),
                        || Ok(()),
                    )
                    .unwrap();
                match self.get(key, seconds) {
                    Ok((202, _)) if Instant::now() < deadline => std::thread::yield_now(),
                    reply => return reply.unwrap(),
                }
            }
        }
    }

    #[test]
    fn build_publishes_the_retained_request_only_after_its_cgroup_empties() {
        let mut bench = Bench::new();
        let key = [7; 32];
        bench.admit(key, b"admitted request");
        let path = bench.custody.runtime.join("build-input");
        assert_eq!(fs::read(&path).unwrap(), b"admitted request");
        let swapped = bench.custody.runtime.join("swapped");
        fs::write(&swapped, b"replacement request").unwrap();
        fs::rename(&swapped, &path).unwrap();
        fs::write(
            bench.custody.scratch.join(build::RESULT),
            b"compiled result",
        )
        .unwrap();

        let refused = bench.exited(5, Err(io::Error::other("attempt cgroup has not emptied")));
        assert_eq!(
            refused.unwrap_err().to_string(),
            "attempt cgroup has not emptied"
        );
        assert!(bench.seen.lock().unwrap().is_empty());
        assert_eq!(bench.get(key, 5), Ok((202, vec![])));

        bench.exited(6, Ok(())).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while bench.seen.lock().unwrap().is_empty() {
            assert!(Instant::now() < deadline, "publisher never ran");
            std::thread::yield_now();
        }
        assert_eq!(bench.get(key, 7), Ok((202, vec![])));
        bench.release.send(Ok(())).unwrap();
        assert_eq!(bench.settle(key, 8), (200, vec![]));
        assert_eq!(
            *bench.seen.lock().unwrap(),
            [(b"admitted request".to_vec(), b"compiled result".to_vec())]
        );
        assert_eq!(bench.get(key, 60), Err(503));
    }

    #[test]
    fn build_failures_answer_422_and_only_a_compiled_result_publishes() {
        let mut bench = Bench::new();
        bench.admit([1; 32], b"refused request");
        fs::write(
            bench.custody.scratch.join(build::DIAGNOSTIC),
            b"unknown partition",
        )
        .unwrap();
        let at = bench.at(5);
        bench
            .custody
            .refresh_at(|| at, || Ok(Worker::Failed), || Ok(()), || panic!("kept"))
            .unwrap();
        assert_eq!(
            bench.get([1; 32], 5),
            Ok((422, b"unknown partition".to_vec()))
        );
        assert!(bench.seen.lock().unwrap().is_empty());
        bench.custody.cancel_at([1; 32], || Ok(())).unwrap();
        assert!(bench.custody.slot.is_none());

        fs::remove_file(bench.custody.scratch.join(build::DIAGNOSTIC)).unwrap();
        bench.admit([2; 32], b"request without result");
        bench.exited(5, Ok(())).unwrap();
        let (status, _) = bench.get([2; 32], 5).unwrap();
        assert_eq!(status, 422);
        assert!(bench.seen.lock().unwrap().is_empty());
        bench.custody.cancel_at([2; 32], || Ok(())).unwrap();

        bench.admit([3; 32], b"request");
        fs::write(bench.custody.scratch.join(build::RESULT), b"result").unwrap();
        bench.exited(5, Ok(())).unwrap();
        bench
            .release
            .send(Err(io::Error::other("catalog moved")))
            .unwrap();
        let (status, diagnostic) = bench.settle([3; 32], 6);
        assert_eq!(status, 422);
        assert!(
            String::from_utf8(diagnostic)
                .unwrap()
                .contains("catalog moved"),
            "publication failure is reported"
        );
    }

    #[test]
    fn custody_expiring_during_reap_never_starts_publication() {
        let mut bench = Bench::new();
        let (published, calls) = mpsc::channel();
        bench.custody.role = Role::Build(Arc::new(move |_, _| {
            published.send(()).unwrap();
            Ok(())
        }));
        let key = [8; 32];
        bench.admit(key, b"request");
        fs::write(bench.custody.scratch.join(build::RESULT), b"result").unwrap();
        let now = std::cell::Cell::new(bench.at(5));
        let expires = bench.at(60);
        bench
            .custody
            .refresh_at(
                || now.get(),
                || Ok(Worker::Exited),
                || {
                    now.set(expires);
                    Ok(())
                },
                || Ok(()),
            )
            .unwrap();
        assert_eq!(bench.get(key, 60), Err(503));
        drop(bench);
        assert_eq!(calls.recv(), Err(mpsc::RecvError));
    }

    #[test]
    fn cancelling_a_publishing_build_holds_the_slot_until_publication_ends() {
        retire_during_publication(true);
    }

    #[test]
    fn custody_expiry_holds_the_slot_until_publication_ends() {
        retire_during_publication(false);
    }

    fn retire_during_publication(cancel: bool) {
        let mut bench = Bench::new();
        let key = [9; 32];
        bench.admit(key, b"request");
        fs::write(bench.custody.scratch.join(build::RESULT), b"result").unwrap();
        bench.exited(5, Ok(())).unwrap();
        let custody = &mut bench.custody;
        if cancel {
            custody.cancel_at(key, || panic!("early cleanup")).unwrap();
        }
        let seconds = if cancel { 6 } else { 60 };
        let at = bench.at(seconds);
        assert_eq!(bench.get(key, seconds), Err(503));
        assert_eq!(bench.custody.reserve([10; 32], at).unwrap_err(), 429);
        bench
            .custody
            .refresh_at(
                || at,
                || panic!("retiring"),
                || panic!("retiring"),
                || panic!("cleanup before publication ended"),
            )
            .unwrap();
        assert!(bench.custody.slot.is_some());

        bench.release.send(Ok(())).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        while bench.custody.slot.is_some() {
            assert!(Instant::now() < deadline, "publication never ended");
            let at = bench.at(seconds + 1);
            bench
                .custody
                .refresh_at(
                    || at,
                    || panic!("retiring"),
                    || panic!("retiring"),
                    || Ok(()),
                )
                .unwrap();
            std::thread::yield_now();
        }
        assert_eq!(bench.seen.lock().unwrap().len(), 1);
        assert_eq!(
            bench.custody.cancel_at(key, || panic!("already retired")),
            Ok(())
        );
        let next = bench.at(seconds + 2);
        bench.custody.reserve([10; 32], next).unwrap();
        assert_eq!(bench.custody.reserve(key, next).unwrap_err(), 409);
    }
}
