//! A called slot has one synchronous exchange in flight. Its cutoff covers every
//! short read and write, including a peer that makes partial progress repeatedly.
use super::Answer;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

fn remaining(end: Instant) -> io::Result<Duration> {
    end.checked_duration_since(Instant::now())
        .filter(|t| !t.is_zero())
        .ok_or_else(|| io::ErrorKind::TimedOut.into())
}

fn send(stream: &mut UnixStream, mut src: &[u8], end: Instant) -> io::Result<()> {
    while !src.is_empty() {
        stream.set_write_timeout(Some(remaining(end)?))?;
        match stream.write(src) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => src = &src[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn read(stream: &mut UnixStream, mut dst: &mut [u8], end: Instant) -> io::Result<()> {
    while !dst.is_empty() {
        stream.set_read_timeout(Some(remaining(end)?))?;
        match stream.read(dst) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => dst = &mut dst[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => (),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub(super) fn exchange(stream: &mut UnixStream, frame: &[u8], end: Instant) -> io::Result<Answer> {
    if Instant::now() >= end {
        return Ok((20, Vec::new()));
    }
    send(stream, &(frame.len() as u64).to_le_bytes(), end)?;
    send(stream, frame, end)?;
    let mut word = [0; 8];
    read(stream, &mut word, end)?;
    let len = u64::from_le_bytes(word);
    if !(1..=65_537).contains(&len) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut tag = [0];
    read(stream, &mut tag, end)?;
    let n = len as usize - 1;
    match tag[0] {
        0 => (),
        3 | 4 | 5 | 10 | 20..=24 if n == 0 => (),
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    let mut answer = vec![0; n];
    read(stream, &mut answer, end)?;
    remaining(end)?;
    Ok((tag[0], answer))
}

/// One execution-bound outgoing call. The source cannot supply its own slot or class.
///
/// # Safety
/// The execution owns `grant`, borrows the two input views and lends an empty reply carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_child_call(
    context: *mut hirsel_rt_kernel::Context,
    grant: u64,
    birth: *const hirsel_rt_kernel::process::View,
    start: u32,
    input: *const hirsel_rt_kernel::process::View,
    timeout_ms: u32,
    output: *mut hirsel_rt_kernel::provider::Buffer,
    site: u64,
) -> hirsel_rt_kernel::provider::Outcome {
    use hirsel_rt_kernel::provider::Outcome;
    let issued = Instant::now();
    let refuse = |value| Outcome {
        value,
        ..Outcome::default()
    };
    // SAFETY: the caller lends live carriers for the duration of the operation.
    unsafe {
        let d = super::designation(context, grant);
        if !matches!(d.slot, super::Slot::ChildCall) {
            return refuse(super::DENIED);
        }
        if timeout_ms == 0 {
            return refuse(20);
        }
        if (*input).len > 65_536 {
            return refuse(21);
        }
        if (*birth).len != 41 || start > 1 {
            return refuse(22);
        }
        let birth = std::slice::from_raw_parts((*birth).data, 41);
        if birth[0] != b'c'
            || !birth[1..]
                .iter()
                .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(b))
        {
            return refuse(22);
        }
        let timeout = timeout_ms.min(10_000);
        let mut frame = Vec::with_capacity(63 + (*input).len);
        frame.push(10);
        frame.extend(d.param.to_le_bytes());
        frame.extend(timeout.to_le_bytes());
        frame.push(start as u8);
        frame.extend_from_slice(birth);
        frame.extend(((*input).len as u64).to_le_bytes());
        if (*input).len != 0 {
            frame.extend_from_slice(std::slice::from_raw_parts((*input).data, (*input).len));
        }
        super::send_frame(
            context,
            d,
            grant,
            frame,
            Some(issued + Duration::from_millis(u64::from(timeout))),
            None,
            output,
            site,
        )
    }
}

pub(super) fn frame(slot: u64, timeout: u32, arg: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(arg.len() + 21);
    frame.push(9);
    frame.extend_from_slice(&slot.to_le_bytes());
    frame.extend_from_slice(&timeout.to_le_bytes());
    frame.extend_from_slice(&(arg.len() as u64).to_le_bytes());
    frame.extend_from_slice(arg);
    frame
}
