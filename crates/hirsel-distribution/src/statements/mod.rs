use crate::{Digest, Failure, Result, Tag};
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
    ) -> Result<(Record, Digest)> {
        let raw = query(&[
            b"record",
            &self.root,
            &self.keys,
            bytes,
            tag.canonical().as_bytes(),
            expected.map(String::from).unwrap_or_default().as_bytes(),
        ])?;
        Ok((decode(&raw)?, Digest::of(&raw)))
    }

    pub fn pointer(
        &self,
        bytes: &[u8],
        selector: &str,
        now: u64,
        previous: u64,
    ) -> Result<Pointer> {
        decode(&query(&[
            b"pointer",
            &self.root,
            &self.keys,
            bytes,
            selector.as_bytes(),
            now.to_string().as_bytes(),
            previous.to_string().as_bytes(),
        ])?)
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

pub(crate) fn valid_tag(tag: &Tag) -> bool {
    query(&[b"valid", tag.canonical().as_bytes()]).is_ok_and(|v| v == b"yes")
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub schema: u8,
    pub tag: Tag,
    pub commit: String,
    pub class: Class,
    pub published_at: u64,
    pub sums_sha256: Digest,
    pub hosts: Vec<Host>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    Stable,
    Pre,
    Canary,
    Nightly,
}

impl Class {
    pub(crate) fn of_tag(tag: &Tag) -> Self {
        match tag.version().pre.as_str().split('.').next() {
            Some("") => Self::Stable,
            Some("canary") => Self::Canary,
            Some("nightly") => Self::Nightly,
            _ => Self::Pre,
        }
    }

    pub(crate) fn is_rolling(self) -> bool {
        matches!(self, Self::Canary | Self::Nightly)
    }
}

#[derive(Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub host: String,
    pub name: String,
    pub size: u64,
    pub sha256: Digest,
    pub targets: Vec<String>,
    pub assets: Vec<Asset>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetRole {
    Worker,
    Launcher,
}

#[derive(Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub role: AssetRole,
    pub name: String,
    pub host: String,
    pub sha256: Digest,
}

#[cfg(test)]
fn require(condition: bool, reason: &'static str) -> Result<()> {
    condition
        .then_some(())
        .ok_or_else(|| Failure::integrity(reason))
}

#[cfg(test)]
impl Asset {
    pub fn verify(&self, bytes: &[u8]) -> Result<()> {
        require(
            Digest::of(bytes) == self.sha256,
            "release helper digest mismatch",
        )
    }
}

#[derive(Deserialize)]
pub struct Pointer {
    pub expires: u64,
    pub sequence: u64,
    pub selector: String,
    pub tag: Tag,
    pub record_sha256: Digest,
}

impl Pointer {
    pub fn record(&self, trust: &Trust, bytes: &[u8]) -> Result<Record> {
        let (record, _) = trust.record(bytes, &self.tag, Some(self.record_sha256))?;
        if self
            .selector
            .strip_prefix("commit:")
            .is_some_and(|c| c != record.commit)
        {
            return Err(Failure::integrity("pointer commit mismatch"));
        }
        Ok(record)
    }
}

#[cfg(test)]
mod tests;
