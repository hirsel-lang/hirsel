use super::*;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::SocketAddr;
use std::process::Stdio;

pub(super) fn address(installed: &Installed) -> io::Result<SocketAddr> {
    let binary = installed.libexec("pack_host").metadata()?;
    let uid = crate::operator::operator_uid();
    let name = format!("hirsel-compiler-{uid}-{}-{}", binary.dev(), binary.ino());
    #[cfg(target_os = "linux")]
    {
        use std::os::linux::net::SocketAddrExt;
        SocketAddr::from_abstract_name(name.as_bytes())
    }
    #[cfg(target_os = "macos")]
    SocketAddr::from_pathname(std::path::Path::new("/tmp").join(name))
}

fn peer_image(pid: libc::pid_t) -> io::Result<std::fs::Metadata> {
    #[cfg(target_os = "linux")]
    return std::fs::metadata(format!("/proc/{pid}/exe"));
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let mut path = [0; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: proc_pidpath writes at most the supplied length.
        let len = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
        if len <= 0 {
            return Err(io::Error::last_os_error());
        }
        std::fs::metadata(std::ffi::OsStr::from_bytes(&path[..len as usize]))
    }
}

pub(super) fn sealed(file: &File) -> io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        let seals =
            libc::F_SEAL_WRITE | libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;
        // SAFETY: F_GET_SEALS only queries this borrowed descriptor.
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) };
        Ok(flags >= 0 && flags & seals == seals)
    }
    #[cfg(target_os = "macos")]
    {
        Ok(file.metadata()?.permissions().readonly())
    }
}

pub(super) fn connect(installed: &Installed) -> io::Result<Option<UnixStream>> {
    let stream = match UnixStream::connect_addr(&address(installed)?) {
        Ok(stream) => stream,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(e),
    };
    let pid =
        hirsel_host_tools::peer_pid(&stream).ok_or_else(|| invalid("unknown compiler peer"))?;
    let peer = peer_image(pid)?;
    let owner = installed.root.join("hirsel").metadata()?;
    if hirsel_host_tools::peer_uid(&stream)? != crate::operator::operator_uid()
        || (peer.dev(), peer.ino()) != (owner.dev(), owner.ino())
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "compiler listener is not owned by this installation",
        ));
    }
    Ok(Some(stream))
}

fn poll(control: &UnixStream, listener: Option<&UnixListener>) -> io::Result<Option<bool>> {
    let mut fds = [
        libc::pollfd {
            fd: control.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: listener.map_or(-1, AsRawFd::as_raw_fd),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        // SAFETY: both descriptors remain borrowed for the duration of poll.
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } >= 0 {
            if fds[0].revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                return Ok(None);
            }
            return Ok(Some(fds[0].revents != 0));
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

const SESSION_CACHE_MAX_BYTES: u64 = 256 << 20;
const SESSION_CACHE_MIN_BYTES: u64 = 32 << 20;

pub(super) fn session_cache_capacity_for_memory_limit(limit: Option<u64>) -> u64 {
    match limit {
        Some(limit) => (limit / 8).clamp(SESSION_CACHE_MIN_BYTES, SESSION_CACHE_MAX_BYTES),
        None => SESSION_CACHE_MAX_BYTES,
    }
}

pub(super) fn resolve_memory_limit(explicit: Option<u64>, envelope: Option<u64>) -> Option<u64> {
    match (explicit, envelope) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) if b < hirsel_guard::DEFAULT_LIMIT => Some(b),
        (None, _) => None,
    }
}

pub(crate) fn effective_memory_limit() -> Option<u64> {
    let explicit = std::env::var_os("HIRSEL_MEMORY_LIMIT")
        .and_then(|value| hirsel_guard::parse_limit(value.as_encoded_bytes()));
    let envelope = hirsel_rt_kernel::host::envelope::HostEnvelope::observe()
        .ok()
        .and_then(|env| env.memory_limit);
    resolve_memory_limit(explicit, envelope)
}

pub(crate) fn process_memory_limit() -> Option<u64> {
    effective_memory_limit()
        .into_iter()
        .chain(hirsel_guard::limit())
        .min()
}

pub(super) fn apply_memory_limit_with(
    command: &mut std::process::Command,
    raw: Option<std::ffi::OsString>,
    envelope: Option<u64>,
) {
    let explicit = match raw {
        Some(raw) => match hirsel_guard::parse_limit(raw.as_encoded_bytes()) {
            Some(parsed) => Some(parsed),
            None => {
                command.env("HIRSEL_MEMORY_LIMIT", raw);
                return;
            }
        },
        None => None,
    };
    if let Some(limit) = resolve_memory_limit(explicit, envelope) {
        command.env("HIRSEL_MEMORY_LIMIT", limit.to_string());
    }
}

