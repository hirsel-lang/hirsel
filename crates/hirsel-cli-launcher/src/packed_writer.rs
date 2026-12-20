use crate::fd_message::{read_bounded, write_message};
use crate::toolchain::NativeStop;
use hirsel_code_admission::AdmissionLimits;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::installation::Installed;
use hirsel_core_ids::{
    ContentHash,
    encoding::{encode_fixed, read_fixed},
};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[path = "host/packed_writer.rs"]
mod host;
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
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Metadata {
    pub(crate) recipe: ContentHash,
    pub(crate) toolchain: ContentHash,
    pub(crate) key: ContentHash,
    pub(crate) digest: ContentHash,
    pub(crate) len: u64,
    pub(crate) built: bool,
    pub(crate) work: hirsel_code_admission::trace::AssemblyWork,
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

pub(crate) fn send_lease(
    stream: &mut UnixStream,
    store: &CodeStore,
    release: &crate::launcher::runtime_release::RuntimeRelease,
    lease: &hirsel_code_admission::receive::ReleaseLease<'_>,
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
