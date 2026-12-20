use crate::{Digest, Failure, Result, Tag, host::HOST, selection::Release};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const ENVELOPE_LIMIT: usize = 128 * 1024;

unsafe extern "C" {
    fn hirsel_distribution_query(input: *const u8, len: u32, result: *mut u8, cap: u32) -> u32;
}

// Compute ABI v2, List[Bytes] -> Result[Bytes, String]. The reader owns
// signature, scope, schema, freshness, and cached record checks.
pub(crate) fn query(fields: &[&[u8]]) -> Result<Vec<u8>> {
    query_bounded(fields, 3 * ENVELOPE_LIMIT + 1024)
}

pub(crate) fn query_bounded(fields: &[&[u8]], limit: usize) -> Result<Vec<u8>> {
    let invalid = || Failure::integrity("invalid release reader frame");
    let mut input = Vec::from((fields.len() as u32).to_le_bytes());
    for field in fields {
        let n = u32::try_from(field.len()).map_err(|_| invalid())?;
        input.extend(n.to_le_bytes());
        input.extend_from_slice(field);
    }
    let len = u32::try_from(input.len()).map_err(|_| invalid())?;
    let mut output = vec![0; limit + 8];
    // SAFETY: reader.c borrows disjoint buffers only during the call, checks
    // both spans and writes at most the supplied capacity.
    let written = unsafe {
        hirsel_distribution_query(
            input.as_ptr(),
            len,
            output.as_mut_ptr(),
            output.len() as u32,
        )
    } as usize;
    if written < 8
        || written > output.len()
        || u32::from_le_bytes(output[4..8].try_into().unwrap()) as usize != written - 8
    {
        return Err(invalid());
    }
    output.truncate(written);
    match output[..4] {
        [0, 0, 0, 0] => Ok(output.split_off(8)),
        [1, 0, 0, 0] => Err(Failure::integrity(String::from_utf8_lossy(&output[8..]))),
        _ => Err(invalid()),
    }
}

fn decode<T: DeserializeOwned>(raw: &[u8]) -> Result<T> {
    serde_json::from_slice(raw)
        .map_err(|e| Failure::integrity(format!("invalid release JSON: {e}")))
}

pub(crate) fn channel_envelope(bytes: &[u8], name: &str) -> Result<Option<Vec<u8>>> {
    let raw = query(&[b"channel", bytes, name.as_bytes()])?;
    Ok((!raw.is_empty()).then_some(raw))
}

pub struct Trust {
    root: [u8; 32],
    keys: Vec<u8>,
    pub sequence: u64,
    pub payload_digest: Digest,
}

impl Trust {
    pub fn update(root: &[u8; 32], bytes: &[u8], previous: u64) -> Result<Self> {
        let (sequence, payload_digest) = decode(&query(&[
            b"keys",
            root,
            bytes,
            previous.to_string().as_bytes(),
        ])?)?;
        Ok(Self {
            root: *root,
            keys: bytes.to_vec(),
            sequence,
            payload_digest,
        })
    }

    pub fn cached(root: &[u8; 32], bytes: &[u8], sequence: u64, digest: Digest) -> Result<Self> {
        let trust = Self::update(root, bytes, 0)?;
        if trust.sequence != sequence || trust.payload_digest != digest {
            return Err(Failure::integrity("cached trust checkpoint mismatch"));
        }
        Ok(trust)
    }

    pub fn record(
        &self,
        bytes: &[u8],
        tag: &Tag,
        expected: Option<Digest>,
        selector: &str,
        pointer: &str,
    ) -> Result<Release> {
        let tag = tag.canonical();
        let raw = query(&[
            b"record",
            &self.root,
            &self.keys,
            bytes,
            tag.as_bytes(),
            expected.map(String::from).unwrap_or_default().as_bytes(),
            HOST.as_bytes(),
            selector.as_bytes(),
            pointer.as_bytes(),
        ])?;
        decode::<Option<Release>>(&raw)?.ok_or_else(|| {
            Failure::new(
                crate::Code::UnsupportedHost,
                format!("host absent: {tag} has no archive for {HOST}"),
            )
        })
    }

    pub fn pointer(
        &self,
        bytes: &[u8],
        selector: &str,
        now: u64,
        cached: bool,
        previous: Option<Checkpoint>,
    ) -> Result<Pointer> {
        let now = now.to_string();
        let mut fields: Vec<&[u8]> = vec![
            b"pointer",
            &self.root,
            &self.keys,
            bytes,
            selector.as_bytes(),
            now.as_bytes(),
            if cached { b"cached" } else { b"remote" },
        ];
        let (sequence, expires, envelope);
        if let Some(p) = previous {
            sequence = p.sequence.to_string();
            expires = p.expires.to_string();
            envelope = p.envelope.to_string();
            fields.extend([sequence.as_bytes(), expires.as_bytes(), envelope.as_bytes()]);
        }
        decode(&query(&fields)?)
    }
}

pub(crate) fn compare(
    tag: &Tag,
    after: &[u8],
    after_digest: Digest,
    before: &[u8],
    before_digest: Digest,
) -> Result<Option<bool>> {
    match query(&[
        b"compare",
        tag.canonical().as_bytes(),
        after,
        after_digest.to_string().as_bytes(),
        before,
        before_digest.to_string().as_bytes(),
    ])?
    .as_slice()
    {
        b"newer" => Ok(Some(true)),
        b"older" => Ok(Some(false)),
        b"conflict" => Ok(None),
        _ => Err(Failure::integrity("invalid release comparison")),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Checkpoint {
    pub sequence: u64,
    pub expires: u64,
    pub envelope: Digest,
}

#[derive(Deserialize)]
pub(crate) struct Pointer {
    pub tag: Tag,
    pub record: Digest,
    pub checkpoint: Checkpoint,
}
