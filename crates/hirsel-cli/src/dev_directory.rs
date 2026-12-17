use super::{ADDRESSES, ContentHash, Error, Image, ImageRef, Pending};
use crate::host::wsl_storage;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

pub(super) const MARKER: &str = ".hirsel-dev-owned";
// The store path can expand sixfold in JSON, alongside fixed-size locator fields.
const STATE_LIMIT: u64 = 32 << 10;

pub(super) struct Directory {
    pub root: PathBuf,
    pub store: PathBuf,
    store_dir: File,
    _dev_lock: File,
    _store_lock: File,
    _store_identity: File,
}

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Locator {
    pub active: Option<ImageRef>,
    pub pending: Option<Pending>,
    resume: Option<Resume>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Resume {
    build: ContentHash,
    digest: ContentHash,
    binding: ContentHash,
}

impl Resume {
    fn binding(image: ImageRef, build: ContentHash, digest: ContentHash) -> ContentHash {
        ContentHash::of_parts(
            "hirsel.dev.packed.v1",
            [
                &build.0[..],
                &digest.0,
                &image.identity,
                &image.number.to_le_bytes(),
                &image.root_limit.to_le_bytes(),
            ],
        )
    }
}

impl Locator {
    pub(super) fn set_active(&mut self, image: &Image) {
        let reference = image.reference;
        self.active = Some(reference);
        self.resume = reference
            .build
            .zip(image.packed.as_ref())
            .map(|(build, packed)| {
                let digest = ContentHash(packed.digest);
                Resume {
                    build,
                    digest,
                    binding: Resume::binding(reference, build, digest),
                }
            });
    }

    pub(super) fn resume(&self, root_limit: u64) -> Option<(ImageRef, ContentHash)> {
        let mut active = self.active?;
        let resume = self.resume?;
        if active.root_limit != root_limit
            || active.identity == super::packed::UNREPORTED
            || Resume::binding(active, resume.build, resume.digest) != resume.binding
        {
            return None;
        }
        active.build = Some(resume.build);
        Some((active, resume.digest))
    }

    pub(super) fn generations(&self) -> [Option<u64>; 3] {
        [
            self.active.map(|image| image.number),
            self.pending
                .and_then(|pending| pending.old)
                .map(|image| image.number),
            self.pending.map(|pending| pending.new.number),
        ]
    }
}

pub(super) struct Generation<'a> {
    directory: &'a Directory,
    number: u64,
    path: PathBuf,
    kept: bool,
}

impl Generation<'_> {
    pub(super) fn number(&self) -> u64 {
        self.number
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn keep(mut self) {
        self.preserve();
    }

    pub(super) fn preserve(&mut self) {
        self.kept = true;
    }
}

impl Drop for Generation<'_> {
    fn drop(&mut self) {
        if !self.kept
            && let Err(error) = self.directory.discard(self.number)
        {
            eprintln!(
                "hirsel dev: could not discard generation {}: {error}",
                self.number
            );
        }
    }
}

fn check_state_size(bytes: u64) -> io::Result<()> {
    if bytes > STATE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("dev state exceeds {STATE_LIMIT} bytes"),
        ));
    }
    Ok(())
}

fn open_dir(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(path)
}

/// Whether `name` exists in the open directory `dir`, following a final symlink as
/// [`Path::try_exists`] does.
fn exists_in(dir: &File, name: &std::ffi::CStr) -> io::Result<bool> {
    let mut found = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: fstatat reads a live descriptor and a NUL-terminated name, and writes only `found`.
    if unsafe { libc::fstatat(dir.as_raw_fd(), name.as_ptr(), found.as_mut_ptr(), 0) } == 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    match error.kind() {
        io::ErrorKind::NotFound => Ok(false),
        _ => Err(error),
    }
}

/// Make the private directory `name` in the open directory `dir`, or check the one there,
/// as [`crate::launcher::private_dir`] does by path.
fn private_dir_in(dir: &File, name: &std::ffi::CStr) -> io::Result<()> {
    // SAFETY: mkdirat reads a live descriptor and a NUL-terminated name.
    if unsafe { libc::mkdirat(dir.as_raw_fd(), name.as_ptr(), 0o700) } != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
    }
    let mut found = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: as in `exists_in`, without following a final symlink.
    let at = unsafe {
        libc::fstatat(
            dir.as_raw_fd(),
            name.as_ptr(),
            found.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if at != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fstatat succeeded, so it filled `found`.
    let mode = unsafe { found.assume_init() }.st_mode;
    if mode & libc::S_IFMT != libc::S_IFDIR || mode & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "host directory must be private",
        ));
    }
    Ok(())
}

