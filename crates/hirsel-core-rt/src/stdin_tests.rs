use crate::net_tests::carrier;
use hirsel_rt_host::{
    entry::{GrantKind, hirsel_core_entry_grant},
    os::OsProvider,
    provider::{STDIN_READ, immediate},
    stdin::{ReadRequest, Stream, hirsel_core_stdin_read, stats},
};
use hirsel_rt_kernel::{
    Context, causes, context, entry, process,
    provider::{ABORT_CANCEL, ABORT_DEADLINE, IoError, Provider, Request, STEP_DONE, STEP_PENDING},
    tasks::{
        self, SchedulerProvider, clock, hirsel_core_cancel, hirsel_core_join, hirsel_core_spawn,
    },
};
use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{fs::FileExt, net::UnixStream},
    },
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn duplicate_fd(fd: i32) -> std::io::Result<OwnedFd> {
    let dup = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 0) };
    if dup < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(unsafe { OwnedFd::from_raw_fd(dup) })
    }
}

fn make_pipe() -> (OwnedFd, File) {
    let mut fds = [0i32; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    unsafe { (OwnedFd::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) }
}

fn make_blocking_fifo(dir: &std::path::Path, name: &str) -> (OwnedFd, File) {
    let fifo_path = dir.join(name);
    let cpath = std::ffi::CString::new(fifo_path.as_os_str().as_encoded_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(cpath.as_ptr(), 0o600) }, 0);
    let rfd = unsafe { libc::open(cpath.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK) };
    assert!(rfd >= 0);
    let fifo_r = unsafe { OwnedFd::from_raw_fd(rfd) };
    let wfd = unsafe { libc::open(cpath.as_ptr(), libc::O_WRONLY) };
    assert!(wfd >= 0);
    let fifo_w = unsafe { File::from_raw_fd(wfd) };
    let fl = unsafe { libc::fcntl(fifo_r.as_raw_fd(), libc::F_GETFL) };
    assert_eq!(
        unsafe { libc::fcntl(fifo_r.as_raw_fd(), libc::F_SETFL, fl & !libc::O_NONBLOCK) },
        0
    );
    (fifo_r, fifo_w)
}

struct StdinEnv {
    _os: Box<OsProvider>,
    provider: Box<Provider>,
    _grants: Box<[entry::Grant; 2]>,
    config: Box<process::Config>,
}

impl StdinEnv {
    fn new(stream: &Stream) -> Self {
        let sink = File::options().write(true).open("/dev/null").unwrap();
        let mut os = Box::new(OsProvider::new(
            sink.try_clone().unwrap().into(),
            sink.into(),
        ));
        let provider = Box::new(os.provider());
        let provider_ptr: *const Provider = provider.as_ref();
        let grants = Box::new([
            entry::Grant {
                kind: GrantKind::Stdin as u8,
                provider: provider_ptr,
                handle: ptr::from_ref(stream) as u64,
                terminal: false,
            },
            entry::Grant {
                kind: GrantKind::Clock as u8,
                provider: provider_ptr,
                handle: 0,
                terminal: false,
            },
        ]);
        unsafe extern "C" fn diagnostic(_: *mut u8, _: *const u8, _: usize) {}
        let config = Box::new(process::Config {
            root_limit: 1 << 20,
            args: ptr::null(),
            args_len: 0,
            grants: ptr::null(),
            grants_len: 0,
            provider: provider_ptr,
            state: ptr::null_mut(),
            diagnostic,
            describe: None,
            scheduler: Default::default(),
            stop_fd: 2,
            capabilities: grants.as_ptr(),
            capabilities_len: grants.len(),
            close_grants: None,
            launch: ptr::null(),
            describe_output: None,
        });
        Self {
            _os: os,
            provider,
            _grants: grants,
            config,
        }
    }

    fn context(&self) -> Context {
        let mut ctx = context::new(1 << 20);
        ctx.run = self.config.as_ref();
        ctx
    }

    fn stdin_grant(&self) -> u64 {
        unsafe { hirsel_core_entry_grant(self.config.as_ref(), GrantKind::Stdin as u8, 0) }
    }

    fn clock_grant(&self) -> u64 {
        unsafe { hirsel_core_entry_grant(self.config.as_ref(), GrantKind::Clock as u8, 0) }
    }

    fn relative_deadline(&self, delta_ns: i64) -> u64 {
        let epoch = unsafe { hirsel_rt_host::os::epoch(self.provider.state) };
        let now = clock::monotonic_ns().saturating_sub(epoch);
        if delta_ns >= 0 {
            now.saturating_add(delta_ns as u64)
        } else {
            now.saturating_sub(delta_ns.unsigned_abs())
        }
    }
}