pub(crate) fn apply_memory_limit(command: &mut std::process::Command) {
    let envelope = hirsel_rt_kernel::host::envelope::HostEnvelope::observe()
        .ok()
        .and_then(|env| env.memory_limit);
    apply_memory_limit_with(command, std::env::var_os("HIRSEL_MEMORY_LIMIT"), envelope);
}

pub(crate) fn release_process_memory() {
    hirsel_core_driver::working_sets::release_unused_pages();
    #[cfg(target_env = "gnu")]
    // SAFETY: glibc `malloc_trim(0)` returns free heap arenas to the OS and takes no pointers.
    unsafe {
        libc::malloc_trim(0);
    }
}

pub(crate) struct Writer {
    channel: Mutex<UnixStream>,
    owner: Option<std::thread::JoinHandle<io::Result<()>>>,
}

impl Writer {
    pub(crate) fn start(installed: &Installed, staging: Option<PathBuf>) -> io::Result<Self> {
        let resident = staging.is_some();
        Self::start_mode(installed, staging, resident)
    }

    #[cfg(test)]
    pub(crate) fn start_session_in(installed: &Installed, staging: PathBuf) -> io::Result<Self> {
        Self::start_mode(installed, Some(staging), false)
    }

    fn start_mode(
        installed: &Installed,
        staging: Option<PathBuf>,
        resident: bool,
    ) -> io::Result<Self> {
        let path = installed.libexec("pack_host");
        let binary = File::open(&path)?;
        let listener = if resident {
            match UnixListener::bind_addr(&address(installed)?) {
                Ok(listener) => Some(listener),
                Err(why) if why.kind() == io::ErrorKind::AddrInUse => None,
                Err(why) => return Err(why),
            }
        } else {
            None
        };
        let (client, control) = UnixStream::pair()?;
        let owner = std::thread::Builder::new()
            .name("hirsel-compiler".into())
            .spawn(move || {
                // The admitting process keeps custody of the listener. Only the installed
                // compiler reads requests, even when the first contact is a local audit.
                while poll(&control, listener.as_ref())?.is_some() {
                    // A crashed launcher reclaims its compiler scratch on the next open.
                    let scratch = match &staging {
                        Some(path) => tempfile::tempdir_in(path)?,
                        None => tempfile::tempdir()?,
                    };
                    let mut command = hirsel_host_tools::release_command(&binary, &path);
                    command
                        .env_clear()
                        .arg("--packed-writer")
                        .env("HOME", scratch.path())
                        .env("TMPDIR", scratch.path())
                        .env("HIRSEL_OFFLINE", "1")
                        .current_dir(scratch.path())
                        .stdin(Stdio::from(OwnedFd::from(control.try_clone()?)))
                        .stdout(Stdio::null());
                    // Only the launcher's local compiler cache and its authenticating
                    // state can establish checked publication. Neither comes from a
                    // build request. HOME and compilation outputs stay in scratch.
                    if let Some(state) = hirsel_dirs::state_home() {
                        command.env("XDG_STATE_HOME", state);
                    }
                    if let Some(cache) = hirsel_dirs::cache_home() {
                        command.env("XDG_CACHE_HOME", cache);
                    }
                    apply_memory_limit(&mut command);
                    for key in ["HIRSEL_JOBS", "HIRSEL_CACHE_DIR"] {
                        if let Some(value) = std::env::var_os(key) {
                            command.env(key, value);
                        }
                    }
                    if hirsel_meter::trace::enabled()
                        && let Some(key) =
                            hirsel_core_ids::dev_diag::DevDiag::TraceRequestPhases.key()
                    {
                        command.env(key, "1");
                    }
                    if let Some(socket) = &listener {
                        command
                            .arg("local")
                            .stdout(Stdio::from(OwnedFd::from(socket.try_clone()?)));
                    } else if resident {
                        command.arg("resident");
                    }
                    let child = command.spawn()?;
                    drop(command);
                    wait_writer(child)?;
                }
                if let Some(listener) = listener
                    && let Some(path) = listener.local_addr()?.as_pathname()
                {
                    std::fs::remove_file(path)?;
                }
                Ok(())
            })?;
        Ok(Self {
            channel: Mutex::new(client),
            owner: Some(owner),
        })
    }

    pub(crate) fn connect(&self) -> io::Result<UnixStream> {
        self.connect_for_source(None)
    }

    // Only the launcher's private control socket can pair a source compiler
    // store with a connection. The build request never selects a cache.
    pub(crate) fn connect_for_source(
        &self,
        store: Option<&std::path::Path>,
    ) -> io::Result<UnixStream> {
        use std::os::unix::fs::OpenOptionsExt;
        let (stream, peer) = UnixStream::pair()?;
        let mut channel = self.channel.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(path) = store {
            let directory = File::options()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                .open(path)?;
            write_message(
                &mut channel,
                &[],
                &[peer.as_raw_fd(), directory.as_raw_fd()],
            )?;
        } else {
            write_message(&mut channel, &[], &[peer.as_raw_fd()])?;
        }
        Ok(stream)
    }