fn open_regular(path: &Path, create: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(create)
        .create(create)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    Ok(file)
}

fn try_lock(file: &File) -> io::Result<bool> {
    // SAFETY: flock borrows a live descriptor and does not wait.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    if error.kind() == io::ErrorKind::WouldBlock {
        Ok(false)
    } else {
        Err(error)
    }
}

fn lock(path: &Path, conflict: impl FnOnce(&str) -> String) -> Result<File, Error> {
    let mut file = open_regular(path, true)?;
    if !try_lock(&file)? {
        let mut pid = String::new();
        let _ = (&file).take(32).read_to_string(&mut pid);
        return Err(conflict(pid.trim()).into());
    }
    file.set_len(0)?;
    writeln!(file, "{}", std::process::id())?;
    Ok(file)
}

fn id(file: &File) -> io::Result<(u64, u64)> {
    let info = file.metadata()?;
    Ok((info.dev(), info.ino()))
}

fn decimal(text: &str) -> Option<u64> {
    let number: u64 = text.parse().ok()?;
    (number.to_string() == text && number != 0).then_some(number)
}

fn next_directory(parent: &Path) -> io::Result<(u64, PathBuf)> {
    let mut highest = 0;
    for entry in fs::read_dir(parent)? {
        if let Some(number) = entry?.file_name().to_str().and_then(decimal) {
            highest = highest.max(number);
        }
    }
    let number = highest
        .checked_add(1)
        .ok_or_else(|| io::Error::other("generation exhausted"))?;
    let path = parent.join(number.to_string());
    fs::DirBuilder::new().mode(0o700).create(&path)?;
    Ok((number, path))
}

fn overlap(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

pub(super) fn check_overlap(path: &Path, other: &Path) -> Result<(), Error> {
    if overlap(path, other) {
        return Err(format!("{} overlaps {}", path.display(), other.display()).into());
    }
    Ok(())
}

pub(super) fn resolve(path: &Path) -> io::Result<PathBuf> {
    match path.canonicalize() {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .ok_or(error)?;
            let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            Ok(resolve(parent)?.join(name))
        }
        Err(error) => Err(error),
    }
}

fn marker(dir: &File) -> io::Result<Vec<u8>> {
    let (device, inode) = id(dir)?;
    Ok(format!("hirsel dev store {device}:{inode}\n").into_bytes())
}

fn owned(dir: &File, path: &Path) -> io::Result<bool> {
    let mut bytes = Vec::new();
    open_regular(&path.join(MARKER), false)?
        .take(128)
        .read_to_end(&mut bytes)?;
    Ok(bytes == marker(dir)?)
}

fn current(stores: &Path) -> Result<Option<u64>, Error> {
    let file = match open_regular(&stores.join("current"), false) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut text = String::new();
    file.take(32).read_to_string(&mut text)?;
    decimal(text.strip_suffix('\n').unwrap_or(&text))
        .map(Some)
        .ok_or_else(|| "invalid .hirsel-dev/stores/current".into())
}

/// An App dev session's home, `<workspace>/.hirsel-dev/apps/<App>/`: one per canonical
/// workspace and App key, held for the session. It keeps the session's one Catalog state and
/// each member's own dev state root, both named by digests of exact keys, so a member keeps
/// its state whatever order or selection a later session starts its members in.
pub(in crate::request) struct AppHome {
    root: PathBuf,
    _lock: File,
}

/// A directory name for the exact `key`.
fn keyed(key: &str) -> String {
    use sha2::Digest as _;
    hirsel_core_ids::hex::encode(&sha2::Sha256::digest(key.as_bytes())[..16])
}

pub(super) enum AppAccess {
    Dev { fresh: bool },
    Init,
    Existing,
}

fn app_dir(path: &Path, create: bool) -> io::Result<()> {
    if create {
        crate::launcher::private_dir(path.to_owned())?;
    } else if !path.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("expected a private App directory"));
    }
    crate::operator::check_state(path)
}

