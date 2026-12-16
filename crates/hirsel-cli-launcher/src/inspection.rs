use hirsel_core_driver::{
    NativeStop,
    native::recipe_build::{DescribeReads, DescribeView},
};
use hirsel_core_ids::ContentHash;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::Command;

const TRACE_FD: &str = "HIRSEL_DESCRIBE_TRACE_FD";

pub(crate) fn trace_output() -> Option<File> {
    let fd = std::env::var(TRACE_FD).ok()?.parse().ok()?;
    crate::launcher::above_launch_slots(fd).ok().map(File::from)
}

pub(crate) struct Inspection {
    server: UnixStream,
    client: File,
    preview: Option<Vec<u8>>,
}

impl Inspection {
    pub(crate) fn new(
        command: &mut Command,
        root: ContentHash,
        digest: ContentHash,
        max_frame: u64,
    ) -> io::Result<Self> {
        let (server, client) = UnixStream::pair()?;
        if std::env::var_os("HIRSEL_TRACE_ASSEMBLY_MEMORY").is_some_and(|v| v == "1")
            && let Ok(trace) = crate::launcher::above_launch_slots(libc::STDERR_FILENO)
        {
            Self::trace(command, trace);
        }
        command
            .arg("--describe-admitted")
            .arg(root.to_string())
            .arg(digest.to_string())
            .arg(max_frame.to_string());
        Ok(Self {
            server,
            client: File::from(OwnedFd::from(client)),
            preview: None,
        })
    }

    pub(crate) fn trace(command: &mut Command, trace: OwnedFd) {
        // Guest diagnostics stay on the bounded stderr pipe.
        command.env(TRACE_FD, trace.as_raw_fd().to_string());
        // SAFETY: the command owns this duplicate and fcntl is async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                if libc::fcntl(trace.as_raw_fd(), libc::F_SETFD, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }

    pub(crate) fn preview(&mut self, command: &mut Command, input: Vec<u8>) {
        command.arg(input.len().to_string());
        self.preview = Some(input);
    }

    pub(crate) fn run<T: Send>(
        mut self,
        view: &mut DescribeView,
        checkpoint: impl FnMut() -> io::Result<()>,
        inspect: impl FnOnce(File) -> T + Send,
    ) -> io::Result<(T, Result<DescribeReads, NativeStop>)> {
        std::thread::scope(|scope| {
            let child = std::thread::Builder::new()
                .name("hirsel-inspect".into())
                .spawn_scoped(scope, move || inspect(self.client))?;
            let served = (|| {
                if let Some(input) = self.preview {
                    self.server.write_all(&input)?;
                }
                view.serve(self.server, checkpoint)
            })();
            let result = child
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            Ok((result, served))
        })
    }
}