fn drain_bulk(fd: i32, buf_size: usize) -> (u64, u64, stats::Snapshot, Duration) {
    let flags_before = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    let stream = Stream::new(duplicate_fd(fd));
    let env = StdinEnv::new(&stream);
    let mut ctx = env.context();
    let stdin_grant = env.stdin_grant();
    let mut storage = vec![0u8; buf_size];

    let start = Instant::now();
    let mut total = 0u64;
    let mut calls = 0u64;
    let mut checksum = 0u64;
    loop {
        let mut buf = carrier(&mut storage, 0);
        let out = unsafe { hirsel_core_stdin_read(&mut ctx, stdin_grant, &mut buf, 0, 0, 0, 1) };
        assert_eq!(out.error, IoError::OK);
        calls += 1;
        if out.value == 0 {
            break;
        }
        assert_eq!(buf.len, out.value as usize);
        checksum = checksum.wrapping_add(u64::from(storage[0]));
        checksum = checksum.wrapping_add(u64::from(storage[buf.len - 1]));
        total += out.value;
    }
    let elapsed = start.elapsed();
    let snap = stream.stats();
    std::hint::black_box(checksum);
    let flags_after = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    assert_eq!(flags_after, flags_before, "inherited fd flags unchanged");
    assert!(stream.staging_is_zeroed(), "staging must be zeroed");
    (total, calls, snap, elapsed)
}

fn report_bulk(label: &str, got: u64, calls: u64, snap: stats::Snapshot, elapsed: Duration) {
    eprintln!(
        "BULK[{label}] bytes={got} calls={calls} allocs={} alloc_bytes={} copied_bytes={} direct_reads={} direct_bytes={} helper_reads={} ms={:.2} mib_s={:.1}",
        snap.staging_allocs,
        snap.staging_alloc_bytes,
        snap.staging_copied_bytes,
        snap.direct_reads,
        snap.direct_read_bytes,
        snap.helper_reads,
        elapsed.as_secs_f64() * 1e3,
        (got as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64(),
    );
}

fn spawn_writer(
    mut w: impl Write + Send + 'static,
    total_bytes: usize,
    fill: u8,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let block = vec![fill; 256 * 1024];
        let mut left = total_bytes;
        while left > 0 {
            let n = left.min(block.len());
            w.write_all(&block[..n]).unwrap();
            left -= n;
        }
    })
}

