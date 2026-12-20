use hirsel_code_admission::AssemblyRecord;
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::sha256::Sha256Writer;
use hirsel_host_tools::{durable_publish, sync_dir};
use std::collections::BTreeSet;
use std::fs::{self, File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub enum AssembledArtifact<'a> {
    Executable(&'a [u8]),
    ExecutableFile(&'a Path),
    Packed(&'a [u8]),
    PackedFile(&'a File, ContentHash, u64),
}

pub struct Records {
    root: PathBuf,
    _owner: Option<File>,
}

impl Records {
    pub fn open(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let owner = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join("LOCK"))?;
        owner.try_lock()?;
        for name in [
            "images",
            "assemblies",
            "modules",
            "descriptions",
            "preparations",
        ] {
            let dir = root.join(name);
            fs::create_dir_all(&dir)?;
            sync_dir(&dir)?;
        }
        sync_dir(&root)?;
        Ok(Self {
            root,
            _owner: Some(owner),
        })
    }

    pub fn read_only(root: &Path) -> io::Result<Self> {
        Ok(Self {
            root: root.canonicalize()?,
            _owner: None,
        })
    }

    pub fn put_assembly(
        &self,
        record: &AssemblyRecord,
        artifact: AssembledArtifact<'_>,
    ) -> io::Result<()> {
        match artifact {
            AssembledArtifact::Executable(bytes) => {
                debug_assert!(!record.packed);
                write_record(&self.image_path(record.digest), bytes, 0o500, true)?;
            }
            AssembledArtifact::ExecutableFile(source) => {
                debug_assert!(!record.packed);
                write_record_file(
                    &self.image_path(record.digest),
                    source,
                    record.digest,
                    0o500,
                )?;
            }
            AssembledArtifact::Packed(module) => {
                debug_assert!(record.packed);
                write_record(&self.module_path(record.identity), module, 0o400, true)?;
            }
            AssembledArtifact::PackedFile(source, sha256, len) => {
                debug_assert!(record.packed);
                write_record_packed_file(
                    &self.module_path(record.identity),
                    source,
                    sha256,
                    len,
                    0o400,
                )?;
            }
        }
        let payload = record.encode();
        write_record(
            &self.key("assemblies", record.identity),
            &payload,
            0o400,
            true,
        )
    }

    pub(crate) fn find_cached(
        &self,
        recipe: ContentHash,
        toolchain: ContentHash,
        link_closure: ContentHash,
        recording: bool,
        packed: bool,
    ) -> io::Result<Option<AssemblyRecord>> {
        let dir = self.root.join("assemblies");
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut found: Option<AssemblyRecord> = None;
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            if name.as_encoded_bytes().starts_with(b".tmp") {
                continue;
            }
            let Some(key) = name
                .to_str()
                .and_then(|s| hirsel_code_admission::parse_root(s).ok())
            else {
                continue;
            };
            let record = match self.assembly(key) {
                Ok(record) => record,
                Err(error) if packed => return Err(error),
                Err(_) => continue,
            };
            if record.recipe != recipe
                || record.toolchain != toolchain
                || record.link_closure != link_closure
                || record.recording != recording
                || record.packed != packed
            {
                continue;
            }
            if packed {
                if found
                    .as_ref()
                    .is_some_and(|prior| prior.digest != record.digest)
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "conflicting packed assembly",
                    ));
                }
                found = Some(record);
            } else if self.open_image(record.digest).is_ok() {
                return Ok(Some(record));
            }
        }
        Ok(found)
    }

    pub(crate) fn cached_packed(
        &self,
        recipe: ContentHash,
        toolchain: ContentHash,
        limit: u64,
    ) -> io::Result<Option<(AssemblyRecord, File, crate::checked_file::ReadBytes)>> {
        let Some(record) =
            self.find_cached(recipe, toolchain, ContentHash::default(), false, true)?
        else {
            return Ok(None);
        };
        let file = File::open(self.module_path(record.identity))?;
        let len = file.metadata()?.len();
        if len > limit {
            return Err(io::Error::from_raw_os_error(libc::EFBIG));
        }
        let bytes = crate::checked_file::ReadBytes::open(&file, len)?;
        if hirsel_mod::digest(&bytes.bytes) != record.digest {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "module digest"));
        }
        Ok(Some((record, file, bytes)))
    }

    pub fn assembly(&self, identity: ContentHash) -> io::Result<AssemblyRecord> {
        read_assembly(&self.key("assemblies", identity), identity)
    }

    pub(crate) fn for_image(&self, digest: ContentHash) -> io::Result<AssemblyRecord> {
        let mut found = None;
        for entry in fs::read_dir(self.root.join("assemblies"))? {
            let name = entry?.file_name();
            let Some(key) = name
                .to_str()
                .and_then(|s| hirsel_code_admission::parse_root(s).ok())
            else {
                continue;
            };
            let record = self.assembly(key)?;
            if record.digest == digest && found.replace(record).is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "ambiguous retained image, select an assembly",
                ));
            }
        }
        found.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no retained assembly for restored release",
            )
        })
    }
    pub fn image_path(&self, digest: ContentHash) -> PathBuf {
        self.key("images", digest)
    }

    pub fn module_path(&self, assembly: ContentHash) -> PathBuf {
        self.key("modules", assembly)
    }

    pub(super) fn preparation(
        &self,
        assembly: ContentHash,
        binding: ContentHash,
        member_limit: usize,
    ) -> io::Result<Option<(ContentHash, Vec<[u8; 32]>)>> {
        use std::os::unix::fs::OpenOptionsExt;
        let path = self.key("preparations", assembly);
        let file = match File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
        {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            other => other?,
        };
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "corrupt Describe preparation");
        let meta = file.metadata()?;
        let limit = (member_limit as u64).saturating_add(3).saturating_mul(32);
        if !meta.is_file() || meta.len() > limit {
            return Err(invalid());
        }
        let mut bytes = Vec::new();
        file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
        let (words, tail) = bytes.as_chunks::<32>();
        let [checksum, key, result, members @ ..] = words else {
            return Err(invalid());
        };
        if !tail.is_empty()
            || members.is_empty()
            || members.len() > member_limit
            || *checksum != preparation_hash(assembly, &bytes[32..]).0
        {
            return Err(invalid());
        }
        Ok((*key == binding.0).then(|| (ContentHash(*result), members.to_vec())))
    }

    pub(super) fn put_preparation(
        &self,
        assembly: ContentHash,
        binding: ContentHash,
        result: ContentHash,
        members: &[[u8; 32]],
    ) -> io::Result<()> {
        let mut bytes = vec![0; 32];
        bytes.extend_from_slice(&binding.0);
        bytes.extend_from_slice(&result.0);
        bytes.extend_from_slice(members.as_flattened());
        let hash = preparation_hash(assembly, &bytes[32..]);
        bytes[..32].copy_from_slice(&hash.0);
        write_record(&self.key("preparations", assembly), &bytes, 0o400, false)
    }

    pub(crate) fn put_description(&self, record: &AssemblyRecord, bytes: &[u8]) -> io::Result<()> {
        let description = crate::launcher::place_description::Describe::read(bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        if !record.packed
            || description.digest != record.digest.0
            || bytes.len() as u64 > description.n_place
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Packed Describe binding",
            ));
        }
        write_record(
            &self.key("descriptions", record.identity),
            bytes,
            0o400,
            true,
        )
    }

    pub fn read_module_description(
        module: &Path,
        n_place: u64,
    ) -> Option<crate::launcher::place_description::Describe> {
        let abs = std::path::absolute(module).ok()?;
        let module_dir = abs
            .parent()
            .filter(|dir| dir.ends_with("objects/modules"))?;
        let objects = Self::read_only(module_dir.parent()?).ok()?;
        let assembly = hirsel_code_admission::parse_root(abs.file_name()?.to_str()?).ok()?;
        let record = objects.assembly(assembly).ok()?;
        if !record.packed {
            return None;
        }
        let mut bytes = Vec::new();
        File::open(objects.key("descriptions", assembly))
            .ok()?
            .take(n_place.saturating_add(1))
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > n_place {
            return None;
        }
        let description = crate::launcher::place_description::Describe::read(&bytes).ok()?;
        if description.n_place != n_place || description.digest != record.digest.0 {
            return None;
        }
        let module = fs::read(&abs).ok()?;
        (hirsel_mod::digest(&module) == record.digest).then_some(description)
    }

    pub(crate) fn open_module(
        &self,
        assembly: ContentHash,
        digest: ContentHash,
    ) -> io::Result<PathBuf> {
        let path = self.module_path(assembly);
        let file = File::open(&path)?;
        let bytes = crate::checked_file::ReadBytes::open(&file, file.metadata()?.len())?;
        if hirsel_mod::digest(&bytes.bytes) != digest {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "module digest"));
        }
        Ok(path)
    }

    pub(crate) fn open_module_named(
        &self,
        assembly: ContentHash,
        digest: ContentHash,
    ) -> io::Result<PathBuf> {
        let path = self.module_path(assembly);
        let file = File::open(&path)?;
        let (_, actual) = hirsel_mod::named(&file)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "module digest"))?;
        if actual != digest {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "module digest"));
        }
        Ok(path)
    }

    pub(crate) fn open_image(&self, digest: ContentHash) -> io::Result<File> {
        let mut file = File::open(self.image_path(digest))?;
        let mut hash = Sha256Writer::default();
        io::copy(&mut file, &mut hash)?;
        if hash.finish() != digest.0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "image digest"));
        }
        Ok(file)
    }

    pub fn collect(
        &self,
        assemblies: &BTreeSet<ContentHash>,
        images: &BTreeSet<ContentHash>,
        checkpoint: &mut dyn FnMut(),
    ) -> io::Result<u64> {
        let mut removed = 0;
        for (name, keep) in [
            ("assemblies", assemblies),
            ("modules", assemblies),
            ("descriptions", assemblies),
            ("preparations", assemblies),
            ("images", images),
        ] {
            let dir = self.root.join(name);
            for row in fs::read_dir(&dir)? {
                checkpoint();
                let row = row?;
                if row.file_name().as_encoded_bytes().starts_with(b".tmp") {
                    fs::remove_file(row.path())?;
                    continue;
                }
                if let Some(name) = row.file_name().to_str()
                    && let Ok(hash) = hirsel_code_admission::parse_root(name)
                    && !keep.contains(&hash)
                {
                    fs::remove_file(row.path())?;
                    removed += 1;
                }
            }
            sync_dir(&dir)?;
        }
        Ok(removed)
    }

    fn key(&self, directory: &str, hash: ContentHash) -> PathBuf {
        self.root.join(directory).join(hash.to_string())
    }
}

