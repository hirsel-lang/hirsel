use crate::package_content::{CONTENT_LIMIT, Content, Id, Library, Root};
use crate::package_files::open_directory;
use bytes::BytesMut;
use rustix::fs::{Mode, OFlags, mkdirat, openat};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct PackageStore {
    path: PathBuf,
}

pub enum Entry {
    Present(Library),
    Missing,
    Damaged,
}

impl PackageStore {
    pub fn new(path: Option<PathBuf>) -> Result<Self, &'static str> {
        let path = match path {
            Some(path) => path,
            None => hirsel_config_schema::user_config::CacheDir::Packages
                .path()
                .map_err(|err| match err.kind() {
                    io::ErrorKind::InvalidInput => {
                        "package store needs an absolute HIRSEL_CACHE_DIR, XDG_CACHE_HOME or HOME, or pass --package-store DIR"
                    }
                    _ => "HIRSEL_CACHE_DIR must be absolute",
                })?,
        };
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn read(&self, root: Root) -> io::Result<Entry> {
        let directory = match open_directory(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Entry::Missing),
            Err(error) => return Err(error),
        };
        let path = entry_path(root);
        let file = match open_shard(&directory, path.parent().unwrap())
            .and_then(|shard| open_entry(&shard, path.file_name().unwrap()))
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Entry::Missing),
            Err(error) if matches!(error.raw_os_error(), Some(libc::EMFILE | libc::ENFILE)) => {
                return Err(error);
            }
            Err(_) => return Ok(Entry::Damaged),
        };
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.len() > CONTENT_LIMIT as u64 {
            return Ok(Entry::Damaged);
        }
        let length = metadata.len() as usize;
        let mut buffer = BytesMut::with_capacity(length + 1);
        hirsel_host_tools::prefault_capture(&mut buffer.spare_capacity_mut()[..length + 1]);
        capture(file, length, root, buffer)
    }

    pub fn install_entry(&self, root: Root, encoded: &[u8]) -> io::Result<bool> {
        fs::create_dir_all(&self.path)?;
        let directory = open_directory(&self.path)?;
        let path = entry_path(root);
        let shard = path.parent().unwrap();
        match mkdirat(&directory, shard, Mode::from_raw_mode(0o777)) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(error) => return Err(error.into()),
        }
        let shard = open_shard(&directory, shard)?;
        let name = path.file_name().unwrap();
        if let Ok(mut file) = open_entry(&shard, name)
            && file.metadata()?.is_file()
        {
            let mut buffer = [0; 16384];
            if file.metadata()?.len() == encoded.len() as u64
                && encoded.chunks(buffer.len()).all(|chunk| {
                    let bytes = &mut buffer[..chunk.len()];
                    file.read_exact(bytes).is_ok() && bytes == chunk
                })
            {
                return Ok(false);
            }
        }
        let path = hirsel_host_tools::fd_path(&shard)?.join(name);
        crate::fs::atomic_write(&path, encoded)?;
        directory.sync_all()?;
        Ok(true)
    }

    pub fn record(&self, spelling: &str, root: Root) -> io::Result<()> {
        if !spelling.starts_with("git:") {
            return Ok(());
        }
        let path = self.path.join(commit_path(spelling));
        fs::create_dir_all(path.parent().unwrap())?;
        Ok(crate::fs::atomic_write(&path, &root.0)?)
    }

    pub fn admit_pin(&self, host: &PackageStore, root: Root, source: &str) -> io::Result<bool> {
        let Entry::Present(library) = host.read(root)? else {
            return Ok(false);
        };
        if source.starts_with("git:") {
            match fs::read(host.path.join(commit_path(source))) {
                Ok(record) if record == root.0 => self.record(source, root)?,
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        self.install_entry(root, &library.encoded)?;
        Ok(true)
    }
}

#[derive(Debug)]
pub struct UnsatisfiedMinimum {
    pub subject: Option<(Id, crate::package_manifest::name::Version)>,
    pub required: hirsel_core_ids::hirsel_version::Core,
    pub running: &'static hirsel_core_ids::hirsel_version::HirselVersion,
}

impl std::fmt::Display for UnsatisfiedMinimum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "requires Hirsel {} or later; this is Hirsel {}",
            self.required, self.running
        )
    }
}

impl std::error::Error for UnsatisfiedMinimum {}

#[derive(Debug)]
pub struct UnsupportedEncoding {
    pub encoding: u64,
}

impl std::fmt::Display for UnsupportedEncoding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "uses unknown encoding {}; this Hirsel reads package encodings {} and {}",
            self.encoding,
            crate::package_content::CONTENT_VERSION,
            crate::package_content::EXTENDED_CONTENT_VERSION
        )
    }
}

impl std::error::Error for UnsupportedEncoding {}

fn capture(file: File, length: usize, root: Root, mut buffer: BytesMut) -> io::Result<Entry> {
    let needed = length + 1;
    let spare = &mut buffer.spare_capacity_mut()[..needed];
    let mut read = 0;
    while read < needed {
        match rustix::io::read(&file, &mut spare[read..]) {
            Ok(([], _)) => break,
            Ok((filled, _)) => read += filled.len(),
            Err(rustix::io::Errno::INTR) => continue,
            Err(_) => return Ok(Entry::Damaged),
        }
    }
    if read != length {
        return Ok(Entry::Damaged);
    }
    // SAFETY: read initialized exactly the first length bytes, leaving the EOF probe.
    unsafe { buffer.set_len(length) };
    let encoded = buffer.freeze();
    if Root::of(&encoded) != root {
        return Ok(Entry::Damaged);
    }
    let running = crate::installed::running_version()?;
    match Content::decode_for(&encoded, false, running) {
        Ok(content) => Ok(Entry::Present(Library { content, encoded })),
        Err(_) => {
            if let Some(required) = Content::unsatisfied_minimum(&encoded, running) {
                Err(io::Error::other(UnsatisfiedMinimum {
                    subject: Content::minimum_subject(&encoded),
                    required,
                    running,
                }))
            } else if let Some(encoding) = Content::unsupported_encoding(&encoded, running) {
                Err(io::Error::other(UnsupportedEncoding { encoding }))
            } else {
                Ok(Entry::Damaged)
            }
        }
    }
}

fn open_shard(directory: &File, name: &Path) -> io::Result<File> {
    Ok(openat(
        directory,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )?
    .into())
}

fn open_entry(shard: &File, name: &std::ffi::OsStr) -> io::Result<File> {
    Ok(openat(
        shard,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?
    .into())
}

fn entry_path(root: Root) -> PathBuf {
    let hex = hirsel_core_ids::hex::encode(&root.0);
    Path::new(&hex[..2]).join(&hex[2..])
}

fn commit_path(spelling: &str) -> PathBuf {
    let digest = crate::package_content::archive_digest(spelling.as_bytes());
    Path::new("git").join(hirsel_core_ids::hex::encode(&digest))
}