#[test]
fn stdin_bulk_profile_fixture() {
    let total_bytes: usize = std::env::var("HIRSEL_STDIN_BULK_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8 * 1024 * 1024);
    let buf_size = 4 * 1024 * 1024;
    let chunk = vec![0x5Au8; 1024 * 1024];

    // 1. Regular file (S_IFREG)
    let mut file = tempfile::tempfile_in("/dev/shm").unwrap();
    let mut rem = total_bytes;
    while rem > 0 {
        let n = rem.min(chunk.len());
        file.write_all(&chunk[..n]).unwrap();
        rem -= n;
    }
    file.seek(SeekFrom::Start(0)).unwrap();
    let (got, calls, snap, elapsed) = drain_bulk(file.as_raw_fd(), buf_size);
    assert_eq!(got, total_bytes as u64);
    assert_eq!(
        (
            snap.staging_allocs,
            snap.staging_copied_bytes,
            snap.helper_reads
        ),
        (0, 0, 0)
    );
    assert_eq!(snap.direct_read_bytes, total_bytes as u64);
    assert!(calls <= (total_bytes / buf_size) as u64 + 2);
    report_bulk("file", got, calls, snap, elapsed);

    // 2. Anonymous blocking pipe (S_IFIFO)
    let (pipe_r, pipe_w) = make_pipe();
    let writer = spawn_writer(pipe_w, total_bytes, 0xA5);
    let (got, calls, snap, elapsed) = drain_bulk(pipe_r.as_raw_fd(), buf_size);
    writer.join().unwrap();
    assert_eq!(got, total_bytes as u64);
    if hirsel_rt_host::host::file::SUPPORTS_PIPE_NOWAIT {
        assert_eq!(
            (
                snap.staging_allocs,
                snap.staging_copied_bytes,
                snap.helper_reads
            ),
            (0, 0, 0)
        );
        assert_eq!(snap.direct_read_bytes, total_bytes as u64);
    }
    report_bulk("pipe", got, calls, snap, elapsed);

    // 3. Blocking Unix stream socketpair (S_IFSOCK)
    let (sock_r, sock_w) = UnixStream::pair().unwrap();
    let writer = spawn_writer(sock_w, total_bytes, 0x3C);
    let (got, calls, snap, elapsed) = drain_bulk(sock_r.as_raw_fd(), buf_size);
    writer.join().unwrap();
    assert_eq!(got, total_bytes as u64);
    assert_eq!(
        (
            snap.staging_allocs,
            snap.staging_copied_bytes,
            snap.helper_reads
        ),
        (0, 0, 0)
    );
    assert_eq!(snap.direct_read_bytes, total_bytes as u64);
    report_bulk("sock", got, calls, snap, elapsed);

    // 4. Blocking named FIFO (mkfifo; buffered fallback + single reused staging buffer)
    let dir = tempfile::tempdir_in("/dev/shm").unwrap();
    let (fifo_r, fifo_w) = make_blocking_fifo(dir.path(), "bulk.fifo");
    let writer = spawn_writer(fifo_w, total_bytes, 0x6D);
    let (got, calls, snap, elapsed) = drain_bulk(fifo_r.as_raw_fd(), buf_size);
    writer.join().unwrap();
    assert_eq!(got, total_bytes as u64);
    assert!(
        snap.staging_allocs <= 1,
        "expected <=1 staging alloc, got {}",
        snap.staging_allocs
    );
    report_bulk("fifo", got, calls, snap, elapsed);
}

#[test]
fn stdin_regular_file_direct_content_eof_and_post_eof_append() {
    let payload: Vec<u8> = (0usize..(9 * 1024 * 1024 + 137))
        .map(|i| ((i.wrapping_mul(251) ^ (i >> 7)) & 0xff) as u8)
        .collect();
    let mut file = tempfile::tempfile_in("/dev/shm").unwrap();
    file.write_all(&payload).unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();

    let stream = Stream::new(duplicate_fd(file.as_raw_fd()));
    let env = StdinEnv::new(&stream);
    let mut ctx = env.context();
    let grant = env.stdin_grant();

    let mut out_bytes = Vec::with_capacity(payload.len());
    let mut scratch = vec![0u8; 4 * 1024 * 1024];
    let mut reads = 0usize;
    loop {
        let mut buf = carrier(&mut scratch, 0);
        let ans = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf, 0, 0, 0, 1) };
        assert_eq!(ans.error, IoError::OK);
        reads += 1;
        if ans.value == 0 {
            break;
        }
        out_bytes.extend_from_slice(&scratch[..buf.len]);
    }
    assert_eq!(out_bytes, payload);
    assert!(
        !stream.helper_started(),
        "regular file must not spawn helper"
    );
    let snap = stream.stats();
    assert_eq!(snap.staging_allocs, 0);
    assert_eq!(snap.staging_copied_bytes, 0);
    assert_eq!(snap.helper_reads, 0);
    assert_eq!(snap.direct_read_bytes, payload.len() as u64);
    assert!(reads <= 4, "expected 4 MiB direct reads, got {reads}");

    // Append via pwrite so the shared file description offset stays at the old EOF.
    let tail = b"after-eof-tail";
    file.write_all_at(tail, payload.len() as u64).unwrap();
    let mut tail_buf = [0u8; 32];
    let mut buf = carrier(&mut tail_buf, 0);
    let ans = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf, 0, 0, 0, 1) };
    assert_eq!(ans.error, IoError::OK);
    assert_eq!(&tail_buf[..buf.len], tail);
    assert!(!stream.helper_started());
}