impl AppHome {
    pub(super) fn open(workspace: &Path, app: &str, access: AppAccess) -> Result<Self, Error> {
        let create = !matches!(access, AppAccess::Existing);
        let dev = workspace.join(".hirsel-dev");
        wsl_storage::reject_destination(&dev, "dev state")?;
        let apps = dev.join("apps");
        let root = apps.join(keyed(app));
        for path in [&dev, &apps, &root] {
            app_dir(path, create)?;
        }
        let lock = open_regular(&root.join("dev.lock"), create)?;
        let meta = lock.metadata()?;
        if meta.uid() != crate::operator::operator_uid()
            || meta.mode() & 0o077 != 0
            || meta.nlink() != 1
        {
            return Err("expected a private App lock".into());
        }
        if !try_lock(&lock)? {
            return Err(format!("dev Catalog for App {app:?} is locked").into());
        }
        let home = Self { root, _lock: lock };
        let state = home.catalog();
        let marker = state.join(MARKER);
        let identity = || -> Result<Vec<u8>, Error> {
            Ok(serde_json::to_vec(&(
                workspace.as_os_str().as_encoded_bytes(),
                app,
                id(&open_dir(&state)?)?,
            ))?)
        };
        let fresh = matches!(access, AppAccess::Dev { fresh: true });
        let exists = state.try_exists()?;
        if exists || !create {
            app_dir(&state, false)?;
            let expected = identity()?;
            let mut found = Vec::new();
            open_regular(&marker, false)?
                .take(expected.len() as u64 + 1)
                .read_to_end(&mut found)?;
            if found != expected {
                return Err("dev Catalog does not belong to this workspace and App".into());
            }
            if fresh {
                fs::remove_dir_all(&state)?;
            }
        }
        if !exists || fresh {
            fs::DirBuilder::new().mode(0o700).create(&state)?;
            hirsel_pkg::fs::atomic_write(&marker, &identity()?)?;
        }
        let sealed = state.join("sealed");
        for path in [&sealed, &sealed.join("values")] {
            match app_dir(path, false) {
                Err(e) if create && e.kind() == io::ErrorKind::NotFound => break,
                result => result?,
            }
        }
        if matches!(access, AppAccess::Dev { .. }) {
            app_dir(&home.root.join("members"), true)?;
        }
        Ok(home)
    }

    /// The session's Catalog state: its launcher, Fleet and every member's Store.
    pub(super) fn catalog(&self) -> PathBuf {
        self.root.join("catalog")
    }

    /// Member `key`'s own dev state root.
    pub(super) fn member(&self, key: &str) -> PathBuf {
        self.root.join("members").join(keyed(key))
    }
}

impl Directory {
    pub(super) fn open(
        server: &Path,
        supplied: Option<&Path>,
        fresh: bool,
        sources: Option<&[PathBuf]>,
    ) -> Result<Self, Error> {
        Self::open_in(
            &server.join(".hirsel-dev"),
            server,
            supplied,
            fresh,
            sources,
        )
    }

    /// Open the dev state at `root_path` for the Place package at `server`.
    pub(super) fn open_in(
        root_path: &Path,
        server: &Path,
        supplied: Option<&Path>,
        fresh: bool,
        sources: Option<&[PathBuf]>,
    ) -> Result<Self, Error> {
        Self::open_reporting(
            root_path,
            server,
            supplied,
            fresh,
            sources,
            |path, error| {
                eprintln!("hirsel dev: could not retire {}: {error}", path.display());
            },
        )
    }

