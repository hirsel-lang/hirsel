use super::session::{Attempt, ClassAssetReuse, Event, ManifestFile, PackageRoot};
use super::{Images, Launcher};
use hirsel_core_ids::hex;
use hirsel_host_tools::durable_publish;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

mod collect;
mod generation;
pub(super) use generation::browser_file;
use generation::materialize;
pub use generation::open_tree;

/// A dev member's private snapshot, pinned once for all its serving starts.
/// Keep the read-only tree beneath a private temporary directory.
#[derive(Debug)]
pub struct DevAssets {
    directory: tempfile::TempDir,
    pub(super) root: File,
}

impl DevAssets {
    pub fn stage(
        populate: impl FnOnce(&Path) -> Result<(), Box<dyn std::error::Error>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let directory = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let tree = directory.path().join("tree");
        fs::create_dir(&tree)?;
        populate(&tree)?;
        let staged = Self {
            root: File::open(&tree)?,
            directory,
        };
        make_tree_readonly(&tree)?;
        Ok(staged)
    }
}

impl Drop for DevAssets {
    fn drop(&mut self) {
        use std::os::fd::AsFd;
        if let Ok(parent) = File::open(self.directory.path()) {
            let _ = super::group_dir::remove_entry(parent.as_fd(), "tree".as_ref());
        }
    }
}

const NEED_PART: usize = 4096;

pub const MAX_ASSET_BYTES: u64 = 512 << 20;

pub const MAX_ASSET_FILES: usize = 65_536;

const EMPTY_SHA256: [u8; 32] = [
    0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9, 0x24,
    0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52, 0xb8, 0x55,
];

pub(super) fn need_events(attempt: Attempt, digests: Vec<Vec<u8>>) -> Vec<Event> {
    let count = digests.len().div_ceil(NEED_PART);
    digests
        .chunks(NEED_PART)
        .enumerate()
        .map(|(i, part)| Event::AssetsNeed(attempt, part.to_vec(), i + 1 == count))
        .collect()
}

impl<I: Images> Launcher<I> {
    pub(super) fn stage_assets(
        &mut self,
        attempt: Attempt,
        roots: Vec<String>,
        files: Vec<ManifestFile>,
        reuse: Option<ClassAssetReuse>,
    ) {
        self.session
            .extend(self.assets.start(attempt, roots, files, reuse));
    }

    pub(super) fn stage_packages(
        &mut self,
        attempt: Attempt,
        manifest: Vec<PackageRoot>,
        held: Vec<[u8; 32]>,
    ) {
        self.session
            .extend(self.packages.start(attempt, manifest, held));
    }

    pub(super) fn stage_data(&mut self, attempt: Attempt, bytes: &[u8]) {
        if self.packages.contains(attempt) {
            let event = self.packages.data(attempt, bytes);
            self.emit(event);
        } else {
            self.session.extend(self.assets.data(attempt, bytes));
        }
    }

    pub(super) fn stage_end(&mut self, attempt: Attempt) {
        if self.packages.contains(attempt) {
            let event = self.packages.end(attempt);
            self.emit(event);
        } else {
            self.session.extend(self.assets.end(attempt));
        }
    }
}

struct MissingBlob {
    path: String,
    digest: [u8; 32],
    len: u64,
}

struct ActiveWrite {
    tmp_path: PathBuf,
    file: File,
    hasher: Sha256,
    written: u64,
}

struct PendingStage {
    roots: Vec<String>,
    files: Vec<(String, [u8; 32], u64)>,
    missing: Vec<MissingBlob>,
    acknowledge_data: bool,
    at: usize,
    active: Option<ActiveWrite>,
}

pub struct AssetStager {
    blobs_dir: PathBuf,
    generations_dir: PathBuf,
    pending: HashMap<Attempt, PendingStage>,
    fresh: BTreeSet<[u8; 32]>,
}

pub(crate) fn generations_dir(state: &Path) -> PathBuf {
    state.join("assets").join("generations")
}

