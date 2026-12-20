mod directory;
mod local;
pub use directory::{Invocation, Override, Source, Winner, discover, pinned_within};
pub use local::LocalCompiler;

use crate::{Digest, Failure, Result, Tag, install::valid_hex, statements::query};
use hirsel_config_schema::pkg_v1::ToolchainPin;
use std::{io::Read, path::PathBuf, str::FromStr};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Selector {
    Exact(Tag),
    Named(String),
}

impl FromStr for Selector {
    type Err = Failure;

    fn from_str(text: &str) -> Result<Self> {
        let name = query(&[b"selector", text.as_bytes()]).map_err(|_| {
            Failure::input("toolchain", format!("invalid toolchain selector {text:?}"))
        })?;
        let name =
            String::from_utf8(name).map_err(|_| Failure::integrity("invalid release selector"))?;
        if name.starts_with('v') {
            Ok(Self::Exact(Tag::try_from(name)?))
        } else {
            Ok(Self::Named(name))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pin {
    pub request: Selector,
    pub release: Tag,
    pub record: Digest,
}

fn canonical_digest(text: &str) -> Result<Digest> {
    if !valid_hex(text, 64) {
        return Err(Failure::input(
            "toolchain",
            "expected 64 lowercase hexadecimal digits",
        ));
    }
    text.parse()
}

impl TryFrom<ToolchainPin> for Pin {
    type Error = Failure;

    fn try_from(pin: ToolchainPin) -> Result<Self> {
        let request: Selector = pin.request.parse()?;
        let release: Tag = pin.release.parse()?;
        if release.version() != pin.release
            || query(&[
                b"pin",
                pin.request.as_bytes(),
                release.canonical().as_bytes(),
            ])? != b"yes"
        {
            return Err(Failure::input(
                "toolchain",
                format!(
                    "release {:?} does not resolve {:?}",
                    pin.release, pin.request
                ),
            ));
        }
        Ok(Self {
            request,
            release,
            record: canonical_digest(&pin.record_sha256)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Request {
    Published(Selector),
    Record(Digest),
    Pinned(Pin),
    Local {
        path: PathBuf,
        expect_commit: Option<String>,
    },
}

impl Request {
    fn explicit(text: &std::ffi::OsStr) -> Result<Self> {
        let path = std::path::Path::new(text);
        if path.is_absolute() {
            return Ok(Self::Local {
                path: path.into(),
                expect_commit: None,
            });
        }
        let text = text.to_str().ok_or_else(|| {
            Failure::input(
                "toolchain",
                "expected a UTF-8 release selector or an absolute path",
            )
        })?;
        if let Some(digest) = text.strip_prefix("record:") {
            return Ok(Self::Record(canonical_digest(digest)?));
        }
        Ok(Self::Published(text.parse()?))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup<'a> {
    Authorization,
    Tag(&'a Tag),
    Record(Digest),
    Pointer(&'a str),
}

pub trait Catalog {
    fn open(&self, key: Lookup<'_>) -> Result<Option<Box<dyn Read + '_>>>;
}

#[derive(Debug, serde::Deserialize)]
pub struct Release {
    pub tag: Tag,
    pub commit: String,
    pub record: Digest,
    pub archive: Digest,
    pub size: u64,
    pub host: String,
    pub targets: Vec<String>,
    #[serde(skip)]
    pub root: PathBuf,
    #[serde(skip)]
    pub envelope: Vec<u8>,
    pub launcher_asset: Option<(String, Digest)>,
}

impl std::fmt::Display for Selector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exact(tag) => f.write_str(&tag.canonical()),
            Self::Named(name) => f.write_str(name),
        }
    }
}
