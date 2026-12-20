//! The checked Hirsel `prof-image` helper, which builds every `.hprof` v1
//! profile, and the little-endian wire the supervisor stages for it.
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::fd::{FromRawFd as _, OwnedFd};
use std::path::Path;
use std::process::{Command, Stdio};

use hirsel_core_ids::prof_job::ProfImageHelper;

use crate::Result;
use crate::flight::FlightSnapshot;

/// Verified `prof-image` executable handle passed from `hirsel-cli`.
/// Sets `FD_CLOEXEC` immediately so the profiled target never inherits it.
pub struct ProfImageExec {
    path: OsString,
    fd: Option<OwnedFd>,
}

impl ProfImageExec {
    pub fn from_helper(helper: ProfImageHelper) -> io::Result<Self> {
        let fd = match helper.fd {
            Some(raw) => {
                // SAFETY: `hirsel-cli` duplicated a verified helper fd for this process.
                let rc = unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) };
                if rc != 0 {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: this process owns the inherited descriptor exclusively.
                Some(unsafe { OwnedFd::from_raw_fd(raw) })
            }
            None => None,
        };
        Ok(Self {
            path: helper.path,
            fd,
        })
    }

    fn command(&self, args: &[&OsStr]) -> Command {
        let mut cmd = crate::host::helper_command(&self.path, self.fd.as_ref());
        cmd.args(args).stdin(Stdio::null());
        cmd
    }

    /// Runs one subcommand in `dir` and returns its standard output.
    pub(crate) fn output(&self, dir: &Path, args: &[&OsStr]) -> Result<Vec<u8>> {
        Self::checked(self.command(args).current_dir(dir), args[0])
    }

    fn checked(command: &mut Command, name: &OsStr) -> Result<Vec<u8>> {
        let output = command.output()?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            let err = err.trim();
            let err = err.strip_prefix("hirsel: ").unwrap_or(err);
            return Err(if err.is_empty() {
                format!(
                    "prof-image {} failed with status {}",
                    name.to_string_lossy(),
                    output.status
                )
                .into()
            } else {
                err.to_owned().into()
            });
        }
        Ok(output.stdout)
    }

    pub(crate) fn stage_main(
        &self,
        scratch: &Path,
        file: &mut fs::File,
        image: &Path,
        debug: Option<&Path>,
    ) -> Result<bool> {
        // The sampled mapping can outlive its path. Resolve against exactly what we publish.
        let snapshot = scratch.join("main.exe");
        io::copy(file, &mut fs::File::create_new(&snapshot)?)?;
        let name = image.file_name().and_then(OsStr::to_str).unwrap_or("image");
        let lookup = |dir: &Path, args: &[&OsStr]| -> Result<Vec<u8>> {
            let op = OsStr::new("detached-debug");
            let mut cmd = self.command(&[op, OsStr::new(name)]);
            cmd.args(args)
                .current_dir(dir)
                .stdin(fs::File::open(&snapshot)?);
            Self::checked(&mut cmd, op)
        };
        let bytes = if let Some(debug) = debug {
            let path = match debug.canonicalize() {
                Ok(path) => path,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(e) => return Err(e.into()),
            };
            let flag = OsStr::new("--debug");
            if path.metadata()?.is_dir() {
                lookup(&path, &[flag, OsStr::new(".")])?
            } else if let Some(file) = path.file_name().and_then(OsStr::to_str) {
                lookup(path.parent().unwrap(), &[flag, OsStr::new(file)])?
            } else {
                stage_readonly_file(&path, &scratch.join("debug"))?;
                lookup(scratch, &[flag, OsStr::new("debug")])?
            }
        } else {
            let dir = image.parent().ok_or("missing executable directory")?;
            let local = if dir.try_exists()? {
                lookup(dir, &[])?
            } else {
                Vec::new()
            };
            let system = Path::new("/usr/lib/debug");
            if local.is_empty() && system.join(".build-id").try_exists()? {
                lookup(system, &[OsStr::new("--system")])?
            } else {
                local
            }
        };
        if bytes.is_empty() {
            return Ok(false);
        }
        fs::write(scratch.join("main.debug"), bytes)?;
        Ok(true)
    }

    pub fn report_capture(&self, profile_path: &Path) -> Result<()> {
        let name = profile_path
            .file_name()
            .ok_or("profile path must have a file name")?;
        let dir = profile_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let status = self
            .command(&[OsStr::new("report-capture"), name])
            .current_dir(dir)
            .status()?;
        if !status.success() {
            return Err(format!("prof-image report-capture failed with status {status}").into());
        }
        Ok(())
    }
}

