use super::finite::Failure;
use super::{CHUNK, Source};
use crate::launcher::assets::{MAX_ASSET_BYTES, MAX_ASSET_FILES, plain_rel_path};
use crate::operator::{AssetFile, AssetManifest, Registration};
use hirsel_config_schema::{
    deployment,
    pkg_v1::{Asset, ReviewedAsset},
};
use hirsel_core_ids::{ContentHash, hex};
use hirsel_core_ir::release_recipe::Recipe;
use hirsel_pkg::{
    package_content::{Content, Id, PathTree, check_identity},
    package_files::{open_directory, walk},
    package_lock::{LockSource, Row, RowKind},
    package_manifest::{self, Dependency, GitSource, Selections, SourceLocation, name::Version},
    package_store::{Entry, PackageStore},
};
use rustix::fs::{Dir, Mode, OFlags, openat};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;

enum Blob {
    Local(u64, u64),
    Library(Vec<u8>),
}

pub(crate) struct AssetBundle {
    pub manifest: AssetManifest,
    snapshot: File,
    blobs: HashMap<[u8; 32], Blob>,
}

struct Libraries<'a> {
    dependencies: BTreeMap<String, Dependency>,
    selections: Selections,
    locked: Option<(&'a Source, &'a Row)>,
    store: &'a PackageStore,
}

impl<'a> Libraries<'a> {
    fn new(
        registration: &Registration,
        source: Option<&'a Source>,
        store: &'a PackageStore,
    ) -> Result<Self, String> {
        let package = deployment::member_package(&registration.desired, &registration.name)?;
        let mut dependencies = package_manifest::direct_dependencies(package.dependencies)?;
        let member_selections = package.selections.is_some();
        let mut selections = package_manifest::selections(package.selections.unwrap_or_default())?;
        let mut locked = None;
        if let Some(source) = source {
            let version = Version::parse(&package.version).ok_or("invalid package version")?;
            let member = Id {
                name: package.name,
                major: version.major,
            };
            let row = source
                .lock
                .get(&member)
                .filter(|row| {
                    matches!(&row.kind, RowKind::Member {version: v, dir, ..}
                    if v == &version && dir == &source.package)
                })
                .ok_or_else(|| format!("captured hirsel.lock does not identify member {member}"))?;
            locked = Some((source, row));
        }
        let workspace = match source.map(Source::workspace).transpose()?.flatten() {
            Some(root) => {
                if member_selections {
                    return Err("member selections belong on the workspace".into());
                }
                selections = root.selections.unwrap_or_default();
                root.workspace
            }
            None => None,
        };
        let mut edges = BTreeMap::new();
        for (alias, binding) in &mut dependencies {
            let from = if matches!(binding, Dependency::Inherited) {
                if let Some(inherited) = workspace.as_ref().and_then(|w| w.dependencies.get(alias))
                {
                    *binding = inherited.clone();
                }
                ""
            } else {
                source.map_or("", |s| s.package.as_str())
            };
            let Dependency::Published(id, pin, location, _) = binding else {
                continue;
            };
            if let Some(SourceLocation::Archive(path)) = location {
                *path = hirsel_pkg::package_workspace::archive_path(Path::new(from), path)
                    .ok_or_else(|| format!("{id}: invalid archive path {path}"))?;
            }
            let edge = (*pin, location.as_ref());
            if edges
                .insert(id.clone(), edge)
                .is_some_and(|prior| prior != edge)
            {
                return Err(format!("conflicting bindings of {id}"));
            }
        }
        Ok(Self {
            dependencies,
            selections,
            locked,
            store,
        })
    }

