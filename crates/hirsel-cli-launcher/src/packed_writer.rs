use crate::fd_message::{read_bounded, write_message};
use crate::toolchain::packed_place;
use hirsel_code_admission::AdmissionLimits;
use hirsel_code_admission::NativeSemantics;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::{exchange::ControlConnection, exchange::send_release_until};
use hirsel_core_driver::{
    NativeStop, code_admission::AdmissionStore, code_admission::Verdicts, installation::Installed,
};
use hirsel_core_ids::{
    CompilerIdentity, ContentHash,
    encoding::{encode_fixed, read_fixed},
};
use hirsel_pkg::installed::registration::Flavour;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

#[path = "host/packed_writer.rs"]
mod host;
#[doc(hidden)]
pub use host::run_packed_writer;
pub(crate) use host::{Writer, apply_memory_limit, process_memory_limit, release_process_memory};

#[derive(serde::Serialize, serde::Deserialize)]
struct Request {
    root: ContentHash,
    deadline_ns: u64,
    recipe: usize,
    objects: usize,
    bytes: u64,
    decoded: usize,
    members: usize,
    edges: usize,
}

impl Request {
    fn new(root: ContentHash, limits: &AdmissionLimits, until: Instant) -> io::Result<Self> {
        Ok(Self {
            root,
            deadline_ns: hirsel_host_tools::monotonic_ns()?
                .saturating_add(remaining(until)?.as_nanos().try_into().unwrap_or(u64::MAX)),
            recipe: limits.recipe_bytes,
            objects: limits.closure_objects,
            bytes: limits.object_bytes,
            decoded: limits.decoded_bytes,
            members: limits.members,
            edges: limits.edges,
        })
    }

    fn limits(&self) -> AdmissionLimits {
        let mut limits = hirsel_code_admission::limits::control_limits();
        limits.recipe_bytes = limits.recipe_bytes.min(self.recipe);
        limits.object_bytes = limits.object_bytes.min(self.bytes);
        limits.closure_objects = limits.closure_objects.min(self.objects);
        limits.outstanding = limits.closure_objects;
        limits.decoded_bytes = limits.decoded_bytes.min(self.decoded);
        limits.members = limits.members.min(self.members);
        limits.edges = limits.edges.min(self.edges);
        limits
    }
}

