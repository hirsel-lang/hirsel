//! Single-frame release streams. A caller must discard all staged bytes on any error.
use crate::ArchiveLimits;
use std::io::{self, Read, Write};

mod native;
mod provider;
use native::Session;

const CHUNK: usize = 131072;
const HEADER: usize = 18;
const WIRE: u64 = 2 << 30;
const PLAIN: u64 = 8 << 30;
const OPEN_DECODE: u32 = 1;
const OPEN_ENCODE: u32 = 2;
const STEP: u32 = 3;
const END: u32 = 4;
const CLOSE: u32 = 5;
const DONE: u32 = 0;
const READY: u32 = 1;
const NEED_INPUT: u32 = 2;
const NEED_OUTPUT: u32 = 3;
const FRAME_END: u32 = 4;
const CLOSED: u32 = 5;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn buffer() -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(CHUNK).map_err(io::Error::other)?;
    bytes.resize(CHUNK, 0);
    Ok(bytes)
}

fn read_once(source: &mut impl Read, out: &mut [u8]) -> io::Result<usize> {
    loop {
        match source.read(out) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Ok(n) if n > out.len() => return Err(invalid("input reader overcount")),
            result => return result,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Input,
    Step,
    FrameEnd,
    End,
    Done,
    Failed,
}

struct Stream<R> {
    source: R,
    session: Session,
    input: Vec<u8>,
    output: Vec<u8>,
    pending: std::ops::Range<usize>,
    encoding: bool,
    expected: u64,
    output_limit: u64,
    received: u64,
    consumed: u64,
    produced: u64,
    phase: Phase,
}

impl<R: Read> Stream<R> {
    fn open(source: R, expected: u64, limits: ArchiveLimits, encoding: bool) -> io::Result<Self> {
        let wire = WIRE.min(limits.compressed);
        let plain = PLAIN.min(limits.expanded);
        if wire == 0
            || plain == 0
            || expected == 0
            || expected > if encoding { plain } else { wire }
        {
            return Err(invalid("release length outside limits"));
        }
        let mut stream = Self {
            source,
            session: Session::new(wire, plain)?,
            input: buffer()?,
            output: buffer()?,
            pending: 0..0,
            encoding,
            expected,
            output_limit: wire,
            received: 0,
            consumed: 0,
            produced: 0,
            phase: Phase::Input,
        };
        if encoding {
            let reply = stream.session.call(OPEN_ENCODE, expected, &[], &mut [])?;
            if reply.status != READY || reply.size != expected {
                return Err(invalid("release encoder refused pledge"));
            }
        } else {
            loop {
                stream.receive(HEADER)?;
                let reply = stream.session.call(
                    OPEN_DECODE,
                    0,
                    &stream.input[stream.pending.clone()],
                    &mut [],
                )?;
                match reply.status {
                    NEED_INPUT if stream.pending.end < HEADER && reply.size == 0 => continue,
                    READY if (1..=plain).contains(&reply.size) => {
                        stream.output_limit = reply.size;
                        stream.phase = Phase::Step;
                        break;
                    }
                    _ => return Err(invalid("invalid release frame header")),
                }
            }
        }
        Ok(stream)
    }

    fn receive(&mut self, bound: usize) -> io::Result<()> {
        let start = self.pending.end;
        let end = bound.min(start + (self.expected - self.received) as usize);
        if end == start {
            return Err(invalid("truncated release stream"));
        }
        let n = read_once(&mut self.source, &mut self.input[start..end])?;
        if n == 0 {
            return Err(invalid("release stream shorter than expected"));
        }
        self.received += n as u64;
        self.pending.end += n;
        Ok(())
    }

    fn advance(&mut self) -> io::Result<usize> {
        loop {
            match self.phase {
                Phase::Failed => return Err(invalid("release stream already failed")),
                Phase::Done => return Ok(0),
                Phase::FrameEnd | Phase::Input if self.received == self.expected => {
                    if self.consumed != self.expected
                        || (!self.encoding && self.phase != Phase::FrameEnd)
                    {
                        return Err(invalid("incomplete release frame"));
                    }
                    if read_once(&mut self.source, &mut [0])? != 0 {
                        return Err(invalid("trailing release bytes"));
                    }
                    self.phase = Phase::End;
                }
                Phase::FrameEnd => return Err(invalid("frame ends before signed length")),
                Phase::Input => {
                    self.pending = 0..0;
                    self.receive(CHUNK)?;
                    self.phase = Phase::Step;
                }
                Phase::Step | Phase::End => {}
            }
            let ending = self.phase == Phase::End;
            let cap = if ending && !self.encoding { 0 } else { CHUNK };
            let reply = self.session.call(
                if ending { END } else { STEP },
                0,
                &self.input[self.pending.clone()],
                &mut self.output[..cap],
            )?;
            if reply.size
                != if self.encoding {
                    self.expected
                } else {
                    self.output_limit
                }
                || reply.consumed > self.received - self.consumed
                || reply.produced > self.output_limit - self.produced
            {
                return Err(invalid("release stream count outside limits"));
            }
            self.pending.start += reply.consumed as usize;
            self.consumed += reply.consumed;
            self.produced += reply.produced;
            self.phase = match reply.status {
                NEED_INPUT if !ending && self.pending.is_empty() => Phase::Input,
                NEED_OUTPUT
                    if (!ending || self.encoding)
                        && (reply.consumed != 0 || reply.produced != 0) =>
                {
                    self.phase
                }
                FRAME_END
                    if !ending
                        && !self.encoding
                        && self.consumed == self.expected
                        && self.produced == self.output_limit =>
                {
                    Phase::FrameEnd
                }
                DONE if ending && self.produced > 0 => Phase::Done,
                _ => return Err(invalid("invalid release stream transition")),
            };
            if reply.produced != 0 || self.phase == Phase::Done {
                return Ok(reply.produced as usize);
            }
        }
    }
}

pub struct ReleaseDecoder<R> {
    stream: Stream<R>,
    available: std::ops::Range<usize>,
}

impl<R: Read> ReleaseDecoder<R> {
    /// Borrow the verified, rewound source, including access to its true EOF.
    pub fn new(source: R, wire_bytes: u64, limits: ArchiveLimits) -> io::Result<Self> {
        Ok(Self {
            stream: Stream::open(source, wire_bytes, limits, false)?,
            available: 0..0,
        })
    }

    /// Check the trailer, signed size, actual EOF and cleanup without losing unread output.
    pub fn finish(mut self) -> io::Result<()> {
        if !self.available.is_empty() || self.stream.advance()? != 0 {
            return Err(invalid("unread release plaintext"));
        }
        self.stream.session.close()
    }
}

impl<R: Read> Read for ReleaseDecoder<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.available.is_empty() {
            match self.stream.advance() {
                Ok(n) => self.available = 0..n,
                Err(error) => {
                    self.stream.phase = Phase::Failed;
                    return Err(error);
                }
            }
        }
        let n = out.len().min(self.available.len());
        let start = self.available.start;
        out[..n].copy_from_slice(&self.stream.output[start..start + n]);
        self.available.start += n;
        Ok(n)
    }
}

/// Write one pledged, checksummed release frame. Discard the sink on error.
pub fn encode_release(source: impl Read, mut sink: impl Write, tar_bytes: u64) -> io::Result<()> {
    let mut stream = Stream::open(source, tar_bytes, ArchiveLimits::default(), true)?;
    while stream.phase != Phase::Done {
        let n = stream.advance()?;
        sink.write_all(&stream.output[..n])?;
    }
    stream.session.close()?;
    sink.flush()
}

/// Inspect a pinned frame. Only successful completion authorizes using the sink.
pub fn decode_release(source: impl Read, mut sink: impl Write, wire_bytes: u64) -> io::Result<()> {
    let mut decoder = ReleaseDecoder::new(source, wire_bytes, ArchiveLimits::default())?;
    io::copy(&mut decoder, &mut sink)?;
    decoder.finish()?;
    sink.flush()
}

#[cfg(test)]
mod tests;