    fn read(&self, alias: &str) -> Result<Content, super::Error> {
        let Some(Dependency::Published(id, pin, locator, _)) = self.dependencies.get(alias) else {
            return Err(format!("{alias:?} is not a direct Published dependency").into());
        };
        let mut effective = locator.as_ref();
        if let Some((selected, location)) = self.selections.get(id) {
            if selected != pin {
                return Err(format!("{id}: selected root differs from direct pin {pin}").into());
            }
            effective = location.as_ref().or(effective);
        }
        let locked_version = if let Some((source, member)) = self.locked {
            match source.lock.get(id).map(|row| &row.kind) {
                Some(RowKind::Published {
                    root,
                    version,
                    source: origin,
                    ..
                }) if root == pin && member.edges.contains(id) => {
                    if let LockSource::Git { url, rev, dir } = origin {
                        let git = SourceLocation::Git(GitSource {
                            url: url.clone(),
                            rev: rev.clone(),
                            dir: dir.clone(),
                            reference: None,
                        });
                        if !self.store.supplies(Some(&git), *pin)? {
                            return Err(format!("{id}: missing locked Git proof for {pin}").into());
                        }
                    }
                    Some(version)
                }
                _ => {
                    return Err(format!(
                        "captured hirsel.lock does not bind {alias:?} to {id} {pin}"
                    )
                    .into());
                }
            }
        } else {
            None
        };
        if !self.store.supplies(effective, *pin)? {
            return Err(format!("{id}: missing locator proof for {pin}").into());
        }
        let library = match self.store.read(*pin)? {
            Entry::Present(library) => library,
            Entry::Missing => return Err(format!("{id} {pin} missing from package store").into()),
            Entry::Damaged => return Err(format!("{id} {pin} damaged in package store").into()),
        };
        check_identity(id, *pin, &library.content.id)?;
        if locked_version.is_some_and(|version| version != &library.content.version) {
            return Err(format!("{id}: captured hirsel.lock version differs from {pin}").into());
        }
        Ok(library.content)
    }
}