impl AssetStager {
    pub fn new(state: &Path) -> Self {
        Self {
            blobs_dir: state.join("assets").join("blobs"),
            generations_dir: generations_dir(state),
            pending: HashMap::new(),
            fresh: BTreeSet::new(),
        }
    }

    pub fn clear(&mut self) {
        let keys: Vec<Attempt> = self.pending.keys().copied().collect();
        for a in keys {
            self.cancel(a);
        }
    }

    pub fn cancel(&mut self, attempt: Attempt) {
        if let Some(mut p) = self.pending.remove(&attempt)
            && let Some(active) = p.active.take()
        {
            drop(active.file);
            let _ = fs::remove_file(&active.tmp_path);
        }
    }

    pub fn start(
        &mut self,
        attempt: Attempt,
        roots: Vec<String>,
        files: Vec<ManifestFile>,
        reuse: Option<ClassAssetReuse>,
    ) -> Vec<Event> {
        self.cancel(attempt);
        match self.start_inner(attempt, roots, files, reuse) {
            Ok(events) => events,
            Err(why) => vec![Event::AssetsFailed(attempt, why)],
        }
    }

    fn start_inner(
        &mut self,
        attempt: Attempt,
        roots: Vec<String>,
        files: Vec<ManifestFile>,
        reuse: Option<ClassAssetReuse>,
    ) -> Result<Vec<Event>, String> {
        let limit = reuse.as_ref().map_or(MAX_ASSET_BYTES, |scope| {
            scope.byte_limit.min(MAX_ASSET_BYTES)
        });
        if limit == 0 {
            return Err("class asset staging is disabled".into());
        }
        let acknowledge_data = reuse.is_some();
        validate_roots(&roots)?;
        if files.len() > MAX_ASSET_FILES {
            return Err(format!(
                "asset manifest exceeds maximum file count ({MAX_ASSET_FILES}), requested {} files",
                files.len()
            ));
        }
        let visible = reuse
            .map(|scope| {
                let requested: BTreeSet<&[u8]> =
                    files.iter().map(|file| file.digest.as_slice()).collect();
                let mut retained = BTreeSet::new();
                for digest in scope.generations {
                    let path = self.generations_dir.join(hex::encode(&digest));
                    let blobs = generation::blobs_of(&path, &digest)
                        .ok_or("held generation unavailable")?;
                    retained.extend(
                        blobs
                            .into_iter()
                            .filter(|blob| requested.contains(blob.as_slice())),
                    );
                }
                Ok::<_, String>(retained)
            })
            .transpose()?;
        let mut parsed_files = Vec::with_capacity(files.len());
        let mut seen_paths = BTreeSet::new();
        let mut total_bytes: u64 = 0;
        let mut missing = Vec::new();
        let mut lengths = std::collections::BTreeMap::new();

        fs::create_dir_all(&self.blobs_dir).map_err(|e| format!("create asset blob cache: {e}"))?;

        for (idx, f) in files.iter().enumerate() {
            if !plain_rel_path(&f.path) {
                return Err(format!(
                    "asset file `{}` is not a plain relative path",
                    f.path
                ));
            }
            if !roots.iter().any(|r| under_root(&f.path, r)) {
                return Err(format!(
                    "asset file `{}` lies outside every declared target directory",
                    f.path
                ));
            }
            if idx > 0 && files[idx - 1].path >= f.path {
                return Err("asset manifest files must be sorted and unique".into());
            }
            let digest: [u8; 32] = f
                .digest
                .as_slice()
                .try_into()
                .map_err(|_| format!("asset file `{}` digest must be 32 bytes", f.path))?;
            if f.len == 0 && digest != EMPTY_SHA256 {
                return Err(format!("empty asset file `{}` has invalid digest", f.path));
            }
            let amount = u128::from(total_bytes) + u128::from(f.len);
            if amount > u128::from(limit) {
                return Err(format!(
                    "asset bundle exceeds maximum size ({limit} bytes), requested {amount} bytes"
                ));
            }
            total_bytes = amount as u64;
            seen_paths.insert(f.path.as_str());
            let previous = lengths.insert(digest, f.len);
            if previous.is_some_and(|len| len != f.len) {
                return Err("a blob digest has conflicting lengths".into());
            }
            if f.len > 0
                && previous.is_none()
                && (visible
                    .as_ref()
                    .is_some_and(|blobs| !blobs.contains(&digest))
                    || !cached_blob_intact(&self.blob_path(&digest), &digest, f.len))
            {
                missing.push(MissingBlob {
                    path: f.path.clone(),
                    digest,
                    len: f.len,
                });
            }
            parsed_files.push((f.path.clone(), digest, f.len));
        }

        for f in &files {
            for (pos, _) in f.path.match_indices('/') {
                if seen_paths.contains(&f.path[..pos]) {
                    return Err(format!(
                        "asset file `{}` conflicts with directory prefix",
                        f.path
                    ));
                }
            }
        }

        if missing.is_empty() {
            let digest = self.materialize(attempt, &roots, &parsed_files)?;
            return Ok(vec![Event::AssetsStaged(attempt, digest)]);
        }

        let events = need_events(attempt, missing.iter().map(|m| m.digest.to_vec()).collect());
        self.pending.insert(
            attempt,
            PendingStage {
                roots,
                files: parsed_files,
                missing,
                acknowledge_data,
                at: 0,
                active: None,
            },
        );
        Ok(events)
    }

