//! Private checked-guest transport. Only the supervisor can open the
//! designation store. The child sees an input copy and an output pipe.
use super::{EVALUATE_WORKER, Reply, run_with};
use crate::{EvaluateLimits, Limit, Refusal, Service, supervise::Capture, unavailable};
use hirsel_config_schema::install_layout::{GUEST_WORKER, LIBEXEC, compiler_installation};
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::hirsel_version::HirselVersion;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::{NamedTempFile, TempDir};

pub(crate) const UNBOUND: &str = "this hirsel pins no __evaluate-guest producer";
/// The largest source or provider inventory an installed producer carries.
const INVENTORY_BYTES: u64 = 1 << 20;

pub(crate) struct Producer {
    service: Service,
    executable: crate::pinned::Pinned,
    running: HirselVersion,
    store: TempDir,
    limit: u64,
    held: Mutex<u64>,
}

impl Producer {
    // Approval comes from the trusted builder, never a sibling file. The
    // private static executable contains the selected source providers.
    // The producer shares the caps, seats and private directory of `host`.
    pub(crate) fn open(
        path: &Path,
        manifest: &[u8],
        providers: &[u8],
        approved: ContentHash,
        running: HirselVersion,
        limit: u64,
        host: &Service,
    ) -> io::Result<Self> {
        let caps = host.caps;
        let store = tempfile::Builder::new()
            .prefix(&format!("guest-{approved}-"))
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(&host.scratch)?;
        let worker = store.path().join("producer");
        let mut source = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let metadata = source.metadata()?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err(io::Error::other("expected executable guest producer"));
        }
        let mut copy = File::create_new(&worker)?;
        io::copy(&mut source, &mut copy)?;
        copy.set_permissions(fs::Permissions::from_mode(0o500))?;
        drop(copy);
        let executable = crate::worker_digest(&worker)?;
        let observed = ContentHash::of_parts(
            "hirsel.closed-guest-install.v1",
            [
                EVALUATE_WORKER.as_bytes(),
                &executable.0,
                manifest,
                providers,
            ],
        );
        if observed != approved {
            return Err(io::Error::other("guest producer differs from binding"));
        }
        // No path visible to the child permits a write to this copy.
        let mut service = Service::new(
            worker.clone(),
            store.path().join("jobs"),
            caps,
            1,
            0,
            caps.input_bytes,
        );
        service.grant = host.grant.clone();
        Ok(Self {
            service,
            executable: crate::pinned::Pinned::new(
                EVALUATE_WORKER,
                crate::PinnedWorker {
                    path: worker,
                    digest: executable,
                },
            ),
            running,
            store,
            limit,
            held: Mutex::new(0),
        })
    }

    /// The producer installed with the `hirsel` at `compiler`:
    /// `libexec/hirsel/hirsel-guest` of its toolchain root, or of its own
    /// directory when it is not installed, with its two inventories.
    pub(crate) fn installed(
        compiler: &Path,
        approved: ContentHash,
        limit: u64,
        host: &Service,
    ) -> io::Result<Self> {
        let (installed, running) = compiler_installation(compiler)?;
        let root = installed
            .or_else(|| compiler.parent())
            .ok_or_else(|| io::Error::other("hirsel has no directory"))?
            .join(LIBEXEC);
        let inventory = |name: &str| -> io::Result<Vec<u8>> {
            let file = File::options()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(root.join(format!("{GUEST_WORKER}.{name}")))?;
            let mut bytes = vec![];
            file.take(INVENTORY_BYTES + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > INVENTORY_BYTES {
                return Err(io::Error::other("guest inventory exceeds its limit"));
            }
            Ok(bytes)
        };
        Self::open(
            &root.join(GUEST_WORKER),
            &inventory("manifest")?,
            &inventory("providers")?,
            approved,
            running,
            limit,
            host,
        )
    }

    pub(crate) fn evaluate(
        &self,
        input: &[u8],
        limits: EvaluateLimits,
        cancelled: &AtomicBool,
    ) -> Result<Reply, Refusal> {
        let caps = self.service.caps;
        let limits = limits
            .request(input, caps.input_bytes)
            .map_err(|_| Refusal::Limit(Limit::Input))?;
        if cancelled.load(Ordering::Acquire) {
            return Err(unavailable("cancelled"));
        }
        self.executable.verify()?;
        let key = submission(input);
        let mut output = Transfer::new(self, key, limits, cancelled);
        let limit = output.image_limit;
        run_with(
            &self.service,
            EVALUATE_WORKER,
            &[],
            caps,
            caps.diagnostics_bytes,
            cancelled,
            move |out| {
                for n in [
                    caps.input_bytes,
                    caps.diagnostics_bytes as u64,
                    input.len() as u64,
                ] {
                    out.write_all(&n.to_le_bytes())?;
                }
                out.write_all(input)?;
                out.write_all(&limit.to_le_bytes())?;
                if let Some((mut file, n)) = key.and_then(|k| self.accepted(k, limit)) {
                    out.write_all(&n.to_le_bytes())?;
                    if io::copy(&mut Read::by_ref(&mut file).take(n), out)? != n {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    Ok(())
                } else {
                    out.write_all(&0u64.to_le_bytes())
                }
            },
            &mut output,
            false,
            input.len() as u64,
        )
    }

    #[cfg(test)]
    pub(crate) fn jobs(&self) -> &Path {
        &self.service.scratch
    }

    /// The producer's service, once its executable still matches the pin,
    /// and the release it checks minimums against, for one `__check-library` run.
    pub(crate) fn library(&self) -> Result<(&Service, &HirselVersion), Refusal> {
        self.executable.verify()?;
        Ok((&self.service, &self.running))
    }

    fn accepted(&self, key: ContentHash, limit: u64) -> Option<(File, u64)> {
        let path = self.store.path().join(key.to_string());
        let mut file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .ok()?;
        let n = verified(&mut file, key, limit).ok()?;
        file.rewind().ok()?;
        Some((file, n))
    }
}

// Read only the bounded argument frame. The worker independently parses
// the submission and verifies its resolved semantic identity on each use.
fn submission(input: &[u8]) -> Option<ContentHash> {
    let mut r = crate::workspace::Reader(input);
    r.take(16).ok()?;
    r.component().ok()?;
    r.0.get(..32)?;
    Some(ContentHash::of_parts(
        "hirsel.closed-guest-submission.v1",
        [r.0],
    ))
}

fn verified(file: &mut File, key: ContentHash, limit: u64) -> io::Result<u64> {
    let metadata = file.metadata()?;
    let n = metadata.len();
    if !metadata.is_file() || n <= 32 || n > limit {
        return Err(io::Error::other("invalid guest record extent"));
    }
    file.rewind()?;
    let mut digest = [0; 32];
    file.read_exact(&mut digest)?;
    let actual = ContentHash::of_parts_stream("hirsel.closed-guest-image.v2", |parts| {
        parts.part_with(32, |out| out.write_all(&key.0))?;
        parts.part_with(n - 32, |out| io::copy(file, out).map(|_| ()))
    })?;
    if actual.0 != digest {
        return Err(io::Error::other("invalid guest record digest"));
    }
    Ok(n)
}

struct Transfer<'a> {
    owner: &'a Producer,
    key: Option<ContentHash>,
    limits: EvaluateLimits,
    cancelled: &'a AtomicBool,
    image_limit: u64,
    width: [u8; 8],
    used: usize,
    remaining: u64,
    fields: u8,
    staged: Option<NamedTempFile>,
}