impl AssetBundle {
    pub(super) fn capture(
        base_dir: &Path,
        declared: &[Asset],
        registration: &Registration,
        source: Option<&Source>,
        recipe: Option<&Recipe>,
        package_store: Option<&PackageStore>,
    ) -> Result<Self, Failure> {
        let mut roots: Vec<String> = declared
            .iter()
            .map(|asset| match asset {
                Asset::LocalAssets { to, .. } | Asset::LibraryAssets { to, .. } => to.clone(),
            })
            .collect();
        roots.sort();
        validate_bindings(&roots, recipe)?;
        let mut capture = Capture::default();
        let mut libraries = None;
        let mut snapshot = tempfile::tempfile().map_err(Failure::io)?;
        for entry in declared {
            match entry {
                Asset::LocalAssets { from, to, files } => {
                    if !plain_rel_path(from) {
                        return Err(Failure::input("assets", "invalid asset source"));
                    }
                    let mut root = open_directory(base_dir).map_err(Failure::io)?;
                    for name in from.split('/') {
                        root = open_dir(&root, name)?;
                    }
                    let mut reviewed = BTreeMap::new();
                    for file in files {
                        if !plain_rel_path(&file.path)
                            || reviewed
                                .insert(format!("{to}/{}", file.path), file)
                                .is_some()
                        {
                            return Err(Failure::input(
                                "assets",
                                "invalid or duplicate reviewed file",
                            ));
                        }
                    }
                    capture.walk_dir(&root, to, &mut reviewed, &mut snapshot)?;
                    if let Some((path, _)) = reviewed.first_key_value() {
                        return Err(Failure::input(
                            "assets",
                            format!("missing reviewed asset `{path}`"),
                        ));
                    }
                }
                Asset::LibraryAssets {
                    dependency,
                    files,
                    to,
                } => {
                    if libraries.is_none() {
                        libraries = Some(
                            Libraries::new(
                                registration,
                                source,
                                package_store.ok_or_else(|| {
                                    Failure::input(
                                        "assets",
                                        "library assets require a package store",
                                    )
                                })?,
                            )
                            .map_err(|e| Failure::input("assets", e))?,
                        );
                    }
                    let content = libraries
                        .as_ref()
                        .unwrap()
                        .read(dependency)
                        .map_err(|e| Failure::input("assets", e))?;
                    for file in files {
                        let bytes = content.assets.get(file).ok_or_else(|| {
                            Failure::input(
                                "assets",
                                format!("{dependency:?} does not ship asset {file:?}"),
                            )
                        })?;
                        capture.charge(bytes.len())?;
                        capture.add(
                            format!("{to}/{file}"),
                            Sha256::digest(bytes).into(),
                            bytes.len() as u64,
                            || Blob::Library(bytes.to_vec()),
                        )?;
                    }
                }
            }
        }
        capture.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Self {
            manifest: AssetManifest {
                roots,
                files: capture.files,
            },
            blobs: capture.blobs,
            snapshot,
        })
    }

    pub(crate) fn stream_to(
        &self,
        wanted: &[[u8; 32]],
        mut send: impl FnMut(Vec<u8>) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        let mut buf = vec![0u8; CHUNK];
        for digest in wanted {
            let blob = self.blobs.get(digest).ok_or_else(|| {
                Failure::damaged(format!(
                    "the host asked for an asset blob {} not present in this bundle",
                    hex::encode(digest)
                ))
            })?;
            match blob {
                Blob::Library(bytes) => {
                    for chunk in bytes.chunks(CHUNK) {
                        send(chunk.to_vec())?;
                    }
                }
                Blob::Local(offset, len) => {
                    let mut at = 0u64;
                    while at < *len {
                        let n = (*len - at).min(CHUNK as u64) as usize;
                        self.snapshot
                            .read_exact_at(&mut buf[..n], offset + at)
                            .map_err(Failure::io)?;
                        send(buf[..n].to_vec())?;
                        at += n as u64;
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Capture {
    files: Vec<AssetFile>,
    blobs: HashMap<[u8; 32], Blob>,
    paths: PathTree,
    total_bytes: u64,
}

impl Capture {
    fn charge(&mut self, n: usize) -> Result<(), Failure> {
        let amount = u128::from(self.total_bytes) + n as u128;
        if amount > u128::from(MAX_ASSET_BYTES) {
            return Err(Failure::budget(
                "assets",
                format!(
                    "asset bundle exceeds maximum size ({MAX_ASSET_BYTES} bytes). Stage fewer files or smaller files"
                ),
                None,
                amount,
                MAX_ASSET_BYTES,
                "bytes",
            ));
        }
        self.total_bytes = amount as u64;
        Ok(())
    }

    fn add(
        &mut self,
        path: String,
        digest: [u8; 32],
        len: u64,
        blob: impl FnOnce() -> Blob,
    ) -> Result<(), Failure> {
        if self.files.len() >= MAX_ASSET_FILES {
            return Err(Failure::budget(
                "assets",
                format!(
                    "asset bundle exceeds maximum file count ({MAX_ASSET_FILES}). Stage fewer files"
                ),
                None,
                self.files.len() as u128 + 1,
                MAX_ASSET_FILES as u64,
                "files",
            ));
        }
        self.paths
            .insert(&path)
            .map_err(|e| Failure::input("assets", e))?;
        if len > 0 {
            self.blobs.entry(digest).or_insert_with(blob);
        }
        self.files.push(AssetFile {
            path,
            digest: digest.to_vec(),
            len,
        });
        Ok(())
    }

    fn walk_dir(
        &mut self,
        root: &File,
        prefix: &str,
        reviewed: &mut BTreeMap<String, &ReviewedAsset>,
        snapshot: &mut File,
    ) -> Result<(), Failure> {
        let entries = Dir::read_from(root).map_err(|e| Failure::io(e.into()))?;
        for entry in entries {
            let entry = entry.map_err(|e| Failure::io(e.into()))?;
            let name = entry
                .file_name()
                .to_str()
                .map_err(|_| Failure::input("assets", "invalid asset path"))?;
            if matches!(name, "." | "..") {
                continue;
            }
            let rel = format!("{prefix}/{name}");
            if let Some(review) = reviewed.remove(&rel) {
                let item = walk(root, Path::new(name)).map_err(|e| {
                    Failure::input("assets", e.explain("asset directory", "a file"))
                })?;
                if item.path != Path::new(name) {
                    return Err(Failure::input("assets", "asset path alias"));
                }
                let (file, _) = item.reader().map_err(|e| {
                    Failure::input("assets", e.explain("asset directory", "a file"))
                })?;
                self.snapshot_file(file, review, rel, snapshot)?;
            } else {
                let dir = open_dir(root, name)
                    .map_err(|_| Failure::input("assets", format!("unexpected asset `{rel}`")))?;
                self.walk_dir(&dir, &rel, reviewed, snapshot)?;
            }
        }
        Ok(())
    }

    fn snapshot_file(
        &mut self,
        mut file: File,
        review: &ReviewedAsset,
        path: String,
        snapshot: &mut File,
    ) -> Result<(), Failure> {
        let len = file.metadata().map_err(Failure::io)?.len();
        let changed = || Failure::input("assets", format!("asset `{path}` differs from review"));
        if len != review.len {
            return Err(changed());
        }
        self.charge(len.try_into().map_err(|_| changed())?)?;
        let offset = snapshot.stream_position().map_err(Failure::io)?;
        let mut sha = Sha256::new();
        // Both identities and the upload snapshot consume the same chunks, even for cache hits.
        let digest = ContentHash::of_stream("hirsel.text.v1", len, |hash| {
            let mut buf = [0; 65536];
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    return Ok(());
                }
                hash.write_all(&buf[..n])?;
                sha.update(&buf[..n]);
                snapshot.write_all(&buf[..n])?;
            }
        })
        .map_err(Failure::io)?;
        if digest.to_string() != review.digest {
            return Err(changed());
        }
        self.add(path, sha.finalize().into(), len, || {
            Blob::Local(offset, len)
        })
    }
}

fn open_dir(parent: &File, name: &str) -> Result<File, Failure> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    openat(parent, name, flags, Mode::empty())
        .map(File::from)
        .map_err(|e| Failure::io(e.into()))
}

fn validate_bindings(roots: &[String], recipe: Option<&Recipe>) -> Result<(), Failure> {
    if roots.is_empty() || roots.windows(2).any(|p| p[0] >= p[1]) {
        return Err(Failure::input(
            "assets",
            "expected sorted unique asset roots",
        ));
    }
    for to in roots {
        if !plain_rel_path(to)
            || to
                .match_indices('/')
                .any(|(i, _)| roots.binary_search_by(|r| r.as_str().cmp(&to[..i])).is_ok())
        {
            return Err(Failure::input(
                "assets",
                format!("invalid or overlapping asset root `{to}`"),
            ));
        }
        if let Some(recipe) = recipe
            && !recipe.launch.grants.iter().any(|grant| {
                grant.kind == hirsel_core_ids::launch::GrantKind::Dir
                    && grant
                        .values
                        .iter()
                        .any(|slot| hirsel_core_ids::launch::read_only_dir_path(slot) == Some(to))
            })
        {
            return Err(Failure::input(
                "assets",
                format!("attested recipe requires ReadOnlyDir({to:?})"),
            ));
        }
    }
    Ok(())
}

pub(super) fn validate_saved(
    manifest: &AssetManifest,
    recipe: Option<&Recipe>,
) -> Result<(), Failure> {
    validate_bindings(&manifest.roots, recipe)?;
    let mut previous = None;
    let mut lengths = BTreeMap::new();
    let mut remaining = MAX_ASSET_BYTES;
    let mut paths = PathTree::default();
    if manifest.files.len() > MAX_ASSET_FILES {
        return Err(Failure::input("receipt", "too many saved asset files"));
    }
    for file in &manifest.files {
        let path = file.path.as_str();
        if previous.is_some_and(|p| p >= path)
            || !plain_rel_path(path)
            || !path.match_indices('/').any(|(i, _)| {
                manifest
                    .roots
                    .binary_search_by(|r| r.as_str().cmp(&path[..i]))
                    .is_ok()
            })
            || file.digest.len() != 32
            || file.len > remaining
            || file.len == 0 && file.digest.as_slice() != Sha256::digest([]).as_slice()
            || lengths
                .insert(&file.digest, file.len)
                .is_some_and(|n| n != file.len)
        {
            return Err(Failure::input(
                "receipt",
                format!("invalid saved asset `{path}`"),
            ));
        }
        paths
            .insert(path)
            .map_err(|why| Failure::input("receipt", why))?;
        remaining -= file.len;
        previous = Some(path);
    }
    Ok(())
}
