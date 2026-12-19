use super::{LawReport, RunCoverage};
use hirsel_core_driver::remote::verdict::{Blob, Domain, Outcome, Record, Tier};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_store::Store;
use std::io::{self, Read, Write};

pub fn name(definition: &str, seed: Option<u64>) -> ContentHash {
    let seed = seed.map(u64::to_le_bytes);
    ContentHash::of_parts(
        "hirsel.test-attempt-row.v1",
        [
            definition.as_bytes(),
            seed.as_ref().map_or(&[][..], |v| v.as_slice()),
        ],
    )
}

#[derive(Debug, Clone)]
pub struct Collection(std::sync::Arc<std::sync::Mutex<std::fs::File>>);

pub const LIMIT: usize = 40 << 20;
impl Collection {
    pub fn new(file: std::fs::File) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(file)))
    }

    pub(super) fn omit_from_guest(&self, command: &mut std::process::Command) {
        use std::os::{fd::AsRawFd, unix::process::CommandExt};
        for name in [
            "HIRSEL_TEST_COLLECT_VERDICTS",
            "LISTEN_FDS",
            "LISTEN_FDNAMES",
            "LISTEN_PID",
        ] {
            command.env_remove(name);
        }
        // The launch owns Collection until spawn completes. Close its descriptor
        // before installing any guest service or inherited directory slots.
        let fd = self.0.lock().unwrap().as_raw_fd();
        // SAFETY: the child performs only async-signal-safe close after fork.
        unsafe {
            command.pre_exec(move || {
                if libc::close(fd) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    pub(super) fn write(
        &self,
        name: ContentHash,
        record: &Record,
        observations: [&Vec<u8>; 4],
    ) -> io::Result<()> {
        let raw = hirsel_core_driver::encode(record)?;
        let size = observations
            .iter()
            .try_fold(4usize + raw.len(), |n, b| n.checked_add(b.len()))
            .filter(|&n| n <= 8 << 20)
            .ok_or_else(|| io::Error::other("test evidence exceeds row budget"))?;
        let mut channel = self.0.lock().unwrap();
        if channel.metadata()?.len() > (LIMIT - size - 36) as u64 {
            return Err(io::Error::other(
                "attempt verdict collection budget exhausted",
            ));
        }
        channel.write_all(&name.0)?;
        channel.write_all(&(size as u32).to_be_bytes())?;
        channel.write_all(&(raw.len() as u32).to_be_bytes())?;
        channel.write_all(&raw)?;
        for bytes in observations {
            channel.write_all(bytes)?;
        }
        Ok(())
    }
}

pub fn stage(
    mut source: &[u8],
    stdout: &str,
    laws: bool,
    compiler: CompilerIdentity,
    store: &Store,
) -> io::Result<ContentHash> {
    let invalid = || io::Error::other("invalid completed test evidence");
    let mut size = [0; 4];
    source.read_exact(&mut size)?;
    let (meta, payload) = source
        .split_at_checked(u32::from_be_bytes(size) as usize)
        .ok_or_else(invalid)?;
    let record = Record::parse(meta).ok_or_else(invalid)?;
    // The test service's isolated compiler has no read credentials and admits
    // only its installed inputs. It cannot certify third-party contributions,
    // non-Passed outcomes, non-host domains, or pre-elevated tiers.
    if !record.basis.is_empty()
        || record.outcome != Outcome::Passed
        || record.domain != Domain::host(compiler)
        || record.tier != Tier::Local
    {
        return Err(invalid());
    }
    let mut rest = payload;
    let mut blob = |expected: Blob| -> io::Result<&[u8]> {
        let (bytes, tail) = rest
            .split_at_checked(usize::try_from(expected.len).map_err(io::Error::other)?)
            .ok_or_else(invalid)?;
        rest = tail;
        if Blob::of(bytes) != expected {
            return Err(invalid());
        }
        Blob::save(bytes, store)?;
        Ok(bytes)
    };
    let out = blob(record.evidence.stdout)?;
    let _stderr = blob(record.evidence.stderr)?;
    let law: LawReport =
        hirsel_core_driver::decode(blob(record.evidence.laws)?).ok_or_else(invalid)?;
    let coverage: RunCoverage =
        hirsel_core_driver::decode(blob(record.evidence.coverage)?).ok_or_else(invalid)?;
    if !rest.is_empty()
        || String::from_utf8_lossy(out) != stdout
        || !matches!(coverage, RunCoverage::Off)
        || !matches!(
            (law, laws),
            (LawReport::Observed(_), true) | (LawReport::Off, false)
        )
    {
        return Err(invalid());
    }
    store.put_keyed(record.key, meta)?;
    Ok(record.key)
}