    pub fn data(&mut self, attempt: Attempt, chunk: &[u8]) -> Vec<Event> {
        let res = self.data_inner(attempt, chunk);
        if let Err(why) = res {
            self.cancel(attempt);
            vec![Event::AssetsFailed(attempt, why)]
        } else if self
            .pending
            .get(&attempt)
            .is_some_and(|p| p.acknowledge_data)
        {
            vec![Event::AssetsAccepted(attempt)]
        } else {
            Vec::new()
        }
    }

    fn data_inner(&mut self, attempt: Attempt, chunk: &[u8]) -> Result<(), String> {
        let blobs_dir = self.blobs_dir.clone();
        let pending = self
            .pending
            .get_mut(&attempt)
            .ok_or_else(|| "unknown asset staging attempt".to_string())?;
        let mut pos = 0usize;
        while pos < chunk.len() {
            if pending.at >= pending.missing.len() {
                return Err("trailing bytes past the last needed asset blob".into());
            }
            let target = &pending.missing[pending.at];
            if pending.active.is_none() {
                let tmp_path = blobs_dir.join(format!(
                    ".part-{:016x}{:016x}-{}",
                    attempt.hi, attempt.lo, pending.at
                ));
                let file = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&tmp_path)
                    .map_err(|e| format!("create asset blob temp file: {e}"))?;
                pending.active = Some(ActiveWrite {
                    tmp_path,
                    file,
                    hasher: Sha256::new(),
                    written: 0,
                });
            }
            let active = pending.active.as_mut().expect("active write initialized");
            let remaining = (target.len - active.written) as usize;
            let take = remaining.min(chunk.len() - pos);
            let slice = &chunk[pos..pos + take];
            active
                .file
                .write_all(slice)
                .map_err(|e| format!("write asset blob {}: {e}", target.path))?;
            active.hasher.update(slice);
            active.written += take as u64;
            pos += take;

            if active.written == target.len {
                let finished = pending.active.take().expect("active write present");
                let digest: [u8; 32] = finished.hasher.finalize().into();
                if digest != target.digest {
                    drop(finished.file);
                    let _ = fs::remove_file(&finished.tmp_path);
                    return Err(format!(
                        "asset blob for `{}` does not match its declared SHA-256 digest",
                        target.path
                    ));
                }
                drop(finished.file);
                let _ = fs::set_permissions(&finished.tmp_path, fs::Permissions::from_mode(0o444));
                let dest = blobs_dir.join(hex::encode(&digest));
                durable_publish(&finished.tmp_path, &dest)
                    .map_err(|e| format!("commit asset blob {}: {e}", target.path))?;
                pending.at += 1;
            }
        }
        Ok(())
    }

    pub fn end(&mut self, attempt: Attempt) -> Vec<Event> {
        let Some(pending) = self.pending.remove(&attempt) else {
            return vec![Event::AssetsFailed(
                attempt,
                "unknown asset staging attempt".into(),
            )];
        };
        if let Some(active) = pending.active {
            drop(active.file);
            let _ = fs::remove_file(&active.tmp_path);
            return vec![Event::AssetsFailed(
                attempt,
                format!(
                    "asset stream ended prematurely within `{}`",
                    pending.missing[pending.at].path
                ),
            )];
        }
        if pending.at < pending.missing.len() {
            return vec![Event::AssetsFailed(
                attempt,
                format!(
                    "asset stream ended before `{}`",
                    pending.missing[pending.at].path
                ),
            )];
        }
        match self.materialize(attempt, &pending.roots, &pending.files) {
            Ok(digest) => vec![Event::AssetsStaged(attempt, digest)],
            Err(why) => vec![Event::AssetsFailed(attempt, why)],
        }
    }

    fn materialize(
        &mut self,
        attempt: Attempt,
        roots: &[String],
        files: &[(String, [u8; 32], u64)],
    ) -> Result<Vec<u8>, String> {
        let digest = materialize(
            &self.blobs_dir,
            &self.generations_dir,
            attempt,
            roots,
            files,
        )?;
        self.fresh
            .insert(digest.as_slice().try_into().expect("a SHA-256 digest"));
        Ok(digest)
    }

    fn blob_path(&self, digest: &[u8; 32]) -> PathBuf {
        self.blobs_dir.join(hex::encode(digest))
    }
}