#[test]
fn stdin_pipe_irregular_chunks_partial_order_and_blocking_flags() {
    let (pipe_r, mut pipe_w) = make_pipe();
    let flags_before = unsafe { libc::fcntl(pipe_r.as_raw_fd(), libc::F_GETFL) };
    assert_eq!(flags_before & libc::O_NONBLOCK, 0, "pipe starts blocking");

    let expected: Vec<u8> = (0..512_123usize)
        .map(|i| ((i.wrapping_mul(131) + (i >> 5)) & 0xff) as u8)
        .collect();
    let to_write = expected.clone();
    let writer = std::thread::spawn(move || {
        let sizes = [1usize, 7, 13, 4093, 65_537, 128_000, 3, 7919];
        let mut off = 0usize;
        let mut step = 0usize;
        while off < to_write.len() {
            let n = sizes[step % sizes.len()].min(to_write.len() - off);
            pipe_w.write_all(&to_write[off..off + n]).unwrap();
            off += n;
            step += 1;
            if step % 3 == 0 {
                // Pause briefly to force EAGAIN -> park -> helper poll -> resume.
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    });

    let stream = Stream::new(duplicate_fd(pipe_r.as_raw_fd()));
    let env = StdinEnv::new(&stream);
    let mut ctx = env.context();
    let grant = env.stdin_grant();

    let mut received = Vec::with_capacity(expected.len());
    let mut storage = vec![0u8; 256 * 1024];
    // Preserve an existing prefix in the caller buffer across appends.
    storage[..4].copy_from_slice(b"HEAD");
    loop {
        let mut buf = carrier(&mut storage, 4);
        let ans = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf, 0, 0, 0, 1) };
        assert_eq!(ans.error, IoError::OK);
        assert_eq!(&storage[..4], b"HEAD", "existing buffer prefix untouched");
        if ans.value == 0 {
            assert_eq!(buf.len, 4);
            break;
        }
        assert_eq!(buf.len, 4 + ans.value as usize);
        received.extend_from_slice(&storage[4..buf.len]);
    }
    writer.join().unwrap();
    assert_eq!(received, expected);
    let flags_after = unsafe { libc::fcntl(pipe_r.as_raw_fd(), libc::F_GETFL) };
    assert_eq!(flags_after, flags_before, "blocking flag untouched");
    if hirsel_rt_host::host::file::SUPPORTS_PIPE_NOWAIT {
        let snap = stream.stats();
        assert_eq!(snap.staging_allocs, 0);
        assert_eq!(snap.staging_copied_bytes, 0);
        assert_eq!(snap.helper_reads, 0);
        assert_eq!(snap.direct_read_bytes, expected.len() as u64);
    }
}

#[test]
fn stdin_buffered_fallback_reuses_buffer_zeroizes_and_preserves_fragments() {
    let (pipe_r, mut pipe_w) = make_pipe();
    let stream = Stream::new_buffered(duplicate_fd(pipe_r.as_raw_fd()));
    let env = StdinEnv::new(&stream);
    let mut ctx = env.context();
    let grant = env.stdin_grant();

    // 1. Hold a read in helper staging, cancel before delivery, then drain partially
    //    and verify immediate zeroization of delivered bytes and exact fragment order.
    let mut bytes = [0u8; 16];
    let mut read_req = ReadRequest::new(None);
    let mut req = Request {
        operation: STDIN_READ,
        mode: 0,
        handle: ptr::from_ref(&stream) as u64,
        path: ptr::from_mut(&mut read_req).cast(),
        path_len: 0,
        buffer: carrier(&mut bytes, 0),
        site: 1,
    };
    const TOKEN: u64 = 77;
    assert_eq!(
        unsafe { (env.provider.issue)(env.provider.state, &mut req, TOKEN) }.kind,
        STEP_PENDING
    );
    pipe_w.write_all(b"ABCDEFGH").unwrap();
    while !stream.has_fragment() {
        std::thread::yield_now();
    }
    let aborted =
        unsafe { (env.provider.abort)(env.provider.state, &mut req, TOKEN, ABORT_CANCEL) };
    assert_eq!((aborted.error.tag, req.buffer.len), (7, 0));

    let mut small = [0u8; 3];
    let mut part = carrier(&mut small, 0);
    let r1 = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut part, 0, 0, 0, 1) };
    assert_eq!((r1.error, r1.value, small), (IoError::OK, 3, *b"ABC"));
    assert!(
        stream.staging_is_zeroed(),
        "consumed prefix of held fragment must be zeroized immediately"
    );

    let mut rest = [0u8; 8];
    let mut part2 = carrier(&mut rest, 0);
    let r2 = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut part2, 0, 0, 0, 1) };
    assert_eq!(
        (r2.error, r2.value, &rest[..part2.len]),
        (IoError::OK, 5, b"DEFGH".as_slice())
    );
    assert!(
        stream.staging_is_zeroed(),
        "recycled staging buffer must be completely zeroed"
    );

    // 2. Stream >1 MiB (>16 chunks of 64 KiB) through buffered mode: must reuse one buffer.
    let bulk_len = 1024 * 1024 + 321;
    let payload: Vec<u8> = (0..bulk_len).map(|i| (i * 19 + 7) as u8).collect();
    let to_send = payload.clone();
    let writer = std::thread::spawn(move || {
        pipe_w.write_all(&to_send).unwrap();
    });
    let mut got = Vec::with_capacity(bulk_len);
    // Step through an intermediate 40 KiB read before 64 KiB reads so amortized
    // Vec doubling past CHUNK cannot defeat staging reuse.
    let mut mid = vec![0u8; 40 * 1024];
    let mut mid_buf = carrier(&mut mid, 0);
    let mid_ans = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut mid_buf, 0, 0, 0, 1) };
    assert_eq!(mid_ans.error, IoError::OK);
    got.extend_from_slice(&mid[..mid_buf.len]);

    let mut scratch = vec![0u8; 128 * 1024];
    loop {
        let mut buf = carrier(&mut scratch, 0);
        let ans = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf, 0, 0, 0, 1) };
        assert_eq!(ans.error, IoError::OK);
        if ans.value == 0 {
            break;
        }
        got.extend_from_slice(&scratch[..buf.len]);
    }
    writer.join().unwrap();
    assert_eq!(got, payload);
    assert!(stream.staging_is_zeroed());
    let snap = stream.stats();
    // At most 16 B -> 40 KiB -> 64 KiB growth (<=3 allocs), never per-chunk.
    assert!(
        snap.staging_allocs <= 3,
        "expected at most growth to CHUNK (<=3 allocs), got {}",
        snap.staging_allocs
    );
    assert!(snap.helper_reads >= 16);
}

