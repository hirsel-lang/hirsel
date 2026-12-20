//! Immutable code objects, named by kind and SHA-256.
//! Published atomically and synced under each kind directory.

use hirsel_core_ids::ContentHash;
use hirsel_core_ir::release_recipe::ObjectRef;
use hirsel_durable_publish::{durable_publish_new, sync_dir};
use std::{
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

fn hex_cstr(hash: ContentHash) -> [u8; 65] {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut buf = [0u8; 65];
    for (i, &byte) in hash.0.iter().enumerate() {
        buf[2 * i] = HEX[(byte >> 4) as usize];
        buf[2 * i + 1] = HEX[(byte & 0x0f) as usize];
    }
    buf[64] = 0;
    buf
}

fn touch_at(dir_fd: libc::c_int, hash: ContentHash) -> io::Result<bool> {
    let name = hex_cstr(hash);
    let times = [
        libc::timespec {
            tv_sec: 0,
            tv_nsec: libc::UTIME_OMIT,
        },
        libc::timespec {
            tv_sec: 0,
            tv_nsec: libc::UTIME_NOW,
        },
    ];
    // SAFETY: `name` is a NUL-terminated 64-byte hex filename, `dir_fd` is an open
    // directory descriptor, and `times` is a valid 2-element timespec array.
    let rc = unsafe {
        libc::utimensat(
            dir_fd,
            name.as_ptr().cast(),
            times.as_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if rc == 0 {
        return Ok(true);
    }
    let err = io::Error::last_os_error();
    if err.kind() == io::ErrorKind::NotFound {
        Ok(false)
    } else {
        Err(err)
    }
}

/// A launcher publish writes its recipe here until the compiling process exits.
pub const PUBLISH_RECIPE_STAGE: &str = "HIRSEL_PUBLISH_RECIPE_STAGE";

/// A Hub template's receipt directory: the launcher writes the public publish body to
/// `PUBLISH_BODY` and the class's exact package roots to `PUBLISH_APPROVALS`.
/// The compiler writes the build's `RootEvidence` to
/// `PUBLISH_RECEIPT` (launch.md "Published source").
pub const PUBLISH_EVIDENCE: &str = "HIRSEL_PUBLISH_EVIDENCE";
pub const PUBLISH_BODY: &str = "body";
pub const PUBLISH_APPROVALS: &str = "approvals";
/// The exact staged roots admitted to the build's sealed package view.
pub const PUBLISH_SUPPLIED: &str = "supplied";
pub const PUBLISH_RECEIPT: &str = "evidence";

pub use crate::ObjectKind;

fn directory(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Body => "bodies",
        ObjectKind::Annex => "annexes",
        ObjectKind::Group => "groups",
        ObjectKind::Recipe => "recipes",
        ObjectKind::ForeignArchive => "archives",
        ObjectKind::Value => "values",
    }
}

pub struct Object {
    len: u64,
    file: File,
    key: Option<(u8, ContentHash)>,
}

impl Object {
    pub fn file(file: File) -> io::Result<Self> {
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "code object is not a regular file",
            ));
        }
        Ok(Self {
            len: metadata.len(),
            file,
            key: None,
        })
    }

    pub fn len(&self) -> u64 {
        self.len
    }
}

impl Read for Object {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !buf.is_empty()
            && let Some((kind, hash)) = self.key.take()
        {
            hirsel_meter::trace::code_object(kind, hash);
        }
        self.file.read(buf)
    }
}

#[derive(Clone)]
pub struct CodeStore {
    root: PathBuf,
}

