use hirsel_core_driver::AssemblyRecord;
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::sha256::Sha256Writer;
use hirsel_durable_publish::{durable_publish, sync_dir};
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
                .and_then(|s| hirsel_core_driver::native::recipe_build::parse_root(s).ok())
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
                .and_then(|s| hirsel_core_driver::native::recipe_build::parse_root(s).ok())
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
        let description = hirsel_sdk::Describe::read(bytes)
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

    pub fn read_module_description(module: &Path, n_place: u64) -> Option<hirsel_sdk::Describe> {
        let abs = std::path::absolute(module).ok()?;
        let module_dir = abs
            .parent()
            .filter(|dir| dir.ends_with("objects/modules"))?;
        let objects = Self::read_only(module_dir.parent()?).ok()?;
        let assembly =
            hirsel_core_driver::native::recipe_build::parse_root(abs.file_name()?.to_str()?)
                .ok()?;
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
        let description = hirsel_sdk::Describe::read(&bytes).ok()?;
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
                    && let Ok(hash) = hirsel_core_driver::native::recipe_build::parse_root(name)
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

#[cfg(test)]
thread_local! {
    static WRITE_RECORD_SYNC_DIR_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    #[cfg(test)]
    WRITE_RECORD_SYNC_DIR_CALLS.with(|calls| calls.set(calls.get() + 1));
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
    #[cfg(test)]
    WRITE_RECORD_SYNC_DIR_CALLS.with(|calls| calls.set(calls.get() + 1));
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
    #[cfg(test)]
    WRITE_RECORD_SYNC_DIR_CALLS.with(|calls| calls.set(calls.get() + 1));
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

#[cfg(test)]
pub(super) fn take_write_record_sync_dir_calls() -> usize {
    WRITE_RECORD_SYNC_DIR_CALLS.with(|calls| calls.replace(0))
}

#[cfg(test)]
pub(super) fn encode_test_describe(digest: [u8; 32], n_place: u64) -> Vec<u8> {
    let mut out = Vec::new();
    let push_u32 = |buf: &mut Vec<u8>, v: u32| buf.extend_from_slice(&v.to_le_bytes());
    let push_u64 = |buf: &mut Vec<u8>, v: u64| buf.extend_from_slice(&v.to_le_bytes());
    let push_bytes = |buf: &mut Vec<u8>, b: &[u8]| {
        push_u32(buf, b.len() as u32);
        buf.extend_from_slice(b);
    };
    push_u32(&mut out, u32::MAX);
    push_u32(&mut out, hirsel_core_ids::launch::DESCRIBE_VERSION);
    push_bytes(&mut out, &digest);
    push_bytes(&mut out, b"x86_64-unknown-linux-gnu");
    push_u64(&mut out, n_place);
    push_bytes(&mut out, &[0u8; 32]);
    for _ in 0..6 {
        push_u32(&mut out, 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn immutable_write_record_skips_redundant_sync_dir_and_recovers_tamper() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record");
        let payload = b"immutable-record-payload";

        let _ = take_write_record_sync_dir_calls();
        write_record(&path, payload, 0o400, true).unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            1,
            "initial write must durably publish and sync parent dir"
        );
        let first_ino = fs::metadata(&path).unwrap().ino();

        write_record(&path, payload, 0o400, true).unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            0,
            "already-matching immutable record must not call sync_dir"
        );
        assert_eq!(
            fs::metadata(&path).unwrap().ino(),
            first_ino,
            "already-matching immutable record must not rewrite the file"
        );

        fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, b"tampered-record-payload!").unwrap();
        write_record(&path, payload, 0o400, true).unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            1,
            "tampered record replacement must durably publish and sync parent dir"
        );
        assert_eq!(fs::read(&path).unwrap(), payload);
        assert_ne!(
            fs::metadata(&path).unwrap().ino(),
            first_ino,
            "tampered record must be replaced atomically"
        );
    }

    #[test]
    fn put_description_skips_redundant_sync_dir_and_refuses_invalid_binding() {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::open(dir.path()).unwrap();
        let recipe = hirsel_core_ir::release_recipe::ObjectRef {
            hash: ContentHash([0x11; 32]),
            len: 0,
        };
        let mod_bytes = b"packed-module-bytes";
        let record =
            AssemblyRecord::new_packed(recipe, ContentHash([0x22; 32]), 1 << 20, mod_bytes);
        records
            .put_assembly(&record, AssembledArtifact::Packed(mod_bytes))
            .unwrap();

        let describe = encode_test_describe(record.digest.0, 1 << 16);
        let _ = take_write_record_sync_dir_calls();
        records.put_description(&record, &describe).unwrap();

        let _ = take_write_record_sync_dir_calls();
        records.put_description(&record, &describe).unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            0,
            "repeat put_description must not call sync_dir"
        );

        let mut wrong_digest = record.digest.0;
        wrong_digest[0] ^= 1;
        let bad = encode_test_describe(wrong_digest, 1 << 16);
        let err = records.put_description(&record, &bad).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn open_module_named_checks_header_and_table_and_open_module_catches_payload_tamper() {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::open(dir.path()).unwrap();
        let recipe = hirsel_core_ir::release_recipe::ObjectRef {
            hash: ContentHash([0x33; 32]),
            len: 0,
        };
        let mod_bytes = hirsel_mod::Image {
            header: hirsel_mod::Header {
                target: hirsel_core_layout::Target::X86_64Linux,
                backend: hirsel_mod::Backend::Cranelift,
                policy: 0,
                abi: hirsel_mod::abi(),
                compiler: ContentHash([0x44; 32]),
                coreir: recipe.hash,
                text_align: 64,
                data_align: 64,
                density: hirsel_mod::Density::Packed,
            },
            text: vec![0x90; 64],
            data: vec![0; 8],
            imports: Vec::new(),
            text_fixups: Vec::new(),
            data_fixups: Vec::new(),
            entries: Vec::new(),
            spans: Vec::new(),
            cfi: Vec::new(),
            sites: Vec::new(),
            names: Vec::new(),
        }
        .encode();
        let record =
            AssemblyRecord::new_packed(recipe, ContentHash([0x55; 32]), 1 << 20, &mod_bytes);
        records
            .put_assembly(&record, AssembledArtifact::Packed(&mod_bytes))
            .unwrap();

        let path = records
            .open_module_named(record.identity, record.digest)
            .unwrap();
        assert_eq!(path, records.module_path(record.identity));

        let mut wrong = record.digest;
        wrong.0[0] ^= 1;
        assert_eq!(
            records
                .open_module_named(record.identity, wrong)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );

        fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, &mod_bytes[..mod_bytes.len() - 1]).unwrap();
        assert_eq!(
            records
                .open_module_named(record.identity, record.digest)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );

        let mut payload_tampered = mod_bytes.clone();
        *payload_tampered.last_mut().unwrap() ^= 0x01;
        fs::write(&path, &payload_tampered).unwrap();
        assert_eq!(
            records
                .open_module(record.identity, record.digest)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn executable_file_publish_skips_matching_replaces_tampered_and_refuses_corrupt_stage() {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::open(dir.path()).unwrap();
        let staging = tempfile::tempdir().unwrap();
        let staged = staging.path().join("image");
        let payload = vec![0x5au8; 256 * 1024 + 13];
        fs::write(&staged, &payload).unwrap();
        let recipe = hirsel_core_ir::release_recipe::ObjectRef {
            hash: ContentHash([0x66; 32]),
            len: 0,
        };
        let mut hasher = Sha256Writer::default();
        hasher.write_all(&payload).unwrap();
        let digest = ContentHash(hasher.finish());
        let record = AssemblyRecord::with_digest(
            recipe,
            ContentHash([0x77; 32]),
            ContentHash([0x88; 32]),
            1 << 20,
            digest,
            false,
        );

        let _ = take_write_record_sync_dir_calls();
        records
            .put_assembly(&record, AssembledArtifact::ExecutableFile(&staged))
            .unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            2,
            "initial executable + assembly publish must sync both files"
        );
        let target = records.image_path(record.digest);
        assert_eq!(fs::read(&target).unwrap(), payload);
        assert_eq!(fs::metadata(&target).unwrap().mode() & 0o777, 0o500);
        let first_ino = fs::metadata(&target).unwrap().ino();

        // Repeat publish with matching staged file skips durable rewrite.
        records
            .put_assembly(&record, AssembledArtifact::ExecutableFile(&staged))
            .unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            0,
            "already-matching immutable executable and assembly must skip sync_dir"
        );
        assert_eq!(fs::metadata(&target).unwrap().ino(), first_ino);

        // Tampered target on disk is detected by digest and replaced atomically.
        fs::set_permissions(&target, Permissions::from_mode(0o600)).unwrap();
        let mut tampered = payload.clone();
        tampered[4096] ^= 0xff;
        fs::write(&target, &tampered).unwrap();
        records
            .put_assembly(&record, AssembledArtifact::ExecutableFile(&staged))
            .unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            1,
            "tampered executable must be replaced while matching assembly skips sync_dir"
        );
        assert_eq!(fs::read(&target).unwrap(), payload);
        assert_ne!(fs::metadata(&target).unwrap().ino(), first_ino);

        // Tampered staged file must be refused before publishing a bad image.
        let bad_staged = staging.path().join("bad-image");
        fs::write(&bad_staged, &tampered).unwrap();
        fs::remove_file(&target).unwrap();
        let err = records
            .put_assembly(&record, AssembledArtifact::ExecutableFile(&bad_staged))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(
            !target.exists(),
            "corrupt staged executable must never be published"
        );
    }

    #[test]
    fn packed_file_publish_skips_matching_replaces_tampered_and_refuses_corrupt_source() {
        let dir = tempfile::tempdir().unwrap();
        let records = Records::open(dir.path()).unwrap();
        let payload = vec![0x6bu8; 256 * 1024 + 19];
        let mut sealed = hirsel_host_tools::SealedFile::new(c"hirsel-packed-file-test").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(sealed.path().unwrap())
            .unwrap()
            .write_all(&payload)
            .unwrap();
        sealed.seal().unwrap();
        let source = File::open(sealed.path().unwrap()).unwrap();
        let recipe = hirsel_core_ir::release_recipe::ObjectRef {
            hash: ContentHash([0x91; 32]),
            len: 0,
        };
        let mut hasher = Sha256Writer::default();
        hasher.write_all(&payload).unwrap();
        let sha256 = ContentHash(hasher.finish());
        let record = AssemblyRecord::new_packed(recipe, ContentHash([0x92; 32]), 1 << 20, &payload);
        let len = payload.len() as u64;

        let _ = take_write_record_sync_dir_calls();
        records
            .put_assembly(&record, AssembledArtifact::PackedFile(&source, sha256, len))
            .unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            2,
            "initial packed module + assembly publish must sync both files"
        );
        let target = records.module_path(record.identity);
        assert_eq!(fs::read(&target).unwrap(), payload);
        assert_eq!(fs::metadata(&target).unwrap().mode() & 0o777, 0o400);
        let first_ino = fs::metadata(&target).unwrap().ino();

        records
            .put_assembly(&record, AssembledArtifact::PackedFile(&source, sha256, len))
            .unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            0,
            "already-matching immutable packed module and assembly must skip sync_dir"
        );
        assert_eq!(fs::metadata(&target).unwrap().ino(), first_ino);

        fs::set_permissions(&target, Permissions::from_mode(0o600)).unwrap();
        let mut tampered = payload.clone();
        tampered[4096] ^= 0xff;
        fs::write(&target, &tampered).unwrap();
        records
            .put_assembly(&record, AssembledArtifact::PackedFile(&source, sha256, len))
            .unwrap();
        assert_eq!(
            take_write_record_sync_dir_calls(),
            1,
            "tampered packed module must be replaced while matching assembly skips sync_dir"
        );
        assert_eq!(fs::read(&target).unwrap(), payload);
        assert_ne!(fs::metadata(&target).unwrap().ino(), first_ino);

        fs::remove_file(&target).unwrap();
        let mut wrong_sha = sha256;
        wrong_sha.0[0] ^= 1;
        let err = records
            .put_assembly(
                &record,
                AssembledArtifact::PackedFile(&source, wrong_sha, len),
            )
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(
            !target.exists(),
            "corrupt packed module must never be published"
        );

        let truncated = records
            .put_assembly(
                &record,
                AssembledArtifact::PackedFile(&source, sha256, len + 1),
            )
            .unwrap_err();
        assert_eq!(truncated.kind(), io::ErrorKind::InvalidData);
        let overgrown = records
            .put_assembly(
                &record,
                AssembledArtifact::PackedFile(&source, sha256, len - 1),
            )
            .unwrap_err();
        assert_eq!(overgrown.kind(), io::ErrorKind::InvalidData);
        assert!(!target.exists());
    }
}