    fn open_reporting(
        root_path: &Path,
        server: &Path,
        supplied: Option<&Path>,
        fresh: bool,
        sources: Option<&[PathBuf]>,
        mut on_retire_error: impl FnMut(&Path, &io::Error),
    ) -> Result<Self, Error> {
        let root_path = root_path.to_owned();
        wsl_storage::reject_destination(&root_path, "dev state")?;
        if let Some(path) = supplied {
            wsl_storage::reject_destination(path, "Store")?;
        }
        let root = crate::launcher::private_dir(root_path)?;
        wsl_storage::reject_destination(&root, "dev state")?;
        let dev_lock = lock(&root.join("dev.lock"), |pid| {
            format!(
                "hirsel dev is already running for {} (pid {pid})",
                server.display()
            )
        })?;
        if let Some(sources) = sources {
            for source in sources {
                for area in ["gen", "scratch"] {
                    check_overlap(&root.join(area), source)?;
                }
            }
        }
        crate::launcher::private_dir(root.join("gen"))?;
        crate::launcher::private_dir(root.join("scratch"))?;
        let stores_path = root.join("stores");
        wsl_storage::reject_destination(&stores_path, "Store")?;
        let stores = crate::launcher::private_dir(stores_path)?;
        let selected = current(&stores)?;
        let (store, store_dir, retire_below) = if let Some(supplied) = supplied {
            let supplied = resolve(&std::path::absolute(supplied)?)?;
            let compiler = hirsel_config_schema::user_config::compiler_store()?;
            check_overlap(&supplied, &resolve(&std::path::absolute(compiler)?)?)?;
            check_overlap(&supplied, &root)?;
            for ancestor in server.ancestors() {
                check_overlap(&supplied, &ancestor.join(hirsel_pkg::package_dir::MANIFEST))?;
            }
            if let Some(sources) = sources {
                for source in sources {
                    check_overlap(&supplied, source)?;
                }
            }
            wsl_storage::reject_destination(&supplied, "Store")?;
            fs::create_dir_all(&supplied)?;
            let dir = open_dir(&supplied)?;
            wsl_storage::reject_opened(&supplied, "Store", &dir)?;
            if owned(&dir, &supplied).unwrap_or(false) {
                return Err(
                    format!("{} is a dev-owned store generation", supplied.display()).into(),
                );
            }
            (supplied, dir, selected)
        } else if let Some(number) = selected.filter(|_| !fresh) {
            let path = stores.join(number.to_string());
            let dir = open_dir(&path)?;
            wsl_storage::reject_opened(&path, "Store", &dir)?;
            if !owned(&dir, &path)? {
                return Err(format!("{} is not a dev-owned store", path.display()).into());
            }
            (path, dir, Some(number))
        } else {
            wsl_storage::reject_opened(&stores, "Store parent", &open_dir(&stores)?)?;
            let (number, path) = next_directory(&stores)?;
            let dir = open_dir(&path)?;
            wsl_storage::reject_opened(&path, "Store", &dir)?;
            hirsel_pkg::fs::atomic_write(&path.join(MARKER), &marker(&dir)?)?;
            hirsel_pkg::fs::atomic_write(
                &stores.join("current"),
                format!("{number}\n").as_bytes(),
            )?;
            (path, dir, Some(number))
        };
        if let Some(sources) = sources {
            for source in sources {
                check_overlap(&store, source)?;
            }
        }
        let runtime = hirsel_host_tools::runtime_directory("hirsel-dev")?;
        let (device, inode) = id(&store_dir)?;
        let store_lock = lock(&runtime.join(format!("{device}-{inode}.lock")), |pid| {
            format!(
                "hirsel dev is already supervising store {} (pid {pid})",
                store.display()
            )
        })?;
        // A different runtime root still names this directory's inode.
        // Open independently so place children never inherit this lock.
        let store_identity = open_dir(&store)?;
        if id(&store_identity)? != (device, inode) {
            return Err(format!("the store directory {} was replaced", store.display()).into());
        }
        if !try_lock(&store_identity)? {
            return Err(format!(
                "hirsel dev is already supervising store {}",
                store.display()
            )
            .into());
        }
        if exists_in(&store_dir, c"LOCK")? {
            return Err("a Directory dev Store cannot open on local_bucket. Use hirsel dev --fresh or choose a new --store directory".into());
        }
        private_dir_in(&store_dir, c"app")?;
        let directory = Self {
            root,
            store,
            store_dir,
            _dev_lock: dev_lock,
            _store_lock: store_lock,
            _store_identity: store_identity,
        };
        if let Ok(locator) = directory.load() {
            directory.sweep_orphan_generations(&locator.generations());
        }
        if let (Some(sources), Some(cutoff)) = (sources, retire_below) {
            for entry in fs::read_dir(&stores)? {
                let entry = entry?;
                if entry
                    .file_name()
                    .to_str()
                    .and_then(decimal)
                    .is_some_and(|n| n < cutoff)
                {
                    let path = entry.path();
                    if !sources
                        .iter()
                        .chain([&directory.store])
                        .any(|source| overlap(&path, source))
                        && let Err(error) = retire(&path, &runtime)
                    {
                        on_retire_error(&path, &error);
                    }
                }
            }
        }
        Ok(directory)
    }