pub(crate) fn offline_limits(
    root: ContentHash,
    limits: &AdmissionLimits,
    until: Instant,
) -> io::Result<AdmissionLimits> {
    Ok(Request::new(root, limits, until)?.limits())
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Metadata {
    pub(crate) recipe: ContentHash,
    pub(crate) toolchain: ContentHash,
    pub(crate) key: ContentHash,
    pub(crate) digest: ContentHash,
    pub(crate) len: u64,
    pub(crate) built: bool,
    pub(crate) work: hirsel_meter::trace::AssemblyWork,
}

impl Metadata {
    pub(crate) fn check(&self, file: &File, root: ContentHash) -> Result<(), NativeStop> {
        if self.key != hirsel_code_admission::packed_build_key(root, self.toolchain)? {
            return Err(invalid("invalid packed compiler build identity").into());
        }
        if !host::sealed(file)? {
            return Err(invalid("unsealed packed compiler product").into());
        }
        if file.metadata()?.len() != self.len || self.len == 0 {
            return Err(invalid("packed compiler product length mismatch").into());
        }

        Ok(())
    }
}

pub(crate) fn session_cas() -> io::Result<tempfile::TempDir> {
    let cas = tempfile::tempdir()?;
    let limit = host::process_memory_limit();
    hirsel_store::Store::cas(cas.path())?
        .set_capacity(host::session_cache_capacity_for_memory_limit(limit))?;
    Ok(cas)
}

#[derive(serde::Serialize, serde::Deserialize)]
enum Reply {
    Complete(Metadata),
    Unsupported,
    Pack7(u32),
    Refused(String),
}

pub(crate) struct Product {
    pub(crate) file: File,
    pub(crate) meta: Metadata,
}

fn invalid(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn remaining(until: Instant) -> io::Result<Duration> {
    until
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or(io::ErrorKind::TimedOut.into())
}

fn readable(stream: &UnixStream, wait: Duration) -> io::Result<bool> {
    let mut fd = libc::pollfd {
        fd: stream.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: fd borrows the stream and stores one poll result.
    let ready = unsafe {
        libc::poll(
            &mut fd,
            1,
            i32::try_from(wait.as_millis()).unwrap_or(i32::MAX),
        )
    };
    if ready < 0 {
        let why = io::Error::last_os_error();
        if why.kind() != io::ErrorKind::Interrupted {
            return Err(why);
        }
    }
    Ok(ready > 0)
}

pub(crate) fn build(
    mut stream: UnixStream,
    root: ContentHash,
    limits: &AdmissionLimits,
    until: Instant,
    cancel: &AtomicBool,
    send: impl FnOnce(&mut UnixStream) -> Result<(), hirsel_code_admission::AdmissionError>,
) -> Result<Option<Product>, NativeStop> {
    if cancel.load(Ordering::Acquire) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "packed assembly cancelled").into());
    }
    let request = Request::new(root, limits, until)?;
    stream.set_write_timeout(Some(remaining(until)?))?;
    write_message(&mut stream, &encode_fixed(&request)?, &[])?;
    send(&mut stream)?;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(
                io::Error::new(io::ErrorKind::Interrupted, "packed assembly cancelled").into(),
            );
        }
        if readable(&stream, remaining(until)?.min(Duration::from_millis(20)))? {
            break;
        }
    }
    stream.set_read_timeout(Some(remaining(until)?))?;
    let (frame, mut files) = read_bounded(&mut stream, crate::operator::MAX_FRAME as usize)?;
    match read_fixed::<Reply>(&frame)? {
        Reply::Complete(meta)
            if files.len() == 1 && meta.recipe == root && meta.len <= limits.object_bytes =>
        {
            let file = File::from(files.remove(0));
            meta.check(&file, root)?;
            Ok(Some(Product { file, meta }))
        }
        Reply::Pack7(row) if files.is_empty() => {
            let &(symbol, class) = hirsel_mod::ROWS
                .get(row as usize)
                .filter(|_| !hirsel_mod::Mask::PROVIDER.admits_row(row, true))
                .ok_or_else(|| invalid("invalid PACK-7 row"))?;
            Err(NativeStop::Pack7 {
                row,
                symbol,
                class: crate::toolchain::pack7_class_name(class),
            })
        }
        Reply::Unsupported if files.is_empty() => Ok(None),
        Reply::Refused(why) if files.is_empty() => Err(NativeStop::Entry(why)),
        _ => Err(invalid("invalid packed compiler response").into()),
    }
}

/// One compiler for a run of preflights. The installation's resident compiler
/// serves them when it listens. Otherwise one private compiler process serves
/// every request, so its admitted objects, verdicts and compiled units carry
/// from one template to the next.
#[derive(Default)]
pub(crate) struct Session {
    private: Option<Writer>,
    #[cfg(test)]
    staging: Option<PathBuf>,
}

impl Session {
    #[cfg(test)]
    pub(crate) fn in_dir(staging: PathBuf) -> Self {
        Self {
            private: None,
            staging: Some(staging),
        }
    }

    fn stream(&mut self, installed: &Installed) -> io::Result<UnixStream> {
        if let Some(writer) = &self.private {
            return writer.connect();
        }
        #[cfg(test)]
        if let Some(staging) = self.staging.clone() {
            return self
                .private
                .insert(Writer::start_session_in(installed, staging)?)
                .connect();
        }
        if let Some(stream) = host::connect(installed)? {
            return Ok(stream);
        }
        self.private
            .insert(Writer::start(installed, None)?)
            .connect()
    }
}

pub(crate) fn preflight(
    session: &mut Session,
    installed: &Installed,
    store: &CodeStore,
    root: ContentHash,
    limits: &AdmissionLimits,
) -> Result<Option<Product>, NativeStop> {
    let stream = session.stream(installed)?;
    let timeout = Duration::from_millis(hirsel_config_schema::host_v1::DEFAULT_ADMISSION_MS);
    let until = Instant::now() + limits.timeout.map_or(timeout, |d| d.min(timeout));
    build(
        stream,
        root,
        limits,
        until,
        &AtomicBool::new(false),
        |stream| send_release_until(stream, store, root, limits, until),
    )
}