fn invalid() -> Refusal {
    Refusal::Internal("evaluate worker transport".into())
}

impl<'a> Transfer<'a> {
    fn new(
        owner: &'a Producer,
        key: Option<ContentHash>,
        limits: EvaluateLimits,
        cancelled: &'a AtomicBool,
    ) -> Self {
        Self {
            owner,
            key,
            limits,
            cancelled,
            image_limit: owner.limit.min(owner.service.caps.output_bytes),
            width: [0; 8],
            used: 0,
            remaining: 0,
            fields: 0,
            staged: None,
        }
    }

    fn commit(&mut self) -> Result<(), Refusal> {
        let (Some(key), Some(mut staged)) = (self.key, self.staged.take()) else {
            return Ok(());
        };
        // Failure to keep an optional image must not change the execution.
        let Ok(n) = verified(staged.as_file_mut(), key, self.image_limit) else {
            return Ok(());
        };
        let target = self.owner.store.path().join(key.to_string());
        let mut held = self.owner.held.lock().unwrap();
        let prior = match fs::symlink_metadata(&target) {
            Ok(m) if m.is_file() => m.len(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
            _ => return Ok(()),
        };
        let Some(next) = held.checked_sub(prior).and_then(|b| b.checked_add(n)) else {
            return Ok(());
        };
        if self.cancelled.load(Ordering::Acquire) {
            return Err(unavailable("cancelled"));
        }
        if next <= self.owner.limit && staged.persist(target).is_ok() {
            *held = next;
        }
        Ok(())
    }
}

impl Capture for Transfer<'_> {
    fn append(&mut self, out: &mut Vec<u8>, mut chunk: &[u8]) -> Result<(), Refusal> {
        while !chunk.is_empty() {
            if self.remaining == 0 {
                if self.fields == 2 {
                    return Err(invalid());
                }
                let n = chunk.len().min(8 - self.used);
                self.width[self.used..self.used + n].copy_from_slice(&chunk[..n]);
                self.used += n;
                chunk = &chunk[n..];
                if self.used < 8 {
                    continue;
                }
                self.remaining = u64::from_le_bytes(self.width);
                self.used = 0;
                self.fields += 1;
                let bound = if self.fields == 1 {
                    self.owner.service.caps.output_bytes
                } else {
                    self.image_limit
                };
                if self.remaining > bound {
                    return Err(Refusal::Limit(Limit::Output));
                }
                if self.fields == 2 && self.remaining != 0 {
                    self.staged = NamedTempFile::new_in(self.owner.store.path()).ok();
                }
                continue;
            }
            let n = self.remaining.min(chunk.len() as u64) as usize;
            if self.fields == 1 {
                out.extend_from_slice(&chunk[..n]);
            } else if let Some(file) = &mut self.staged
                && file.write_all(&chunk[..n]).is_err()
            {
                self.staged = None;
            }
            self.remaining -= n as u64;
            chunk = &chunk[n..];
        }
        Ok(())
    }

