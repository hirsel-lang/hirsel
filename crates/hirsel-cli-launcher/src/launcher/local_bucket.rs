use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout};

type Error = Box<dyn std::error::Error>;

struct BucketChild(Child);

impl BucketChild {
    fn stop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for BucketChild {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) struct LocalBucketProcess {
    child: BucketChild,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl LocalBucketProcess {
    pub(crate) fn fence_grants(&mut self) {
        self.child.stop();
    }

    pub(crate) fn command(&mut self, line: &str) -> Result<String, Error> {
        writeln!(self.stdin, "{line}")?;
        self.stdin.flush()?;
        let mut reply = String::new();
        let n = self.stdout.read_line(&mut reply)?;
        if n == 0 {
            return Err("local_bucket closed control pipe unexpectedly".into());
        }
        let trimmed = reply.trim().to_owned();
        if let Some(err) = trimmed.strip_prefix("ERR ") {
            return Err(err.to_owned().into());
        }
        Ok(trimmed)
    }
}