fn preparation_hash(assembly: ContentHash, payload: &[u8]) -> ContentHash {
    ContentHash::of_parts("hirsel.describe-preparation.v1", [&assembly.0[..], payload])
}

pub(crate) fn read_assembly(path: &Path, identity: ContentHash) -> io::Result<AssemblyRecord> {
    let mut bytes = Vec::with_capacity(AssemblyRecord::LEN + 1);
    File::open(path)?
        .take(AssemblyRecord::LEN as u64 + 1)
        .read_to_end(&mut bytes)?;
    let bytes = <&[u8; AssemblyRecord::LEN]>::try_from(bytes.as_slice())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "assembly record length"))?;
    AssemblyRecord::decode(identity, bytes)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "assembly record key or mode"))
}

fn write_record(path: &Path, bytes: &[u8], mode: u32, immutable: bool) -> io::Result<()> {
    let parent = path.parent().unwrap();
    if immutable && record_matches(path, bytes)? {
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file()
        .set_permissions(Permissions::from_mode(mode))?;
    let (_, staged) = file.into_parts();
    durable_publish(&staged, path)?;
    staged.keep()?;
    Ok(())
}

/// Publish an already-staged executable file without reading the full image
/// into launcher heap memory. Verifies an already-present target by SHA-256
/// digest before skipping, and otherwise reflinks or streams-copies the staged
/// file while verifying its digest matches `expected` before durable publish.
fn write_record_file(
    path: &Path,
    source: &Path,
    expected: ContentHash,
    mode: u32,
) -> io::Result<()> {
    let parent = path.parent().unwrap();
    let mut src = File::open(source)?;
    let expected_len = src.metadata()?.len();
    if record_file_matches(path, expected, expected_len)? {
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    if hirsel_host_tools::reflink(file.as_file(), &src) {
        let mut hash = Sha256Writer::default();
        io::copy(&mut src, &mut hash)?;
        if hash.finish() != expected.0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "staged image digest",
            ));
        }
    } else {
        let mut hash = Sha256Writer::default();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.write_all(&buf[..n])?;
            file.write_all(&buf[..n])?;
        }
        if hash.finish() != expected.0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "staged image digest",
            ));
        }
    }
    file.as_file()
        .set_permissions(Permissions::from_mode(mode))?;
    let (_, staged) = file.into_parts();
    durable_publish(&staged, path)?;
    staged.keep()?;
    Ok(())
}

