use super::{AppRoot, Hash, Input, Output, ReleaseStatement, Requirements, Result, hash};
use hirsel_pkg::{
    package_content::{ARCHIVE_LIMIT, CONTENT_LIMIT, Library, PACKAGE_LIMIT, PathTree, Root},
    package_store::Transport,
    publication_closure::{Key, LIBRARY, MAGIC, VERSION},
};
use hirsel_pkg_registry::package_sources::PackageSources;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use tempfile::TempDir;

pub const APP: u8 = 12;
pub const BLOB: u8 = 13;
pub const HEADER: usize = 8 << 20;
pub const PAYLOADS: usize = 65536;

pub fn is_archive(prefix: &[u8]) -> bool {
    prefix.starts_with(MAGIC) && prefix.get(8..10) == Some(&[VERSION, APP])
}

pub struct Payload {
    pub key: Key,
    pub expanded: usize,
    pub stored: usize,
    pub digest: Hash,
}
impl Payload {
    pub fn encode(&self, out: &mut Output) {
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

pub fn charge(left: &mut usize, n: usize) -> Result<()> {
    *left = left.checked_sub(n).ok_or("App exceeds 512 MiB")?;
    Ok(())
}

pub fn wire(root: AppRoot, release: &ReleaseStatement, inventory: &[u8]) -> Result<Hash> {
    let mut out = Output::default();
    out.fixed(&root.0);
    out.fixed(&release.mapping()?);
    out.fixed(inventory);
    Ok(hash("hirsel.app-wire.v1", &out.0))
}

pub fn asset_path_rule(path: &str) -> Result<()> {
    if path.is_empty() || path.len() > 1024 {
        return Err("path over 1024 bytes".into());
    }
    if path.starts_with('/') || path.ends_with('/') || path.contains('\0') || path.contains('\\') {
        return Err(format!("bad asset path {path:?}"));
    }
    for component in path.split('/') {
        if component.is_empty() || component.len() > 255 {
            return Err("component over 255 bytes".into());
        }
        // A served tree keeps dotfiles such as `.well-known`; only `.` and `..` are refused.
        let name = component.strip_prefix('.').unwrap_or(component);
        let mut bytes = name.bytes();
        let first = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'+';
        if !bytes.next().is_some_and(first) || !bytes.all(|b| first(b) || b".-".contains(&b)) {
            return Err(format!("bad component {component:?}"));
        }
    }
    Ok(())
}

fn stage(
    record: &[u8],
    blobs: BTreeMap<Hash, &[u8]>,
    directory: &std::path::Path,
) -> Result<Inventory> {
    let mut input = Input(record);
    input.version()?;
    let requirements = Requirements::read(&mut input)?;
    if input.text()? != "app.hirsel" {
        return Err("invalid App entry".into());
    }
    let mut members = BTreeMap::new();
    for _ in 0..input.count(PACKAGE_LIMIT)? {
        let member = input.text()?.to_owned();
        let root = if input.count(1)? == 1 {
            Some(Root(input.array()?))
        } else {
            None
        };
        if members.insert(member, root).is_some() {
            return Err("duplicate App member".into());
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
    let mut names = Vec::new();
    let mut paths = PathTree::default();
    let mut used = BTreeSet::new();
    let mut left = ARCHIVE_LIMIT;
    let mut previous = None;
    for _ in 0..input.count(PAYLOADS)? {
        let name = input.text()?;
        asset_path_rule(name)?;
        names.push(name.to_owned());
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
    let declarations = super::DeclarationDigest(input.array()?);
    if !input.0.is_empty() || used.len() != blobs.len() {
        return Err("excess App bytes".into());
    }
    Ok(Inventory {
        requirements,
        members,
        names,
        declarations,
    })
}

pub struct Inventory {
    pub requirements: Requirements,
    pub members: BTreeMap<String, Option<Root>>,
    pub names: Vec<String>,
    pub declarations: super::DeclarationDigest,
}

pub struct Staged {
    pub scratch: TempDir,
    pub directory: std::path::PathBuf,
    pub store: PackageSources,
    pub roots: BTreeSet<Root>,
    pub record: Vec<u8>,
    pub release: Option<ReleaseStatement>,
    pub inventory: Inventory,
    pub root: AppRoot,
}

pub fn open(
    bytes: &[u8],
    pin: Option<AppRoot>,
    verify: impl FnOnce(&ReleaseStatement, Hash, &[u8]) -> Result<()>,
) -> Result<Staged> {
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
    let inventory = stage(record, blobs, &directory)?;
    Ok(Staged {
        scratch,
        directory,
        store,
        roots,
        record: record.to_owned(),
        release,
        inventory,
        root,
    })
}
