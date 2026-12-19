use super::{AppRoot, Hash, Output, Portable, ReleaseStatement, Result};
use crate::app::{CheckedPlan, Discovery, Evaluator, Selection, discover_with_sources};
pub use hirsel_code_admission::app::distribution::archive::is_archive;
use hirsel_code_admission::app::distribution::archive::{
    APP, BLOB, HEADER, PAYLOADS, Payload, Staged, charge, open, wire,
};
use hirsel_pkg::{
    package_content::{ARCHIVE_LIMIT, frame_encoder},
    publication_closure::{Key, LIBRARY, MAGIC, VERSION},
};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
pub struct Reopened {
    _stage: TempDir,
    pub content: Portable,
    pub plan: CheckedPlan,
    pub release: Option<ReleaseStatement>,
}

pub struct Signing<'a> {
    pub statement: &'a ReleaseStatement,
    pub sign: &'a mut dyn FnMut(Hash) -> Result<Vec<u8>>,
}

impl Portable {
    pub fn archive(&self, signing: Option<Signing<'_>>) -> Result<Vec<u8>> {
        let mut inventory = Output::default();
        let count = self.files.blobs.len() + self.libraries.len() + 1;
        if count > PAYLOADS {
            return Err("too many App payloads".into());
        }
        inventory.number(count as u64);
        let mut body = Vec::new();
        let mut left = ARCHIVE_LIMIT;
        let mut put = |kind, digest, expanded, bytes: &[u8]| -> Result<()> {
            charge(&mut left, expanded)?;
            if body.len() + bytes.len() > ARCHIVE_LIMIT {
                return Err("stored App exceeds 512 MiB".into());
            }
            Payload {
                key: Key { kind, digest },
                expanded,
                stored: bytes.len(),
                digest: Sha256::digest(bytes).into(),
            }
            .encode(&mut inventory);
            body.extend_from_slice(bytes);
            Ok(())
        };
        let mut encoder = frame_encoder()?;
        let mut frame = Vec::new();
        for (root, bytes) in &self.libraries {
            encoder.encode_into(&mut frame, bytes)?;
            put(LIBRARY, root.0, bytes.len(), &frame)?;
        }
        let root = self.root();
        put(APP, root.0, self.record.len(), &self.record)?;
        for (digest, bytes) in &self.files.blobs {
            put(BLOB, *digest, bytes.len(), bytes)?
        }
        let mut header = Output::default();
        header.number(signing.is_some() as u64);
        if let Some(s) = signing {
            if s.statement.root != root
                || s.statement.declarations != self.declarations
                || s.statement.requirements != self.requirements
            {
                return Err("release does not match App".into());
            }
            header.bytes(&s.statement.encode()?);
            header.bytes(&(s.sign)(wire(root, s.statement, &inventory.0)?)?);
        }
        header.fixed(&inventory.0);
        let mut out = Output::default();
        out.fixed(MAGIC);
        out.fixed(&[VERSION, APP]);
        out.fixed(&root.0);
        out.bytes(&header.0);
        if out.0.len() > HEADER || out.0.len() + body.len() > ARCHIVE_LIMIT {
            return Err("App header or file over limit".into());
        }
        out.fixed(&body);
        Ok(out.0)
    }
}

impl Evaluator {
    pub fn reopen(
        &mut self,
        bytes: &[u8],
        pin: Option<AppRoot>,
        selection: &Selection,
        verify: impl FnOnce(&ReleaseStatement, Hash, &[u8]) -> Result<()>,
    ) -> Result<Reopened> {
        let Staged {
            scratch,
            directory,
            store,
            roots,
            record,
            release,
            ..
        } = open(bytes, pin, verify)?;
        let Discovery::Composition(capture) =
            discover_with_sources(&directory, std::path::Path::new("app.hirsel"), store)
                .map_err(|e| e.to_string())?
        else {
            return Err("missing App composition".into());
        };
        let (content, plan) = self.portable(&capture, selection)?;
        if content.record != record
            || !content.libraries.keys().copied().eq(roots)
            || release.as_ref().is_some_and(|s| {
                s.requirements != content.requirements || s.declarations != content.declarations
            })
        {
            return Err("App closure or declaration mismatch".into());
        }
        Ok(Reopened {
            _stage: scratch,
            content,
            plan,
            release,
        })
    }
}
