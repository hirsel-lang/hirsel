//! A build attempt carries compiler inputs and the exact missing release keys.
//! Only the confined producer decodes CoreIR. The supervisor handles bounded
//! frames, with output slots assigned by the request rather than the worker.
use super::Remote;
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use std::io;

pub trait Executor: Send + Sync {
    fn execute(&self, request: &[u8]) -> io::Result<()>;
}

const MAGIC: &[u8; 8] = b"HIRBLD\0\x01";
pub const REQUEST: usize = 32 << 20;
pub const RESULT: usize = 32 << 20;
pub(crate) const INPUT: usize = 256 << 20;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid remote build frame")
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    input.split_off(..n).ok_or_else(invalid)
}

fn count(input: &mut &[u8]) -> io::Result<usize> {
    Ok(u32::from_be_bytes(take(input, 4)?.try_into().unwrap()) as usize)
}

pub(crate) fn request(
    compiler: CompilerIdentity,
    keys: &[ContentHash],
    body: &[u8],
) -> io::Result<Vec<u8>> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend(compiler.0.0);
    bytes.extend(
        u32::try_from(keys.len())
            .map_err(|_| invalid())?
            .to_be_bytes(),
    );
    for key in keys {
        bytes.extend(key.0);
    }
    bytes.extend_from_slice(body);
    validate(compiler, &bytes)?;
    Ok(bytes)
}

fn split(mut input: &[u8]) -> io::Result<(ContentHash, Vec<ContentHash>, &[u8])> {
    if input.len() > REQUEST || take(&mut input, MAGIC.len())? != MAGIC {
        return Err(invalid());
    }
    let compiler = ContentHash(take(&mut input, 32)?.try_into().unwrap());
    let n = count(&mut input)?;
    if !(1..=65536).contains(&n) {
        return Err(invalid());
    }
    let keys = take(&mut input, n * 32)?
        .chunks_exact(32)
        .map(|part| ContentHash(part.try_into().unwrap()))
        .collect::<Vec<_>>();
    if input.is_empty() || !keys.windows(2).all(|pair| pair[0] < pair[1]) {
        return Err(invalid());
    }
    Ok((compiler, keys, input))
}

pub fn validate(compiler: CompilerIdentity, request: &[u8]) -> io::Result<()> {
    if split(request)?.0 != compiler.0 {
        return Err(io::Error::other("remote build compiler mismatch"));
    }
    Ok(())
}

pub fn compile(compiler: CompilerIdentity, request: &[u8]) -> io::Result<Vec<u8>> {
    let (expected, keys, body) = split(request)?;
    if expected != compiler.0 {
        return Err(io::Error::other("remote build compiler mismatch"));
    }
    let mut result = ContentHash::of_bytes(request).0.to_vec();
    let partitions = crate::native::release::offload::compile(compiler, &keys, body)?;
    for key in keys {
        let bytes = partitions.get(&key).ok_or_else(invalid)?;
        if bytes.len() + 4 > RESULT - result.len() {
            return Err(io::Error::other(
                "remote build result exceeds its byte limit",
            ));
        }
        result.extend((bytes.len() as u32).to_be_bytes());
        result.extend_from_slice(bytes);
    }
    Ok(result)
}

fn records(request: &[u8], mut result: &[u8]) -> io::Result<Vec<(ContentHash, Vec<u8>)>> {
    let (_, keys, _) = split(request)?;
    if result.len() > RESULT || take(&mut result, 32)? != ContentHash::of_bytes(request).0 {
        return Err(invalid());
    }
    let mut records = Vec::with_capacity(keys.len());
    for key in keys {
        let len = count(&mut result)?;
        let bytes = take(&mut result, len)?;
        if bytes.get(..32) != Some(key.0.as_slice()) || len == 32 {
            return Err(invalid());
        }
        records.push((key, bytes.to_vec()));
    }
    if !result.is_empty() {
        return Err(invalid());
    }
    Ok(records)
}

pub fn publish(remote: &Remote, request: &[u8], result: &[u8]) -> io::Result<()> {
    remote.publish_partitions(records(request, result)?)
}
