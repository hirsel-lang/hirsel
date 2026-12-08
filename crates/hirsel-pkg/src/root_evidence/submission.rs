//! The public `places.publish` request body (not launcher.Tree / its manifest).
use super::Hash;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Component, Path};

/// Borrows the staged bytes, including the lock and vendored C; no path here is opened.
/// The admission owner applies its request/expanded-byte limits before parsing.
pub struct Submission<'a> {
    pub(super) tree: Hash,
    pub package: &'a str,
    files: BTreeMap<&'a str, &'a [u8]>,
}

impl<'a> Submission<'a> {
    pub fn parse(body: &'a [u8]) -> Result<Self, &'static str> {
        fn count(bytes: &mut &[u8]) -> Result<usize, &'static str> {
            let word = bytes.split_off(..8).ok_or("truncated publish count")?;
            u64::from_le_bytes(word.try_into().unwrap())
                .try_into()
                .map_err(|_| "publish field too long")
        }
        fn field<'a>(bytes: &mut &'a [u8]) -> Result<&'a [u8], &'static str> {
            let n = count(bytes)?;
            bytes.split_off(..n).ok_or("truncated publish field")
        }
        fn text<'a>(bytes: &mut &'a [u8]) -> Result<&'a str, &'static str> {
            std::str::from_utf8(field(bytes)?).map_err(|_| "invalid publish text")
        }
        let mut bytes = body;
        let package = text(&mut bytes)?;
        for _ in 0..count(&mut bytes)? {
            text(&mut bytes)?;
        }
        let mut files = BTreeMap::new();
        for _ in 0..count(&mut bytes)? {
            let path = text(&mut bytes)?;
            if path.is_empty()
                || path
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..")
                || Path::new(path)
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
                || files.insert(path, field(&mut bytes)?).is_some()
            {
                return Err("invalid or duplicate publish path");
            }
        }
        if !bytes.is_empty()
            || !files.contains_key("hirsel.lock")
            || !files.contains_key("hirsel.hcfg")
        {
            return Err("incomplete or trailing publish body");
        }
        Ok(Self {
            tree: Sha256::digest(body).into(),
            package,
            files,
        })
    }

    pub fn tree(&self) -> Hash {
        self.tree
    }
    pub fn file(&self, path: &str) -> Option<&'a [u8]> {
        self.files.get(path).copied()
    }
    pub fn lock(&self) -> &'a [u8] {
        self.files["hirsel.lock"]
    }

    /// A host-store cache hit never produces this witness.
    pub fn supplies(
        &self,
        id: &crate::package_content::Id,
        root: crate::package_content::Root,
        version: &crate::package_manifest::name::Version,
    ) -> Result<bool, String> {
        use crate::package_content::{Content, Root};
        let hex = hirsel_core_ids::hex::encode(&root.0);
        let Some(bytes) = self.file(&format!("vendor/packages/{}/{}", &hex[..2], &hex[2..])) else {
            return Ok(false);
        };
        if Root::of(bytes) != root {
            return Err(format!("submitted bytes do not match {root}"));
        }
        let content = Content::decode_as(&bytes::Bytes::copy_from_slice(bytes), false)?;
        if content.id != *id || content.version != *version {
            return Err(format!("wrong submitted package for {id}"));
        }
        Ok(true)
    }
}
