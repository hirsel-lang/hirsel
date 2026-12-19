use crate::fd_message::{read_bounded, write_message};
use hirsel_code_admission::AdmissionLimits;
use hirsel_code_admission::NativeSemantics;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::{exchange::ControlConnection, exchange::send_release_until};
use hirsel_core_driver::{
    NativeStop, code_admission::AdmissionStore, code_admission::Verdicts, installation::Installed,
    native::recipe_build::PackedProduct, native::recipe_build::PackedSource,
    native::recipe_build::packed_product,
};
use hirsel_core_ids::{
    CompilerIdentity, ContentHash,
    encoding::{encode_fixed, read_fixed},
};
use hirsel_pkg::installed::registration::Flavour;
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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

impl From<&PackedProduct> for Metadata {
    fn from(product: &PackedProduct) -> Self {
        Self {
            recipe: product.recipe(),
            toolchain: product.toolchain(),
            key: product.key(),
            digest: product.digest(),
            len: product.len(),
            built: product.built(),
            work: product.work(),
        }
    }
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
                class: hirsel_core_driver::module_placement::class_name(class),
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

struct Compiler {
    identity: CompilerIdentity,
    store: AdmissionStore,
    passes: Verdicts,
    cas: Option<tempfile::TempDir>,
}

impl Compiler {
    fn request(
        &self,
        mut stream: UnixStream,
        private: bool,
        source_store: Option<OwnedFd>,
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
        let (installation, mut options) = crate::toolchain::assembly_options(
            self.identity,
            "packed assembly",
            &launch.target,
            launch.backend,
            false,
            PathBuf::new(),
        )
        .map_err(io::Error::other)?;
        // Keep the directory open through emission. use_place_scratch retains
        // this cache solely for authenticated, exact-root receipt reads.
        if let Some(store) = &source_store {
            options.cas = hirsel_host_tools::fd_path(store)?;
        }
        // A private Session compiler reuses one bounded compile cache across
        // its requests so shared compiled units carry from one template to the
        // next and are reclaimed when the Session closes. A long-lived resident
        // compiler isolates each request's disposable CAS packs in a per-request
        // temp dir so they are unlinked immediately after assembly.
        let request_cas = match &self.cas {
            Some(shared) => {
                options.use_place_scratch(shared.path().to_path_buf());
                None
            }
            None => {
                let cas = tempfile::tempdir()?;
                options.use_place_scratch(cas.path().to_path_buf());
                Some(cas)
            }
        };
        installation.check_registered_runtime(&launch.target, Flavour::PLAIN)?;
        let cancel = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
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
            let result = packed_product(
                PackedSource::Admitted(&release, &lease),
                &limits,
                &options,
                Some(deadline),
                Some(&cancel),
            );
            let _ = done.send(());
            watcher.join().unwrap();
            result
        });
        drop(request_cas);
        stream.set_write_timeout(Some(remaining(deadline)?))?;
        let reply = match result {
            Ok(Some(product)) => {
                hirsel_meter::trace::count("packed products built", u64::from(product.built()));
                hirsel_meter::trace::count("packed products opened", u64::from(!product.built()));
                let meta = Metadata::from(&product);
                return write_message(
                    &mut stream,
                    &encode_fixed(&Reply::Complete(meta))?,
                    &[product.file().as_raw_fd()],
                );
            }
            Ok(None) => Reply::Unsupported,
            Err(NativeStop::Pack7 { row, .. }) => Reply::Pack7(row),
            Err(stop) => Reply::Refused(crate::toolchain::diagnostic(&stop)),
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