    pub(super) fn verify_path(&self) -> Result<(), Error> {
        if id(&open_dir(&self.store)?)? != id(&self.store_dir)? {
            return Err(
                format!("the store directory {} was replaced", self.store.display()).into(),
            );
        }
        Ok(())
    }

    pub(super) fn verify(&self, sources: &[PathBuf]) -> Result<(), Error> {
        self.verify_path()?;
        for source in sources {
            check_overlap(&self.store, source)?;
        }
        Ok(())
    }

    pub(super) fn allocate(&self) -> io::Result<Generation<'_>> {
        next_directory(&self.root.join("gen")).map(|(number, path)| Generation {
            directory: self,
            number,
            path: path.join("place"),
            kept: false,
        })
    }

    pub(super) fn image(&self, number: u64) -> PathBuf {
        self.root.join("gen").join(number.to_string()).join("place")
    }

    pub(super) fn executable(&self, number: u64) -> PathBuf {
        self.root
            .join("gen")
            .join(number.to_string())
            .join("install")
    }

    pub(super) fn code(&self) -> PathBuf {
        self.root.join("code")
    }

    pub(super) fn sync_image(&self, number: u64) -> io::Result<()> {
        let path = self.image(number);
        open_regular(&path, false)?.sync_all()?;
        open_dir(path.parent().expect("generation directory"))?.sync_all()?;
        open_dir(&self.root.join("gen"))?.sync_all()
    }

    pub(super) fn discard(&self, number: u64) -> io::Result<()> {
        let path = self.image(number);
        match fs::remove_dir_all(path.parent().expect("generation directory")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub(super) fn prune_superseded(&self, previous: &[Option<u64>], keep: u64) {
        let mut discarded = [None; 3];
        let mut count = 0;
        for &number in previous {
            let Some(number) = number else {
                continue;
            };
            if number == keep || discarded[..count].contains(&Some(number)) {
                continue;
            }
            if count < discarded.len() {
                discarded[count] = Some(number);
                count += 1;
            }
            if let Err(error) = self.discard(number) {
                eprintln!("hirsel dev: could not discard generation {number}: {error}");
            }
        }
    }

    fn sweep_orphan_generations(&self, keep: &[Option<u64>]) {
        let entries = match fs::read_dir(self.root.join("gen")) {
            Ok(entries) => entries,
            Err(error) => {
                eprintln!("hirsel dev: could not scan generations: {error}");
                return;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            if let Some(number) = entry.file_name().to_str().and_then(decimal)
                && !keep.contains(&Some(number))
                && let Err(error) = self.discard(number)
            {
                eprintln!("hirsel dev: could not discard generation {number}: {error}");
            }
        }
    }

    pub(super) fn load(&self) -> Result<Locator, Error> {
        let file = match open_regular(&self.root.join("state.json"), false) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Locator::default()),
            Err(error) => return Err(error.into()),
        };
        let length = file.metadata()?.len();
        check_state_size(length)?;
        let mut bytes = Vec::with_capacity(length as usize);
        file.take(STATE_LIMIT + 1).read_to_end(&mut bytes)?;
        check_state_size(bytes.len() as u64)?;
        let (store, inode, locator): (PathBuf, (u64, u64), Locator) =
            serde_json::from_slice(&bytes)?;
        if store == self.store && inode == id(&self.store_dir)? {
            Ok(locator)
        } else {
            Ok(Locator::default())
        }
    }

    pub(super) fn save(&self, locator: &Locator) -> Result<(), Error> {
        let bytes = serde_json::to_vec(&(&self.store, id(&self.store_dir)?, locator))?;
        check_state_size(bytes.len() as u64)?;
        #[cfg(hirsel_fault_laws)]
        hirsel_pkg::fs::atomic_write_dev_state(
            &self.root.join("state.json"),
            &bytes,
            hirsel_cli_launcher::fault::before_state_rename,
        )?;
        #[cfg(not(hirsel_fault_laws))]
        hirsel_pkg::fs::atomic_write(&self.root.join("state.json"), &bytes)?;
        Ok(())
    }

    pub(super) fn write_addresses(
        &self,
        recorded: &serde_json::Value,
    ) -> Result<AddressesFile, Error> {
        AddressesFile::write(self.root.join(ADDRESSES), recorded)
    }
}

