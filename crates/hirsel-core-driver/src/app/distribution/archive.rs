use super::{AppRoot, Hash, Input, Output, Portable, ReleaseStatement, Requirements, Result, hash};
use crate::app::{
    CheckedPlan, Discovery, Evaluator, Selection, discover_with_sources, inventory::asset_path_rule,
};
use hirsel_pkg::{
    package_content::{
        ARCHIVE_LIMIT, CONTENT_LIMIT, Library, PACKAGE_LIMIT, PathTree, Root, frame_encoder,
    },
    package_store::Transport,
    publication_closure::{Key, LIBRARY, MAGIC, VERSION},
};
use hirsel_pkg_registry::package_sources::PackageSources;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use tempfile::TempDir;

const APP: u8 = 12;
const BLOB: u8 = 13;
const HEADER: usize = 8 << 20;
const PAYLOADS: usize = 65536;

pub fn is_archive(prefix: &[u8]) -> bool {
    prefix.starts_with(MAGIC) && prefix.get(8..10) == Some(&[VERSION, APP])
}

struct Payload {
    key: Key,
    expanded: usize,
    stored: usize,
    digest: Hash,
}
impl Payload {
    fn encode(&self, out: &mut Output) {
        self.key.write(|part| out.fixed(part));
        out.number((self.key.kind == LIBRARY) as u64);
        out.number(self.stored as u64);
        out.fixed(&self.digest);
        out.number(self.expanded as u64);
    }

    fn read(input: &mut Input<'_>) -> Result<Self> {
        let [kind] = input.array()?;
        let key = Key {
            kind,
            digest: input.array()?,
        };
        if !matches!(kind, APP | BLOB | LIBRARY) || input.number()? != (kind == LIBRARY) as u64 {
            return Err("unsupported App payload".into());
        }
        let stored = input.count(ARCHIVE_LIMIT)?;
        let digest = input.array()?;
        let expanded = input.count(if kind == LIBRARY {
            CONTENT_LIMIT
        } else {
            ARCHIVE_LIMIT
        })?;
        if kind != LIBRARY && stored != expanded {
            return Err("wrong raw App length".into());
        }
        Ok(Self {
            key,
            expanded,
            stored,
            digest,
        })
    }
}

fn charge(left: &mut usize, n: usize) -> Result<()> {
    *left = left.checked_sub(n).ok_or("App exceeds 512 MiB")?;
    Ok(())
}

pub struct Reopened {
    _stage: TempDir,
    pub content: Portable,
    pub plan: CheckedPlan,
    pub release: Option<ReleaseStatement>,
}