impl CodeStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn path(&self, kind: ObjectKind, hash: ContentHash) -> PathBuf {
        self.root.join(directory(kind)).join(hash.to_string())
    }

    pub fn open(&self, kind: ObjectKind, hash: ContentHash) -> io::Result<Object> {
        hirsel_meter::law_report::lookup(
            || -> io::Result<Object> {
                let mut object = Object::file(
                    OpenOptions::new()
                        .read(true)
                        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                        .open(self.path(kind, hash))?,
                )?;
                object.key = Some((kind.code(), hash));
                Ok(object)
            },
            |result| match result {
                Ok(_) => Some(true),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Some(false),
                Err(_) => None,
            },
        )
    }

    /// Make a private, already verified admission file durable and visible.
    pub fn publish_staged(
        &self,
        kind: ObjectKind,
        hash: ContentHash,
        staged: &Path,
    ) -> io::Result<()> {
        let path = self.path(kind, hash);
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent)?;
        let fence = File::open(parent)?;
        fence.lock_shared()?;
        let file = File::open(staged)?;
        file.set_permissions(Permissions::from_mode(0o400))?;
        file.sync_all()?;
        #[expect(
            clippy::disallowed_methods,
            reason = "durable_publish_new by hand: a hard link keeps the staged name for the caller; the file is synced above and both directories below"
        )]
        match fs::hard_link(staged, &path) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                File::open(&path)?.set_modified(std::time::SystemTime::now())?;
            }
            Err(error) => return Err(error),
        }
        sync_dir(parent)?;
        sync_dir(&self.root)
    }

    /// Remove every object `keep` refuses that was not published within `fresh`; answer
    /// how many. `put` refreshes an object it finds present, so a publication's whole
    /// closure stays at least `fresh` after it was published, until an admission roots it.
    pub fn collect(
        &self,
        mut keep: impl FnMut(ObjectKind, ContentHash) -> bool,
        fresh: std::time::Duration,
    ) -> io::Result<u64> {
        let floor = std::time::SystemTime::now()
            .checked_sub(fresh)
            .unwrap_or(std::time::UNIX_EPOCH);
        let mut removed = 0;
        for kind in [
            ObjectKind::Recipe,
            ObjectKind::Group,
            ObjectKind::Body,
            ObjectKind::Annex,
            ObjectKind::ForeignArchive,
            ObjectKind::Value,
        ] {
            let directory = self.root.join(directory(kind));
            let fence = match File::open(&directory) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            fence.lock()?;
            for row in fs::read_dir(&directory)? {
                let row = row?;
                if let Some(name) = row.file_name().to_str()
                    && let Some(hash) = hirsel_core_ids::hex::decode_lower_32(name).map(ContentHash)
                    && !keep(kind, hash)
                    && row.metadata()?.modified()? < floor
                {
                    fs::remove_file(row.path())?;
                    removed += 1;
                }
            }
            sync_dir(&directory)?;
        }
        Ok(removed)
    }

    pub(super) fn republish_batch(
        &self,
        kind: ObjectKind,
        objects: &[ObjectRef],
    ) -> io::Result<Vec<bool>> {
        let parent = self.root.join(directory(kind));
        let fence = match File::open(&parent) {
            Ok(fence) => fence,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(vec![false; objects.len()]);
            }
            Err(error) => return Err(error),
        };
        fence.lock_shared()?;
        objects
            .iter()
            .map(|object| touch_at(fence.as_raw_fd(), object.hash))
            .collect()
    }

    pub fn put(&self, kind: ObjectKind, bytes: &[u8]) -> io::Result<ObjectRef> {
        self.put_addressed(kind, kind.hash(bytes), bytes)
    }

    pub(super) fn put_addressed(
        &self,
        kind: ObjectKind,
        hash: ContentHash,
        bytes: &[u8],
    ) -> io::Result<ObjectRef> {
        let object = ObjectRef {
            hash,
            len: bytes.len() as u64,
        };
        let path = self.path(kind, hash);
        let parent = path.parent().expect("objects have a kind directory");
        fs::create_dir_all(parent)?;
        // Collection checks age and unlinks under the exclusive side of this lock.
        let fence = File::open(parent)?;
        fence.lock_shared()?;
        if path.try_exists()? {
            // Published again: refresh it, so collection keeps it as long as a new object.
            File::open(&path)?.set_modified(std::time::SystemTime::now())?;
            return Ok(object);
        }
        let mut staged = tempfile::NamedTempFile::new_in(parent)?;
        staged.write_all(bytes)?;
        staged
            .as_file()
            .set_permissions(Permissions::from_mode(0o444))?;
        let (_, staged) = staged.into_parts();
        match durable_publish_new(&staged, &path) {
            Ok(()) => {
                staged.keep()?;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        sync_dir(&self.root)?;
        Ok(object)
    }
}