pub(super) struct AddressesFile(Option<PathBuf>);

impl AddressesFile {
    fn write(path: PathBuf, recorded: &serde_json::Value) -> Result<Self, Error> {
        hirsel_pkg::fs::atomic_write(&path, &serde_json::to_vec(recorded)?)?;
        Ok(Self(Some(path)))
    }

    pub(super) fn remove(mut self) -> io::Result<()> {
        self.0.take().map_or(Ok(()), |path| unlink_if_exists(&path))
    }
}

impl Drop for AddressesFile {
    fn drop(&mut self) {
        if let Some(path) = self.0.take()
            && let Err(error) = unlink_if_exists(&path)
        {
            eprintln!("hirsel dev: could not remove {}: {error}", path.display());
        }
    }
}

fn unlink_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn retire(path: &Path, runtime: &Path) -> io::Result<()> {
    let dir = open_dir(path)?;
    if !owned(&dir, path)? {
        return Ok(());
    }
    wsl_storage::reject_opened(path, "retired Store", &dir)?;
    let (device, inode) = id(&dir)?;
    let supervisor_path = runtime.join(format!("{device}-{inode}.lock"));
    let supervisor = open_regular(&supervisor_path, true)?;
    if !try_lock(&supervisor)? || !try_lock(&dir)? {
        return Ok(());
    }
    // A prior toolchain's Directory Store may still have an outside writer.
    let mut store_lock = None;
    match open_regular(&path.join("LOCK"), false) {
        Ok(lock) if try_lock(&lock)? => store_lock = Some(lock),
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
        Err(error) => return Err(error),
    }
    if id(&open_dir(path)?)? != (device, inode) || !owned(&dir, path)? {
        return Ok(());
    }
    // Detach the pathname while the directory and supervisor locks are held.
    let retired = tempfile::Builder::new()
        .prefix(".retired-")
        .tempdir_in(path.parent().expect("store has a parent"))?;
    let detached = retired.path().join("store");
    #[expect(
        clippy::disallowed_methods,
        reason = "retires a name before deleting it; publishes nothing a reader trusts after a crash"
    )]
    fs::rename(path, &detached)?;
    if !open_dir(&detached)
        .and_then(|dir| id(&dir))
        .is_ok_and(|found| found == (device, inode))
    {
        // A replacement raced the rename. Keep it even if the old name has
        // since been recreated.
        #[expect(
            clippy::disallowed_methods,
            reason = "keeps a raced replacement out of the deletion; publishes nothing a reader trusts after a crash"
        )]
        let _ = retired.keep();
        return Err(io::Error::other("store replaced during retirement"));
    }
    fs::remove_dir_all(detached)?;
    // Unlink while holding `supervisor`: the store directory inode is already gone.
    let unlinked = unlink_if_exists(&supervisor_path);
    drop(store_lock);
    drop(supervisor);
    unlinked
}

#[cfg(test)]
#[path = "host/wsl_dev_tests.rs"]
mod wsl_tests;

#[cfg(test)]
#[path = "dev_directory_tests.rs"]
mod tests;

type Stamp = [i64; 7];
pub(super) type SourceStamp = Option<(Stamp, Option<Stamp>)>;

pub(super) fn source_state(paths: &[PathBuf]) -> Vec<SourceStamp> {
    fn stamp(info: &fs::Metadata) -> Stamp {
        [
            info.dev() as i64,
            info.ino() as i64,
            info.size() as i64,
            info.mtime(),
            info.mtime_nsec(),
            info.ctime(),
            info.ctime_nsec(),
        ]
    }
    paths
        .iter()
        .map(|path| {
            let entry = fs::symlink_metadata(path).ok()?;
            let target = if entry.is_symlink() {
                fs::metadata(path).ok().as_ref().map(stamp)
            } else {
                None
            };
            Some((stamp(&entry), target))
        })
        .collect()
}