pub(crate) fn push_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}

pub(crate) fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn push_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn push_bool(out: &mut Vec<u8>, v: bool) {
    out.push(u8::from(v));
}

pub(crate) fn push_opt_u64(out: &mut Vec<u8>, v: Option<u64>) {
    match v {
        Some(n) => {
            push_u8(out, 1);
            push_u64(out, n);
        }
        None => push_u8(out, 0),
    }
}

pub(crate) fn push_len(out: &mut Vec<u8>, len: usize) -> Result<()> {
    push_u32(
        out,
        u32::try_from(len).map_err(|_| "staged profile data exceeds u32 entries")?,
    );
    Ok(())
}

pub(crate) fn push_bytes(out: &mut Vec<u8>, b: &[u8]) -> Result<()> {
    push_len(out, b.len())?;
    out.extend_from_slice(b);
    Ok(())
}

pub(crate) fn push_str(out: &mut Vec<u8>, s: &str) -> Result<()> {
    push_bytes(out, s.as_bytes())
}

/// The producer observer's state, as `prof_rolling.take_flight` reads it.
pub(crate) fn push_flight(buf: &mut Vec<u8>, flight: &FlightSnapshot) -> Result<()> {
    push_str(buf, &flight.session)?;
    push_u64(buf, u64::from(flight.pid));
    push_u64(buf, flight.evicted);
    push_u64(buf, flight.rejected);
    push_u64(buf, flight.late);
    push_u64(buf, flight.overlaps);
    push_u64(buf, flight.failures);
    push_u64(buf, flight.published);
    push_u64(buf, flight.observed_ns);
    push_len(buf, flight.events.len())?;
    for e in &flight.events {
        push_u64(buf, e.source);
        push_u64(buf, e.window);
        push_u64(buf, e.sequence);
        push_str(buf, &e.kind)?;
        push_u64(buf, e.start_ns);
        push_opt_u64(buf, e.end_ns);
        push_u32(buf, e.tid);
        push_u64(buf, e.thread_start_ns);
        push_opt_u64(buf, e.correlation);
        push_opt_u64(buf, e.unit_id);
        push_opt_u64(buf, e.runtime_id);
        push_opt_u64(buf, e.expected_ns);
        push_opt_u64(buf, e.submitted_ns);
        push_str(buf, e.presentation)?;
        push_opt_u64(buf, e.presented_ns);
        push_opt_u64(buf, e.callback_ns);
        push_bool(buf, e.clipped);
    }
    if let Some(inc) = &flight.incident {
        push_u8(buf, 1);
        push_u64(buf, inc.source);
        push_u64(buf, inc.window);
        push_u64(buf, inc.sequence);
        push_u64(buf, inc.crossing_ns);
        push_u64(buf, inc.detected_ns);
        push_u64(buf, inc.finalized_ns);
        push_bool(buf, inc.tail_complete);
        push_u64(buf, inc.replaced);
    } else {
        push_u8(buf, 0);
    }
    Ok(())
}

pub(crate) fn stage_readonly_file(src: &Path, dst: &Path) -> io::Result<()> {
    if fs::hard_link(src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(src, dst)?;
    Ok(())
}