fn wire(root: AppRoot, release: &ReleaseStatement, inventory: &[u8]) -> Result<Hash> {
    let mut out = Output::default();
    out.fixed(&root.0);
    out.fixed(&release.mapping()?);
    out.fixed(inventory);
    Ok(hash("hirsel.app-wire.v1", &out.0))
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

fn stage(record: &[u8], blobs: BTreeMap<Hash, &[u8]>, directory: &std::path::Path) -> Result<()> {
    let mut input = Input(record);
    input.version()?;
    Requirements::read(&mut input)?;
    if input.text()? != "app.hirsel" {
        return Err("invalid App entry".into());
    }
    for _ in 0..input.count(PACKAGE_LIMIT)? {
        input.text()?;
        if input.count(1)? == 1 {
            input.take(32)?;
        }
    }
    for _ in 0..input.count(PAYLOADS)? {
        input.text()?;
        input.text()?;
        match input.count(3)? {
            2 => {
                input.take(32)?;
                if input.count(1)? == 1 {
                    input.take(32)?;
                }
            }
            0 | 1 | 3 => (),
            _ => return Err("unsupported App edge".into()),
        }
    }
    let mut paths = PathTree::default();
    let mut used = BTreeSet::new();
    let mut left = ARCHIVE_LIMIT;
    let mut previous = None;
    for _ in 0..input.count(PAYLOADS)? {
        let name = input.text()?;
        asset_path_rule(name)?;
        let order = Output::string(name);
        if previous.replace(order.clone()).is_some_and(|p| p >= order) {
            return Err("duplicate or unordered App file".into());
        }
        let path = directory.join(name);
        let io = |e: std::io::Error| e.to_string();
        if input.count(1)? == 0 {
            fs::create_dir_all(path).map_err(io)?;
            continue;
        }
        paths.insert(name)?;
        let size = input.count(left)?;
        charge(&mut left, size)?;
        let digest = input.array()?;
        let bytes = blobs.get(&digest).ok_or("missing App blob")?;
        if bytes.len() != size {
            return Err("App file length mismatch".into());
        }
        used.insert(digest);
        fs::create_dir_all(path.parent().unwrap()).map_err(io)?;
        use std::io::Write;
        fs::File::create_new(path)
            .and_then(|mut f| f.write_all(bytes))
            .map_err(io)?;
    }
    input.take(32)?;
    if !input.0.is_empty() || used.len() != blobs.len() {
        return Err("excess App bytes".into());
    }
    Ok(())
}

impl Evaluator {
    pub fn reopen(
        &mut self,
        bytes: &[u8],
        pin: Option<AppRoot>,
        selection: &Selection,
        verify: impl FnOnce(&ReleaseStatement, Hash, &[u8]) -> Result<()>,
    ) -> Result<Reopened> {
        if bytes.len() > ARCHIVE_LIMIT || !is_archive(bytes) {
            return Err("unsupported or oversized App archive".into());
        }
        let mut body = Input(&bytes[10..]);
        let root = AppRoot(body.array()?);
        if pin.is_some_and(|p| p != root) {
            return Err("App root mismatch".into());
        }
        let mut header = Input(body.bytes(HEADER)?);
        if bytes.len() - body.0.len() > HEADER {
            return Err("App header exceeds 8 MiB".into());
        }
        let release = if header.count(1)? == 1 {
            let statement = ReleaseStatement::decode(header.bytes(HEADER)?)?;
            let proof = header.bytes(HEADER)?;
            if statement.root != root {
                return Err("wrong signed App root".into());
            }
            verify(&statement, wire(root, &statement, header.0)?, proof)?;
            Some(statement)
        } else {
            None
        };
        let mut payloads = Vec::new();
        let mut previous = None;
        let mut left = ARCHIVE_LIMIT;
        let mut packages = 0;
        for _ in 0..header.count(PAYLOADS)? {
            let p = Payload::read(&mut header)?;
            if previous.replace(p.key).is_some_and(|k| k >= p.key) {
                return Err("duplicate or unordered App payload".into());
            }
            charge(&mut left, p.expanded)?;
            if p.key.kind == LIBRARY {
                packages += 1;
                if packages > PACKAGE_LIMIT {
                    return Err("too many App libraries".into());
                }
            }
            let payload = body.take(p.stored)?;
            if Hash::from(Sha256::digest(payload)) != p.digest {
                return Err("App wire digest mismatch".into());
            }
            payloads.push((p, payload));
        }
        if !header.0.is_empty() || !body.0.is_empty() {
            return Err("trailing App archive bytes".into());
        }
        let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
        let directory = scratch.path().join("workspace");
        let store = PackageSources::with_transport(
            Some(scratch.path().join("packages")),
            Transport::offline(),
        )?;
        let mut blobs = BTreeMap::new();
        let mut record = None;
        let mut roots = BTreeSet::new();
        for (p, payload) in payloads {
            match p.key.kind {
                APP if p.key.digest == root.0 && hash("hirsel.app-root.v1", payload) == root.0 => {
                    record = Some(payload)
                }
                BLOB if p.key.digest == p.digest => {
                    blobs.insert(p.digest, payload);
                }
                LIBRARY => {
                    let key = Root(p.key.digest);
                    let library = Library::read_frame_pinned(payload, Some(p.stored as u64), key)?;
                    if library.encoded.len() != p.expanded {
                        return Err("App library size mismatch".into());
                    }
                    store
                        .cache
                        .install_entry(key, &library.encoded)
                        .map_err(|e| e.to_string())?;
                    roots.insert(key);
                }
                _ => return Err("invalid App payload digest".into()),
            }
        }
        let record = record.ok_or("missing App root record")?;
        stage(record, blobs, &directory)?;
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