struct CachedEntry {
    sealed: hirsel_host_tools::SealedFile,
    recipe: ContentHash,
    toolchain: ContentHash,
    digest: ContentHash,
    len: u64,
    work: hirsel_meter::trace::AssemblyWork,
    used: AtomicU64,
}

impl CachedEntry {
    fn open(&self, key: ContentHash, built: bool) -> io::Result<Product> {
        Ok(Product {
            file: File::open(self.sealed.path()?)?,
            meta: Metadata {
                recipe: self.recipe,
                toolchain: self.toolchain,
                key,
                digest: self.digest,
                len: self.len,
                built,
                work: self.work,
            },
        })
    }
}

#[derive(Clone)]
enum CachedOutcome {
    Ready(Arc<CachedEntry>),
    Pack7(u32),
    Refused(String),
}

#[derive(Default)]
struct Flight {
    outcome: Mutex<Option<CachedOutcome>>,
    ready: Condvar,
}

#[derive(Default)]
struct CacheState {
    index: HashMap<ContentHash, Arc<CachedEntry>>,
    flights: HashMap<ContentHash, Arc<Flight>>,
    retained: u64,
    clock: u64,
}

struct PackedCache {
    budget: u64,
    state: Mutex<CacheState>,
}

impl PackedCache {
    fn global() -> &'static Self {
        static CACHE: OnceLock<PackedCache> = OnceLock::new();
        CACHE.get_or_init(|| Self {
            budget: process_memory_limit().map_or(2 << 30, |l| (l / 8).min(2 << 30)),
            state: Mutex::default(),
        })
    }

    fn obtain(
        &self,
        key: ContentHash,
        deadline: Instant,
        cancel: &AtomicBool,
        build: impl FnOnce() -> Result<Arc<CachedEntry>, CachedOutcome>,
    ) -> io::Result<Result<Product, CachedOutcome>> {
        let flight = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = state.index.get(&key).cloned() {
                state.clock += 1;
                entry.used.store(state.clock, Ordering::Relaxed);
                return Ok(Ok(entry.open(key, false)?));
            }
            if let Some(existing) = state.flights.get(&key).cloned() {
                drop(state);
                let mut done = existing.outcome.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(outcome) = done.clone() {
                        return match outcome {
                            CachedOutcome::Ready(entry) => Ok(Ok(entry.open(key, false)?)),
                            other => Ok(Err(other)),
                        };
                    }
                    if cancel.load(Ordering::Acquire) {
                        return Err(io::Error::new(
                            io::ErrorKind::Interrupted,
                            "packed assembly cancelled",
                        ));
                    }
                    let wait = remaining(deadline)?.min(Duration::from_millis(20));
                    done = existing
                        .ready
                        .wait_timeout(done, wait)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
            }
            let flight = Arc::new(Flight::default());
            state.flights.insert(key, flight.clone());
            flight
        };

        struct Cleanup<'a>(
            &'a PackedCache,
            ContentHash,
            Arc<Flight>,
            Option<CachedOutcome>,
        );
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                let outcome = self
                    .3
                    .take()
                    .unwrap_or_else(|| CachedOutcome::Refused("packed assembly aborted".into()));
                let mut state = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
                if let CachedOutcome::Ready(entry) = &outcome {
                    state.clock += 1;
                    entry.used.store(state.clock, Ordering::Relaxed);
                    while state.retained.saturating_add(entry.len) > self.0.budget
                        && !state.index.is_empty()
                    {
                        let Some((&oldest, _)) = state
                            .index
                            .iter()
                            .min_by_key(|(_, e)| e.used.load(Ordering::Relaxed))
                        else {
                            break;
                        };
                        if let Some(evicted) = state.index.remove(&oldest) {
                            state.retained = state.retained.saturating_sub(evicted.len);
                        }
                    }
                    state.retained = state.retained.saturating_add(entry.len);
                    state.index.insert(self.1, entry.clone());
                }
                state.flights.remove(&self.1);
                drop(state);
                *self.2.outcome.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
                self.2.ready.notify_all();
            }
        }
        let mut guard = Cleanup(self, key, flight, None);
        let outcome = match build() {
            Ok(entry) => CachedOutcome::Ready(entry),
            Err(err) => err,
        };
        guard.3 = Some(outcome.clone());
        drop(guard);
        match outcome {
            CachedOutcome::Ready(entry) => Ok(Ok(entry.open(key, true)?)),
            other => Ok(Err(other)),
        }
    }
}

