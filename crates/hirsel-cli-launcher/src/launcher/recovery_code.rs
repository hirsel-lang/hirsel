use crate::operator_cli::bucket;
use hirsel_code_admission::AdmissionError;
use hirsel_code_admission::AdmissionLimits;
use hirsel_code_admission::ObjectKey;
use hirsel_code_admission::ObjectKind;
use hirsel_code_admission::exchange::send_fetched_release;
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::release_recipe::Recipe;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

struct Fetcher {
    stream: UnixStream,
    deadline: Instant,
}

struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|remaining| !remaining.is_zero())
        .ok_or(io::ErrorKind::TimedOut.into())
}

impl Fetcher {
    fn request(&mut self, key: ObjectKey, cap: u64) -> io::Result<u64> {
        let tag = match key.kind {
            ObjectKind::Recipe => 0,
            ObjectKind::Group => 1,
            ObjectKind::Body => 2,
            ObjectKind::Annex => 3,
            ObjectKind::ForeignArchive => 4,
            ObjectKind::Value => 5,
        };
        let mut frame = [0; 41];
        frame[0] = tag;
        frame[1..33].copy_from_slice(&key.hash.0);
        frame[33..].copy_from_slice(&cap.to_le_bytes());
        self.stream
            .set_write_timeout(Some(remaining(self.deadline)?))?;
        self.stream.write_all(&frame)?;
        let mut length = [0; 8];
        self.read_exact(&mut length).map_err(|error| {
            if error.kind() == io::ErrorKind::UnexpectedEof {
                io::Error::other(format!(
                    "{:?} {} is unavailable at the code prefix",
                    key.kind, key.hash
                ))
            } else {
                error
            }
        })?;
        Ok(u64::from_le_bytes(length))
    }
}

impl Read for Fetcher {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.stream
            .set_read_timeout(Some(remaining(self.deadline)?))?;
        self.stream.read(bytes)
    }
}

pub(in super::super) fn send(
    stream: &mut UnixStream,
    profile: &Path,
    root: ContentHash,
    limits: &AdmissionLimits,
    deadline: Instant,
) -> Result<(), AdmissionError> {
    let (here, there) = UnixStream::pair()?;
    let _helper = Helper(bucket::fetch_code(profile, there, remaining(deadline)?)?);
    relay(stream, here, root, limits, deadline)
}

fn relay(
    stream: &mut UnixStream,
    source: UnixStream,
    root: ContentHash,
    limits: &AdmissionLimits,
    deadline: Instant,
) -> Result<(), AdmissionError> {
    let mut fetcher = Fetcher {
        stream: source,
        deadline,
    };
    let recipe = ObjectKey {
        kind: ObjectKind::Recipe,
        hash: root,
    };
    let length = fetcher.request(recipe, limits.recipe_bytes as u64)?;
    let length = usize::try_from(length)
        .ok()
        .filter(|&n| n <= limits.recipe_bytes)
        .ok_or(AdmissionError::Malformed("archived recipe length"))?;
    let mut bytes = vec![0; length];
    fetcher.read_exact(&mut bytes)?;
    if Recipe::hash(&bytes) != root {
        return Err(AdmissionError::Hash(root));
    }
    send_fetched_release(stream, root, &bytes, limits, deadline, |key, len, out| {
        let frame = fetcher.request(key, len)?;
        if len.checked_add(41) != Some(frame) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "archived object length",
            ));
        }
        if io::copy(&mut (&mut fetcher).take(frame), out)? != frame {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "archived object frame",
            ));
        }
        Ok(())
    })
}
