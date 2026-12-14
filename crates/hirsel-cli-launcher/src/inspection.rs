use hirsel_core_driver::{
    NativeStop,
    native::recipe_build::{DescribeReads, DescribeView},
};
use hirsel_core_ids::ContentHash;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::Command;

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