fn seal_packed_module(hmod: &[u8]) -> io::Result<hirsel_host_tools::SealedFile> {
    let mut sealed = hirsel_host_tools::SealedFile::new(c"hirsel-packed-mod")?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(sealed.path()?)?
        .write_all(hmod)?;
    sealed.seal()?;
    Ok(sealed)
}

struct Compiler {
    identity: CompilerIdentity,
    store: AdmissionStore,
    passes: Verdicts,
    #[allow(dead_code)]
    cas: Option<tempfile::TempDir>,
}

impl Compiler {
    fn request(
        &self,
        mut stream: UnixStream,
        private: bool,
        _source_store: Option<OwnedFd>,
    ) -> io::Result<()> {
        let timeout = Duration::from_millis(hirsel_config_schema::host_v1::DEFAULT_ADMISSION_MS);
        stream.set_read_timeout(Some(timeout))?;
        let (bytes, fds) = read_bounded(&mut stream, std::mem::size_of::<Request>())?;
        if !fds.is_empty() {
            return Err(invalid("compiler build request contains descriptors"));
        }
        let request: Request = read_fixed(&bytes)?;
        let duration = Duration::from_nanos(
            request
                .deadline_ns
                .saturating_sub(hirsel_host_tools::monotonic_ns()?),
        );
        let duration = if private {
            duration
        } else {
            duration.min(timeout)
        };
        let deadline = Instant::now()
            .checked_add(duration)
            .ok_or_else(|| invalid("invalid compiler deadline"))?;
        let limits = request.limits();
        let mut connection = ControlConnection::local(stream);
        let admitted = self
            .store
            .admit_for_runtime(
                &mut connection,
                &limits,
                deadline,
                &NativeSemantics,
                false,
                None,
                None,
                Some(request.root),
                None,
                &self.passes,
            )
            .map_err(io::Error::other)?;
        let mut stream = connection.into_stream()?;
        let (release, lease) = admitted.into_parts();
        let launch = &release.recipe().launch;
        if launch.target != hirsel_code::TARGET.triple() {
            return Err(invalid("packed compiler requires a local target"));
        }
        let installation = crate::toolchain::require_target_installation(
            "packed assembly",
            &launch.target,
            Flavour::PLAIN,
        )
        .map_err(io::Error::other)?;
        if !packed_place::is_packed_serving_release(&release).map_err(io::Error::other)? {
            stream.set_write_timeout(Some(remaining(deadline)?))?;
            return write_message(&mut stream, &encode_fixed(&Reply::Unsupported)?, &[]);
        }
        let toolchain =
            packed_place::packed_toolchain(self.identity, &launch.target, &installation)
                .map_err(io::Error::other)?;
        let key = hirsel_code_admission::packed_build_key(release.root(), toolchain)?;
        let cancel = AtomicBool::new(false);
        let obtained = std::thread::scope(|scope| {
            let (done, monitor) = std::sync::mpsc::channel::<()>();
            let (socket, stopped) = (&stream, &cancel);
            let watcher = scope.spawn(move || {
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                    monitor.recv_timeout(Duration::from_millis(20))
                {
                    if Instant::now() >= deadline
                        || readable(socket, Duration::ZERO).unwrap_or(true)
                    {
                        stopped.store(true, Ordering::Release);
                        break;
                    }
                }
            });
            let result = PackedCache::global().obtain(key, deadline, &cancel, || {
                let (wire_req, frame) = packed_place::request_from_admitted(
                    self.identity,
                    toolchain,
                    &release,
                    &lease,
                    &limits,
                )
                .map_err(|e| CachedOutcome::Refused(e.to_string()))?;
                let body_count = u64::try_from(wire_req.bodies.len()).unwrap_or(1).max(1);
                let wire_reply =
                    packed_place::assemble_packed_with_frame(&wire_req, Some(&frame), false)
                        .map_err(CachedOutcome::Refused)?;
                let (record, hmod) = packed_place::verify_packed_reply(
                    release.root(),
                    release.recipe_bytes().len() as u64,
                    toolchain,
                    &launch.target,
                    limits.decoded_bytes as u64,
                    wire_reply,
                )
                .map_err(|why| match packed_place::parse_pack7_refusal(&why) {
                    Some((row, _, _)) => CachedOutcome::Pack7(u32::from(row)),
                    None => CachedOutcome::Refused(why),
                })?;
                let sealed =
                    seal_packed_module(&hmod).map_err(|e| CachedOutcome::Refused(e.to_string()))?;
                Ok(Arc::new(CachedEntry {
                    sealed,
                    recipe: release.root(),
                    toolchain,
                    digest: record.digest,
                    len: hmod.len() as u64,
                    work: hirsel_meter::trace::AssemblyWork {
                        app_partitions_lowered: body_count,
                        installed_object_reads: 0,
                        std_lowered: 0,
                    },
                    used: AtomicU64::new(0),
                }))
            });
            let _ = done.send(());
            watcher.join().unwrap();
            result
        })?;
        stream.set_write_timeout(Some(remaining(deadline)?))?;
        let reply = match obtained {
            Ok(product) => {
                hirsel_meter::trace::count("packed products built", u64::from(product.meta.built));
                hirsel_meter::trace::count(
                    "packed products opened",
                    u64::from(!product.meta.built),
                );
                return write_message(
                    &mut stream,
                    &encode_fixed(&Reply::Complete(product.meta))?,
                    &[product.file.as_raw_fd()],
                );
            }
            Err(CachedOutcome::Pack7(row)) => Reply::Pack7(row),
            Err(CachedOutcome::Refused(why)) => Reply::Refused(why),
            Err(CachedOutcome::Ready(_)) => Reply::Refused("unexpected cache state".into()),
        };
        write_message(&mut stream, &encode_fixed(&reply)?, &[])
    }
}