fn write_record_packed_file(
    path: &Path,
    source: &File,
    expected_sha256: ContentHash,
    expected_len: u64,
    mode: u32,
) -> io::Result<()> {
    let parent = path.parent().unwrap();
    if record_file_matches(path, expected_sha256, expected_len)? {
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    let mut hash = Sha256Writer::default();
    let mut buf = vec![0u8; 64 * 1024];
    let mut offset = 0u64;
    while offset < expected_len {
        let want = ((expected_len - offset) as usize).min(buf.len());
        let n = source.read_at(&mut buf[..want], offset)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "packed module truncated during publish",
            ));
        }
        hash.write_all(&buf[..n])?;
        file.write_all(&buf[..n])?;
        offset += n as u64;
    }
    if source.read_at(&mut buf[..1], offset)? != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "packed module length changed during publish",
        ));
    }
    if hash.finish() != expected_sha256.0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "packed module content digest mismatch",
        ));
    }
    file.as_file()
        .set_permissions(Permissions::from_mode(mode))?;
    let (_, staged) = file.into_parts();
    durable_publish(&staged, path)?;
    staged.keep()?;
    Ok(())
}

fn record_file_matches(path: &Path, expected: ContentHash, expected_len: u64) -> io::Result<bool> {
    let mut existing = match File::open(path) {
        Ok(existing) => existing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if existing.metadata()?.len() != expected_len {
        return Ok(false);
    }
    let mut hash = Sha256Writer::default();
    io::copy(&mut existing, &mut hash)?;
    Ok(hash.finish() == expected.0)
}

fn record_matches(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    let mut existing = match File::open(path) {
        Ok(existing) => existing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if existing.metadata()?.len() != bytes.len() as u64 {
        return Ok(false);
    }
    let mut buffer = [0; 8192];
    for wanted in bytes.chunks(buffer.len()) {
        let chunk = &mut buffer[..wanted.len()];
        existing.read_exact(chunk)?;
        if chunk != wanted {
            return Ok(false);
        }
    }
    Ok(existing.read(&mut buffer[..1])? == 0)
}
