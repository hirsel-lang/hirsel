use std::fs::File;
use std::io::{self, Write};

pub const OUTPUT_ENV: &str = "HIRSEL_LAW_REPORT";
pub const WORKER_OUTPUT_ENV: &str = "HIRSEL_LAW_WORKER_REPORT";
pub const WORKER_ID_ENV: &str = "HIRSEL_LAW_WORKER_ID";
pub const WORKER_START_ENV: &str = "HIRSEL_LAW_WORKER_START_NS";

pub fn now() -> u64 {
    let mut time = std::mem::MaybeUninit::<libc::timespec>::uninit();
    // SAFETY: clock_gettime initializes the output when it returns success.
    let status = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, time.as_mut_ptr()) };
    assert_eq!(
        status,
        0,
        "read monotonic clock: {}",
        io::Error::last_os_error()
    );
    let time = unsafe { time.assume_init() };
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

/// Single-append line write so parallel native workers do not interleave records.
/// `fields` are further members, each a name and its JSON value.
pub fn phase(
    output: &File,
    phase: &'static str,
    start_ns: u64,
    end_ns: u64,
    fields: &[(&str, &str)],
) -> io::Result<()> {
    let pid = std::process::id();
    let mut line =
        format!("{{\"phase\":{phase:?},\"start_ns\":{start_ns},\"end_ns\":{end_ns},\"pid\":{pid}");
    push_fields(&mut line, fields);
    append(output, &line)
}

/// The start of a phase, written before its work so that a process killed
/// inside the phase still names it. Its [`phase`] record has the same
/// `start_ns` and `pid`.
pub fn begin(
    output: &File,
    phase: &'static str,
    start_ns: u64,
    fields: &[(&str, &str)],
) -> io::Result<()> {
    let pid = std::process::id();
    let mut line = format!("{{\"begin\":{phase:?},\"start_ns\":{start_ns},\"pid\":{pid}");
    push_fields(&mut line, fields);
    append(output, &line)
}

fn push_fields(line: &mut String, fields: &[(&str, &str)]) {
    for (name, value) in fields {
        line.push_str(&format!(",{name:?}:{value}"));
    }
    line.push_str("}\n");
}

pub fn append(mut output: &File, line: &str) -> io::Result<()> {
    loop {
        match output.write(line.as_bytes()) {
            Ok(written) if written == line.len() => return Ok(()),
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "short law report append",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}