    fn shutdown(&mut self) -> io::Result<()> {
        let Some(owner) = self.owner.take() else {
            return Ok(());
        };
        let closed = self
            .channel
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .shutdown(std::net::Shutdown::Both);
        owner
            .join()
            .map_err(|_| io::Error::other("packed writer thread panicked"))??;
        closed
    }
}

fn wait_writer(mut child: std::process::Child) -> io::Result<()> {
    let status = child.wait()?;
    if !status.success() && status.code().is_some() {
        return Err(io::Error::other(format!(
            "packed writer ended with {status}"
        )));
    }
    Ok(())
}

impl Drop for Writer {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown() {
            use std::io::Write;
            let _ = writeln!(
                hirsel_guard::output::stderr().lock(),
                "hirsel launcher: packed writer shutdown failed: {error}"
            );
        }
    }
}

pub fn run_packed_writer(
    identity: CompilerIdentity,
    args: &[std::ffi::OsString],
) -> io::Result<()> {
    crate::host::disable_pairing_core_dumps()?;
    let mut control = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
    let (listener, session_cache) = match args {
        [] => (None, true),
        [arg] if arg == "local" => (
            Some(UnixListener::from(
                io::stdout().as_fd().try_clone_to_owned()?,
            )),
            false,
        ),
        [arg] if arg == "resident" => (None, false),
        _ => return Err(invalid("invalid compiler invocation")),
    };
    let dir = tempfile::tempdir()?;
    let cas = if session_cache {
        Some(session_cas()?)
    } else {
        None
    };
    let compiler = Arc::new(Compiler {
        identity,
        store: AdmissionStore::open(
            dir.path(),
            hirsel_core_driver::code_admission::limits::control_limits().object_bytes,
        )?,
        passes: if session_cache {
            Verdicts::private_session(identity)
        } else {
            Verdicts::new(identity)
        },
        cas,
    });
    let slots = hirsel_config_schema::host_v1::LAUNCHER_ADMISSION_SLOTS as usize;
    while let Some(private) = poll(&control, listener.as_ref())? {
        let (stream, source_store) = if private {
            let (_, mut files) = read_bounded(&mut control, 0)?;
            let store = if files.len() == 2 { files.pop() } else { None };
            let [file]: [OwnedFd; 1] = files
                .try_into()
                .map_err(|_| invalid("expected compiler channel"))?;
            (UnixStream::from(file), store)
        } else {
            let (stream, _) = listener.as_ref().unwrap().accept()?;
            if hirsel_host_tools::peer_uid(&stream)? != crate::operator::operator_uid() {
                continue;
            }
            (stream, None)
        };
        if Arc::strong_count(&compiler) > slots {
            continue;
        }
        let compiler = compiler.clone();
        std::thread::Builder::new()
            .name("hirsel-packed".into())
            .spawn(move || {
                let trace = hirsel_meter::trace::enabled();
                if trace {
                    hirsel_meter::trace::begin();
                }
                let requested = compiler.request(stream, private, source_store);
                if trace {
                    if let Err(why) = requested {
                        eprintln!("packed compiler request: {why}");
                    }
                    hirsel_meter::trace::finish();
                }
                release_process_memory();
            })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn writer_child(code: u8) -> (Writer, libc::pid_t) {
        let (client, control) = UnixStream::pair().unwrap();
        let child = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                r#"read -r line || exit "$1""#,
                "writer",
                &code.to_string(),
            ])
            .stdin(Stdio::from(OwnedFd::from(control)))
            .spawn()
            .unwrap();
        let pid = child.id() as libc::pid_t;
        let writer = Writer {
            channel: Mutex::new(client),
            owner: Some(std::thread::spawn(move || wait_writer(child))),
        };
        (writer, pid)
    }

    fn assert_reaped(pid: libc::pid_t) {
        let error = crate::launcher::wait_pid_until(pid, Instant::now()).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ECHILD));
    }

    #[test]
    fn clean_writer_shutdown_reaps_the_child() {
        let (mut writer, pid) = writer_child(0);
        writer.shutdown().unwrap();
        assert_reaped(pid);
    }

    #[test]
    fn failed_writer_shutdown_reports_the_exit_and_reaps_the_child() {
        let (mut writer, pid) = writer_child(23);
        let error = writer.shutdown().unwrap_err();
        assert_reaped(pid);
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert!(error.to_string().contains("23"), "{error}");
    }

    #[test]
    fn dropping_a_failed_writer_reaps_the_child_without_panicking() {
        let (writer, pid) = writer_child(23);
        drop(writer);
        assert_reaped(pid);
    }

    #[test]
    fn writer_thread_panic_is_a_shutdown_error() {
        let (client, _control) = UnixStream::pair().unwrap();
        let mut writer = Writer {
            channel: Mutex::new(client),
            owner: Some(std::thread::spawn(|| panic!("writer failed"))),
        };
        let error = writer.shutdown().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert!(error.to_string().contains("panicked"), "{error}");
    }
}