#[test]
fn stdin_failures_deadlines_and_zero_spare() {
    // 1. Startup EBADF error: zero spare returns Ok(0); nonzero spare returns Other(EBADF).
    let bad = Stream::new(Err(std::io::Error::from_raw_os_error(libc::EBADF)));
    let env = StdinEnv::new(&bad);
    let mut ctx = env.context();
    let grant = env.stdin_grant();

    let mut zero_storage = [0u8; 4];
    let mut full = carrier(&mut zero_storage, 4);
    let ans_full = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut full, 0, 0, 0, 1) };
    assert_eq!((ans_full.error, ans_full.value), (IoError::OK, 0));

    let mut empty = carrier(&mut zero_storage, 0);
    let ans_err = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut empty, 0, 0, 0, 1) };
    assert_eq!(
        ans_err.error,
        IoError {
            tag: 8,
            code: libc::EBADF as u32,
        }
    );

    // 2. Already-passed deadline on regular file, ready pipe, and ready socket must
    //    return TimedOut without consuming unread bytes.
    let mut file = tempfile::tempfile_in("/dev/shm").unwrap();
    file.write_all(b"keep-file").unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();

    let (pipe_r, mut pipe_w) = make_pipe();
    pipe_w.write_all(b"keep-pipe").unwrap();

    let (sock_r, mut sock_w) = UnixStream::pair().unwrap();
    sock_w.write_all(b"keep-sock").unwrap();

    for (fd, expected) in [
        (file.as_raw_fd(), b"keep-file".as_slice()),
        (pipe_r.as_raw_fd(), b"keep-pipe".as_slice()),
        (sock_r.as_raw_fd(), b"keep-sock".as_slice()),
    ] {
        let stream = Stream::new(duplicate_fd(fd));
        let env = StdinEnv::new(&stream);
        let mut ctx = env.context();
        let grant = env.stdin_grant();
        let clock = env.clock_grant();
        let past = env.relative_deadline(-10_000_000);
        let mut storage = [0u8; 16];
        let mut buf = carrier(&mut storage, 0);
        let timed = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf, 1, clock, past, 1) };
        assert_eq!(
            (timed.error.tag, buf.len),
            (6, 0),
            "past deadline times out"
        );

        let mut buf2 = carrier(&mut storage, 0);
        let ok = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf2, 0, 0, 0, 1) };
        assert_eq!(ok.error, IoError::OK);
        assert_eq!(
            &storage[..buf2.len],
            expected,
            "past deadline consumed nothing"
        );
    }

    // 3. ABORT_DEADLINE when data arrived BEFORE deadline vs AFTER deadline on pipe.
    let (pipe_r, mut pipe_w) = make_pipe();
    let stream = Stream::new(duplicate_fd(pipe_r.as_raw_fd()));
    let env = StdinEnv::new(&stream);
    let future_rel = env.relative_deadline(60_000_000_000);
    let mut read_req = ReadRequest::new(Some((*env.provider, 0, future_rel)));
    let mut storage = [0u8; 8];
    let mut req = Request {
        operation: STDIN_READ,
        mode: 0,
        handle: ptr::from_ref(&stream) as u64,
        path: ptr::from_mut(&mut read_req).cast(),
        path_len: 0,
        buffer: carrier(&mut storage, 0),
        site: 1,
    };
    assert_eq!(
        unsafe { (env.provider.issue)(env.provider.state, &mut req, 101) }.kind,
        STEP_PENDING
    );
    pipe_w.write_all(b"ok!").unwrap();
    while !stream.has_fragment() {
        std::thread::yield_now();
    }
    let delivered =
        unsafe { (env.provider.abort)(env.provider.state, &mut req, 101, ABORT_DEADLINE) };
    assert_eq!(delivered.error, IoError::OK);
    assert_eq!(
        (delivered.value, &storage[..req.buffer.len]),
        (3, b"ok!".as_slice())
    );

    // Now test ABORT_DEADLINE where arrival timestamp is AFTER deadline: must time out
    // and preserve bytes for next read.
    let short_rel = env.relative_deadline(5_000_000);
    let mut read_req2 = ReadRequest::new(Some((*env.provider, 0, short_rel)));
    let mut storage2 = [0u8; 8];
    let mut req2 = Request {
        operation: STDIN_READ,
        mode: 0,
        handle: ptr::from_ref(&stream) as u64,
        path: ptr::from_mut(&mut read_req2).cast(),
        path_len: 0,
        buffer: carrier(&mut storage2, 0),
        site: 1,
    };
    assert_eq!(
        unsafe { (env.provider.issue)(env.provider.state, &mut req2, 102) }.kind,
        STEP_PENDING
    );
    std::thread::sleep(Duration::from_millis(12));
    pipe_w.write_all(b"late").unwrap();
    while !stream.has_fragment() {
        std::thread::yield_now();
    }
    let timed = unsafe { (env.provider.abort)(env.provider.state, &mut req2, 102, ABORT_DEADLINE) };
    assert_eq!((timed.error.tag, req2.buffer.len), (6, 0));

    let mut ctx = env.context();
    let grant = env.stdin_grant();
    let mut buf = carrier(&mut storage2, 0);
    let next = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf, 0, 0, 0, 1) };
    assert_eq!(
        (next.error, next.value, &storage2[..buf.len]),
        (IoError::OK, 4, b"late".as_slice())
    );
}