    fn complete(&mut self, reply: &Reply) -> Result<(), Refusal> {
        if reply.status.code() == Some(super::RUN_STOP_STATUS)
            && reply.diagnostics == super::HOST_MEMORY_STOP
        {
            return Err(Refusal::Limit(Limit::Memory));
        }
        if !matches!(reply.status.code(), Some(0 | 1)) {
            return Ok(());
        }
        if self.remaining != 0 || self.fields != 2 || !reply.diagnostics.is_empty() {
            return Err(invalid());
        }
        if !reply.status.success() {
            return if self.width == [0; 8] {
                Ok(())
            } else {
                Err(invalid())
            };
        }
        crate::grant::module::validate_reply(&reply.bytes, self.limits)?;
        self.commit()
    }
}

#[cfg(test)]
// An adversarial transport peer. Only the argument changes between calls,
// so a successful but torn replacement competes with the same accepted file.
pub(crate) fn check_custody(mut caps: crate::Caps) {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::process::ExitStatusExt;
    const PEER: &[u8] = br#"#!/usr/bin/python3 -S
import errno, os, stat, struct, sys
assert sys.argv[1:] == ["__evaluate-guest"]
assert not any(k.startswith("HIRSEL_GUEST_") for k in os.environ)
streams = [os.fstat(fd) for fd in (0, 1, 2)]
assert all(stat.S_ISFIFO(s.st_mode) for s in streams)
def closed(fd):
    try:
        os.fstat(fd)
    except OSError as e:
        assert e.errno == errno.EBADF
    else:
        raise AssertionError(f"inherited supervisor descriptor {fd}")
if sys.platform == "linux":
    assert len({(s.st_dev, s.st_ino) for s in streams}) == 3
    closed(3)
    try:
        os.listdir(os.path.dirname(sys.argv[0]))
    except OSError as e:
        assert e.errno == errno.EACCES
    else:
        raise AssertionError("supervisor store is visible")
b = sys.stdin.buffer.read()
raw, diagnostics, n = struct.unpack_from("<QQQ", b)
m, = struct.unpack_from("<Q", b, 40)
limit, accepted = struct.unpack_from("<QQ", b, 24 + n)
assert n == 56 + m and n <= raw
assert limit == 64 and len(b) == 40 + n + accepted
assert accepted in (0, 64)
if n == raw:
    assert accepted == limit and b[-32:] == bytes([1]) * 32
    if sys.platform == "linux":
        closed(struct.unpack_from("<i", b, 48)[0])
    assert b[52:48+m] == b"x" * (m-4)
    sys.stdout.buffer.write(struct.pack("<QBQQ", 9, 12, 10, 0))
else:
    sys.stdout.buffer.write(b[48:48+m])
"#;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("worker");
    fs::write(&path, PEER).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let digest = ContentHash::of_parts(crate::pinned::WORKER_DIGEST_DOMAIN, [PEER]);
    let pin = ContentHash::of_parts(
        "hirsel.closed-guest-install.v1",
        [
            b"__evaluate-guest".as_slice(),
            &digest.0,
            b"sources",
            b"providers",
        ],
    );
    caps.output_bytes = 64;
    // A transport refusal returns while the reaper still owns the seat.
    // Queue the next probe behind it without admitting a second worker.
    let host = Service::new(
        path.clone(),
        dir.path().into(),
        caps,
        1,
        1,
        caps.input_bytes,
    );
    let bind = |m: &[u8], p: &[u8]| {
        Producer::open(
            &path,
            m,
            p,
            pin,
            HirselVersion::from_release(None).unwrap(),
            64,
            &host,
        )
    };
    assert!(bind(b"edited", b"providers").is_err());
    assert!(bind(b"sources", b"changed").is_err());
    let owner = bind(b"sources", b"providers").unwrap();
    // Substituting the path cannot change a running designation, and the
    // unapproved replacement cannot start another one.
    fs::write(&path, b"#!/bin/sh\nexit 0\n").unwrap();
    assert!(bind(b"sources", b"providers").is_err());

    let input = |arg: &[u8]| {
        [
            &10u64.to_le_bytes()[..],
            &55u64.to_le_bytes(),
            &(arg.len() as u64).to_le_bytes(),
            arg,
            &[7; 32],
        ]
        .concat()
    };
    let empty = input(b"");
    for cut in 0..empty.len() {
        assert!(submission(&empty[..cut]).is_none());
    }
    let key = submission(&empty).unwrap();
    let image = |k: ContentHash, payload: &[u8]| {
        let hash = ContentHash::of_parts("hirsel.closed-guest-image.v2", [&k.0[..], payload]);
        [&hash.0[..], payload].concat()
    };
    let frame = |reply: &[u8], record: &[u8]| {
        [
            &(reply.len() as u64).to_le_bytes()[..],
            reply,
            &(record.len() as u64).to_le_bytes(),
            record,
        ]
        .concat()
    };
    let limits = EvaluateLimits {
        steps: 10,
        bytes: 55,
    };
    let stop = AtomicBool::new(false);
    let send = |wire: &[u8]| owner.evaluate(&input(wire), limits, &stop);
    let mut reply = [0; 64];
    reply[1] = 9;
    let initial = image(key, &[1; 32]);
    let next = image(key, &[2; 32]);
    let target = owner.store.path().join(key.to_string());
    let received = send(&frame(&reply, &initial)).unwrap();
    assert_eq!(
        received.status.code(),
        Some(0),
        "{:?}",
        received.diagnostics
    );
    assert_eq!(received.bytes, reply);
    let inode = fs::metadata(&target).unwrap().ino();
    let preserved = || {
        assert_eq!(fs::metadata(&target).unwrap().ino(), inode);
        assert_eq!(fs::read(&target).unwrap(), initial);
    };
    let (mut reader, _) = owner.accepted(key, 64).unwrap();
    let mut exact = vec![b'x'; caps.input_bytes as usize - empty.len()];
    exact[..4].copy_from_slice(&reader.as_raw_fd().to_le_bytes());
    let received = send(&exact).unwrap();
    assert!(received.status.success(), "{:?}", received.diagnostics);
    assert_eq!(received.bytes, b"\x0c\x0a\0\0\0\0\0\0\0");
    preserved();
    exact.push(0);
    assert_eq!(send(&exact).err(), Some(Refusal::Limit(Limit::Input)));
    preserved();
    assert!(owner.accepted(key, 63).is_none());
    let mut damaged = next.clone();
    damaged[63] ^= 1;
    for record in [damaged, image(ContentHash([9; 32]), &[2; 32])] {
        assert_eq!(send(&frame(&reply, &record)).unwrap().bytes, reply);
        preserved();
    }
    for wire in [frame(&[0; 65], &[]), frame(&reply, &[0; 65])] {
        assert_eq!(send(&wire).err(), Some(Refusal::Limit(Limit::Output)));
        preserved();
    }
    let full = frame(&reply, &next);
    let mut over = reply;
    over[1] = 11;
    for wire in [
        full[..7].to_vec(),
        full[..71].to_vec(),
        full[..79].to_vec(),
        full[..full.len() - 1].to_vec(),
        [&full[..], b"x"].concat(),
        frame(&over, &next),
    ] {
        assert!(matches!(send(&wire), Err(Refusal::Internal(_))));
        preserved();
    }
    // Stop immediately before the atomic rename, with the whole output
    // already written. A missing temporary path also makes rename fail.
    for cancel in [false, true] {
        let mut transfer = Transfer::new(&owner, Some(key), limits, &stop);
        let mut bytes = vec![];
        for byte in full.chunks(1) {
            transfer.append(&mut bytes, byte).unwrap();
        }
        let result = Reply {
            status: std::process::ExitStatus::from_raw(0),
            bytes,
            diagnostics: vec![],
        };
        if cancel {
            stop.store(true, Ordering::Release);
            assert!(matches!(
                transfer.complete(&result),
                Err(Refusal::Unavailable(_))
            ));
            stop.store(false, Ordering::Release);
        } else {
            fs::remove_file(transfer.staged.as_ref().unwrap().path()).unwrap();
            transfer.complete(&result).unwrap();
        }
        preserved();
    }
    let failed = b"\x0e\x03\0\0\0\0\0\0\0\x01\0\0\0\x01\0\0\0x";
    assert_eq!(send(&frame(failed, &next)).unwrap().bytes, failed);
    assert_eq!(fs::read(&target).unwrap(), next);
    let mut prior = vec![];
    reader.read_to_end(&mut prior).unwrap();
    assert_eq!(prior, initial);
    fs::rename(&path, owner.store.path().join("producer")).unwrap();
    assert!(matches!(send(&full), Err(Refusal::Unavailable(_))));
    assert_eq!(fs::read(&target).unwrap(), next);
}
