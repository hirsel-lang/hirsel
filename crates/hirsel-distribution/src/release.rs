use crate::statements::query;
use crate::{Failure, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{cmp::Ordering, fmt, str::FromStr};

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Tag {
    version: String,
    pub(crate) rolling: bool,
}

impl Tag {
    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn canonical(&self) -> String {
        format!("v{}", self.version)
    }

    pub fn cmp_precedence(&self, other: &Self) -> Result<Ordering> {
        match query(&[
            b"precedence",
            self.canonical().as_bytes(),
            other.canonical().as_bytes(),
        ])?
        .as_slice()
        {
            b"-1" => Ok(Ordering::Less),
            b"0" => Ok(Ordering::Equal),
            b"1" => Ok(Ordering::Greater),
            _ => Err(Failure::integrity("invalid version comparison")),
        }
    }

    pub fn asset(&self, host: &str) -> String {
        format!("hirsel-{}-{host}.tar.gz", self.canonical())
    }
}

impl FromStr for Tag {
    type Err = Failure;

    fn from_str(text: &str) -> Result<Self> {
        let rolling = match query(&[b"tag", text.as_bytes()]).as_deref() {
            Ok(b"rolling") => true,
            Ok(b"tagged") => false,
            _ => {
                return Err(Failure::input(
                    "version",
                    "--version requires an exact SemVer version",
                ));
            }
        };
        Ok(Self {
            version: text.strip_prefix('v').unwrap_or(text).into(),
            rolling,
        })
    }
}

impl TryFrom<String> for Tag {
    type Error = Failure;

    fn try_from(text: String) -> Result<Self> {
        let tag: Self = text.parse()?;
        if text != tag.canonical() {
            return Err(Failure::integrity(
                "release record requires a canonical tag",
            ));
        }
        Ok(tag)
    }
}

impl From<Tag> for String {
    fn from(tag: Tag) -> Self {
        tag.canonical()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Digest(pub(crate) [u8; 32]);

impl Digest {
    pub fn of(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    pub(crate) fn finish(hash: Sha256) -> Self {
        Self(hash.finalize().into())
    }
}

impl FromStr for Digest {
    type Err = Failure;

    fn from_str(text: &str) -> Result<Self> {
        let invalid = || Failure::integrity("expected 64 hexadecimal SHA-256 digits");
        let mut digest = [0; 32];
        if text.len() != 64 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        for (slot, pair) in digest.iter_mut().zip(text.as_bytes().chunks_exact(2)) {
            let pair = std::str::from_utf8(pair).map_err(|_| invalid())?;
            *slot = u8::from_str_radix(pair, 16).map_err(|_| invalid())?;
        }
        Ok(Self(digest))
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl TryFrom<String> for Digest {
    type Error = Failure;

    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}

impl From<Digest> for String {
    fn from(digest: Digest) -> Self {
        digest.to_string()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Channel {
    Default,
    Latest,
    Canary,
    Nightly,
    Exact(Tag),
}

impl Channel {
    pub(crate) fn for_upgrade(flags: &crate::arguments::Options) -> Result<Self> {
        if flags.contains_key("--check") && flags.contains_key("--dry-run") {
            return Err(Failure::input(
                "mode",
                "--check and --dry-run are mutually exclusive",
            ));
        }
        Self::select(
            flags.get("--version").map(String::as_str),
            flags.get("--channel").map(String::as_str),
        )
    }

    pub fn select(version: Option<&str>, channel: Option<&str>) -> Result<Self> {
        match (version, channel) {
            (Some(_), Some(_)) => Err(Failure::input(
                "version",
                "--version and --channel are mutually exclusive",
            )),
            (Some(version), None) => version.parse().map(Self::Exact),
            (None, None) => Ok(Self::Default),
            (None, Some("latest")) => Ok(Self::Latest),
            (None, Some("canary")) => Ok(Self::Canary),
            (None, Some("nightly")) => Ok(Self::Nightly),
            (None, Some(_)) => Err(Failure::input(
                "channel",
                "expected latest, canary or nightly",
            )),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Latest => "latest",
            Self::Canary => "canary",
            Self::Nightly => "nightly",
            Self::Exact(_) => "exact",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Current,
    Ahead,
    Available,
    Planned,
}

impl crate::selection::Release {
    pub(crate) fn asset(&self) -> String {
        self.tag.asset(&self.host)
    }

    pub(crate) fn status(
        &self,
        channel: &Channel,
        current: &Tag,
        archive: Digest,
        dry_run: bool,
    ) -> Result<Status> {
        if self.tag == *current {
            if self.archive != archive {
                return Err(Failure::integrity(format!(
                    "archive checksum changed for {}",
                    self.tag.canonical()
                )));
            }
            return Ok(Status::Current);
        }
        if !matches!(channel, Channel::Exact(_)) && !self.tag.cmp_precedence(current)?.is_gt() {
            return Ok(Status::Ahead);
        }
        Ok(if dry_run {
            Status::Planned
        } else {
            Status::Available
        })
    }
}