pub(crate) fn send_lease(
    stream: &mut UnixStream,
    store: &CodeStore,
    release: &hirsel_core_driver::code_admission::RuntimeRelease,
    lease: &hirsel_core_driver::code_admission::ReleaseLease<'_>,
    limits: &AdmissionLimits,
    deadline: Instant,
) -> Result<(), hirsel_code_admission::AdmissionError> {
    use hirsel_code_admission::ObjectKind;
    use hirsel_code_admission::exchange::send_fetched_release;
    use std::io::Read;
    let staged: std::collections::BTreeMap<_, _> = lease.staged_objects().collect();
    send_fetched_release(
        stream,
        release.root(),
        release.recipe_bytes(),
        limits,
        deadline,
        |key, len, out| {
            let tag = match key.kind {
                ObjectKind::Group => 1,
                ObjectKind::Body => 2,
                ObjectKind::Annex => 3,
                ObjectKind::ForeignArchive => 4,
                ObjectKind::Value => 5,
                ObjectKind::Recipe => return Err(invalid("unexpected recipe in compiler Need")),
            };
            let path = staged
                .get(&key)
                .cloned()
                .unwrap_or_else(|| store.path(key.kind, key.hash));
            let input = File::open(path)?;
            if input.metadata()?.len() != len {
                return Err(invalid("compiler input length mismatch"));
            }
            out.write_all(&[tag])?;
            out.write_all(&key.hash.0)?;
            out.write_all(&len.to_le_bytes())?;
            if io::copy(&mut input.take(len), out)? != len {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            Ok(())
        },
    )
}

#[cfg(test)]
#[path = "packed_writer_laws.rs"]
pub(crate) mod laws;