#[test]
fn stdin_concurrent_tasks_fifo_and_cancel_handoff() {
    #[derive(Clone, Copy)]
    struct Shared {
        grant: u64,
        out: *mut Mutex<Vec<u8>>,
        cancel_head: bool,
        ready_to_write: *const AtomicBool,
    }
    unsafe impl Send for Shared {}
    unsafe impl Sync for Shared {}

    unsafe extern "C" fn drain_worker(ctx: *mut Context, dest: *mut u8, input: *mut u8) -> u8 {
        unsafe {
            let shared = *input.cast::<Shared>();
            let mut buf_data = [0u8; 1024];
            let mut local = Vec::new();
            let mut got_aborted = 0u64;
            loop {
                let mut buf = carrier(&mut buf_data, 0);
                let out = hirsel_core_stdin_read(ctx, shared.grant, &mut buf, 0, 0, 0, 1);
                if out.error.tag == 7 {
                    assert_eq!(buf.len, 0, "aborted read appends nothing");
                    got_aborted = 1;
                    break;
                }
                assert_eq!(out.error, IoError::OK);
                if out.value == 0 {
                    break;
                }
                local.extend_from_slice(&buf_data[..buf.len]);
            }
            (*shared.out)
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(&local);
            dest.cast::<u64>().write(got_aborted);
        }
        0
    }

    unsafe extern "C" fn root(ctx: *mut Context, dest: *mut u8, input: *mut u8) -> u8 {
        unsafe {
            let shared = *input.cast::<Shared>();
            let layout = crate::tasks_tests::layout::<Shared, u64>(8);
            let mut in1 = shared;
            let mut in2 = shared;
            let h1 = hirsel_core_spawn(
                ctx,
                0,
                0,
                ptr::from_mut(&mut in1).cast(),
                drain_worker,
                layout,
                0,
            );
            let h2 = hirsel_core_spawn(
                ctx,
                0,
                0,
                ptr::from_mut(&mut in2).cast(),
                drain_worker,
                layout,
                0,
            );
            assert!(!h1.task.is_null() && !h2.task.is_null());
            // Yield so both children park on the empty pipe before the writer starts.
            tasks::checkpoint();
            tasks::checkpoint();
            if shared.cancel_head {
                hirsel_core_cancel(ctx, h1.task);
            }
            (*shared.ready_to_write).store(true, Ordering::Release);
            let mut r1 = 0u64;
            let mut r2 = 0u64;
            let j1 = hirsel_core_join(ctx, h1.task, ptr::from_mut(&mut r1).cast(), 1);
            let j2 = hirsel_core_join(ctx, h2.task, ptr::from_mut(&mut r2).cast(), 1);
            assert_eq!(j2.kind, 0);
            if shared.cancel_head {
                // Task 1 was cancelled either before issue (kind==2) or while parked (r1==1).
                assert!(j1.kind == 2 || r1 == 1, "head must abort or cancel");
            } else {
                assert_eq!((j1.kind, r1, r2), (0, 0, 0));
            }
            dest.cast::<u64>().write(1);
        }
        0
    }

    for cancel_head in [false, true] {
        let (pipe_r, mut pipe_w) = make_pipe();
        let stream = Stream::new(duplicate_fd(pipe_r.as_raw_fd()));
        let env = StdinEnv::new(&stream);
        let grant = env.stdin_grant();
        let mut ctx = env.context();
        causes::task_start(&mut ctx).unwrap();

        let total_chunks = 64usize;
        let expected_bytes = total_chunks * 512;
        let ready = Arc::new(AtomicBool::new(false));
        let ready_w = Arc::clone(&ready);
        let writer = std::thread::spawn(move || {
            while !ready_w.load(Ordering::Acquire) {
                std::thread::yield_now();
            }
            for i in 0..total_chunks {
                let block = vec![(i as u8).wrapping_add(1); 512];
                pipe_w.write_all(&block).unwrap();
                if i % 8 == 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        });

        let collected = Mutex::new(Vec::new());
        let mut shared = Shared {
            grant,
            out: ptr::from_ref(&collected).cast_mut(),
            cancel_head,
            ready_to_write: Arc::as_ptr(&ready),
        };
        let mut res = 0u64;
        unsafe {
            assert_eq!(
                tasks::run_root(
                    &mut ctx,
                    root,
                    ptr::from_mut(&mut shared).cast(),
                    ptr::from_mut(&mut res).cast(),
                    size_of::<Shared>(),
                    8,
                    SchedulerProvider::default(),
                ),
                0
            );
        }
        writer.join().unwrap();
        assert_eq!(res, 1);
        let got = collected.into_inner().unwrap();
        assert_eq!(
            got.len(),
            expected_bytes,
            "every byte delivered exactly once (cancel_head={cancel_head})"
        );
        let mut counts = [0usize; 256];
        for b in got {
            counts[usize::from(b)] += 1;
        }
        for i in 0..total_chunks {
            assert_eq!(counts[i + 1], 512, "chunk {i} conservation");
        }
    }
}

#[test]
fn stdin_recording_and_replay_parity_and_fail_closed() {
    use crate::tape::{Expect, Mode, Tape, format};
    use hirsel_rt_kernel::recording::fault::{Fault, Mismatch};

    let tape_dir = tempfile::tempdir_in("/dev/shm").unwrap();
    let sink = File::options().write(true).open("/dev/null").unwrap();
    let mut os_rec = OsProvider::new(sink.try_clone().unwrap().into(), sink.into());
    let dir_handle = os_rec.grant(tape_dir.path()).unwrap();
    let os_provider = os_rec.provider();

    // Feed a pipe with: (1) already-ready bytes (synchronous Frame::Op),
    // (2) delayed bytes (parked Frame::Issue + Frame::Done), (3) EOF.
    let (pipe_r, mut pipe_w) = make_pipe();
    pipe_w.write_all(b"direct-sync-prefix").unwrap();
    let stream = Stream::new(duplicate_fd(pipe_r.as_raw_fd()));

    let revision = [0x42u8; 32];
    let header = format::Header {
        kind: format::TapeKind::Call,
        tape_id: [0x11u8; 16],
        identity: b"app@1/main/stdin".to_vec(),
        revision,
        charge_policy: 0,
        limit: 1 << 20,
        bound: 0,
        chooser: format::Chooser::Fifo,
        arg: Vec::new(),
    };
    let expect = Expect {
        identity: b"app@1/main/stdin",
        charge_policy: 0,
        limit: 1 << 20,
        arg: None,
        across: false,
    };

    unsafe extern "C" fn diagnostic(_: *mut u8, _: *const u8, _: usize) {}
    let run_read = |provider: Provider, handle: u64, cap: usize| {
        let grants = [entry::Grant {
            kind: GrantKind::Stdin as u8,
            provider: &provider,
            handle,
            terminal: false,
        }];
        let config = process::Config {
            root_limit: 1 << 20,
            args: ptr::null(),
            args_len: 0,
            grants: ptr::null(),
            grants_len: 0,
            provider: &provider,
            state: ptr::null_mut(),
            diagnostic,
            describe: None,
            scheduler: Default::default(),
            stop_fd: 2,
            capabilities: grants.as_ptr(),
            capabilities_len: grants.len(),
            close_grants: None,
            launch: ptr::null(),
            describe_output: None,
        };
        let mut ctx = context::new(1 << 20);
        ctx.run = &config;
        let grant = unsafe { hirsel_core_entry_grant(&config, GrantKind::Stdin as u8, 0) };
        let mut storage = vec![0u8; cap];
        let mut buf = carrier(&mut storage, 0);
        let outcome = unsafe { hirsel_core_stdin_read(&mut ctx, grant, &mut buf, 0, 0, 0, 1) };
        storage.truncate(buf.len);
        (outcome, storage)
    };

    let (tape, _) = unsafe {
        Tape::open(
            revision,
            (os_provider, dir_handle),
            b"stdin.tape",
            Mode::Record,
            &header,
            &expect,
        )
    }
    .unwrap();
    let (rec_provider, rec_handle, rec_tty) = tape
        .on_tape_stream(
            format::StreamGrant::Stdin,
            (os_provider, ptr::from_ref(&stream) as u64),
            false,
        )
        .unwrap();
    assert!(!rec_tty);

    // Read 1: immediate synchronous direct read (Frame::Op).
    let (o1, recorded1) = run_read(rec_provider, rec_handle, 64);
    assert_eq!(
        (o1.error, recorded1.as_slice()),
        (IoError::OK, b"direct-sync-prefix".as_slice())
    );

    // Read 2: empty pipe -> parks, writer supplies delayed chunk, then closes (EOF).
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(5));
        pipe_w.write_all(b"parked-async-part").unwrap();
    });
    let (o2, recorded2) = run_read(rec_provider, rec_handle, 64);
    assert_eq!(
        (o2.error, recorded2.as_slice()),
        (IoError::OK, b"parked-async-part".as_slice())
    );
    writer.join().unwrap();

    // Read 3: EOF.
    let (o3, _) = run_read(rec_provider, rec_handle, 64);
    assert_eq!((o3.error, o3.value), (IoError::OK, 0));
    let done_end = format::Ending::returned(&[]);
    tape.end(&done_end).unwrap();

    // Replay 1: against a refuse-all host provider (must never touch host).
    static HOST_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe extern "C" fn refuse_issue(
        _: *mut u8,
        _: *mut Request,
        _: u64,
    ) -> hirsel_rt_kernel::provider::Step {
        HOST_CALLS.fetch_add(1, Ordering::Relaxed);
        hirsel_rt_kernel::provider::Step {
            kind: STEP_DONE,
            outcome: hirsel_rt_kernel::provider::Outcome {
                error: IoError { tag: 8, code: 1 },
                ..Default::default()
            },
            deadline_ns: 0,
        }
    }
    let refuse = Provider {
        state: ptr::null_mut(),
        wait: immediate::wait,
        issue: refuse_issue,
        resume: immediate::resume,
        abort: immediate::abort,
        deliver: hirsel_rt_host::provider::deliver,
    };
    HOST_CALLS.store(0, Ordering::Relaxed);

    let (rep_tape, _) = unsafe {
        Tape::open(
            revision,
            (os_provider, dir_handle),
            b"stdin.tape",
            Mode::Replay,
            &header,
            &expect,
        )
    }
    .unwrap();
    let (rep_provider, rep_handle, rep_tty) = rep_tape
        .on_tape_stream(format::StreamGrant::Stdin, (refuse, 0), false)
        .unwrap();
    assert!(!rep_tty);

    let (ro1, rb1) = run_read(rep_provider, rep_handle, 64);
    assert_eq!((ro1.error, rb1), (IoError::OK, recorded1));
    let (ro2, rb2) = run_read(rep_provider, rep_handle, 64);
    assert_eq!((ro2.error, rb2), (IoError::OK, recorded2));
    let (ro3, _) = run_read(rep_provider, rep_handle, 64);
    assert_eq!((ro3.error, ro3.value), (IoError::OK, 0));
    rep_tape.end(&done_end).unwrap();
    assert_eq!(
        HOST_CALLS.load(Ordering::Relaxed),
        0,
        "replay never touches host"
    );

    // Replay 2 (fail-closed): smaller caller buffer than recorded delivery -> Diverged(Arg).
    let (div_tape, _) = unsafe {
        Tape::open(
            revision,
            (os_provider, dir_handle),
            b"stdin.tape",
            Mode::Replay,
            &header,
            &expect,
        )
    }
    .unwrap();
    let (div_provider, div_handle, _) = div_tape
        .on_tape_stream(format::StreamGrant::Stdin, (refuse, 0), false)
        .unwrap();
    let (ro_div, _) = run_read(div_provider, div_handle, 4);
    assert_eq!(ro_div.status, crate::tape::STATUS_REFUSED);
    assert!(matches!(
        div_tape.end(&done_end),
        Err(Fault::Diverged(d)) if d.kind == Mismatch::Arg
    ));
}