pub fn plain_rel_path(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return false;
    }
    for comp in path.split('/') {
        if comp.is_empty() || comp == "." || comp == ".." {
            return false;
        }
    }
    true
}

fn under_root(path: &str, root: &str) -> bool {
    path.strip_prefix(root)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn validate_roots(roots: &[String]) -> Result<(), String> {
    if roots.is_empty() {
        return Err("asset manifest declares no target directories".into());
    }
    for (i, root) in roots.iter().enumerate() {
        if !plain_rel_path(root) {
            return Err(format!(
                "asset target directory `{root}` is not a plain relative path"
            ));
        }
        for prior in &roots[..i] {
            if prior == root || under_root(root, prior) || under_root(prior, root) {
                return Err(format!(
                    "duplicate or overlapping asset target directory `{root}`"
                ));
            }
        }
    }
    Ok(())
}

fn make_tree_readonly(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            make_tree_readonly(&entry.path())?;
        }
        fs::set_permissions(path, fs::Permissions::from_mode(0o555))?;
    } else if meta.is_file() {
        fs::set_permissions(path, fs::Permissions::from_mode(0o444))?;
    }
    Ok(())
}

fn cached_blob_intact(path: &Path, digest: &[u8; 32], len: u64) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    let intact = meta.is_file()
        && meta.len() == len
        && File::open(path)
            .and_then(|mut file| copy_hashed(&mut file, &mut io::sink()))
            .is_ok_and(|copied| copied == (len, *digest));
    if !intact {
        let _ = fs::remove_file(path);
    }
    intact
}

fn copy_hashed(reader: &mut impl Read, writer: &mut impl Write) -> io::Result<(u64, [u8; 32])> {
    let mut hasher = Sha256::new();
    let mut copied = 0u64;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = match reader.read(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            n => n?,
        };
        if n == 0 {
            return Ok((copied, hasher.finalize().into()));
        }
        hasher.update(&buf[..n]);
        writer.write_all(&buf[..n])?;
        copied += n as u64;
    }
}
