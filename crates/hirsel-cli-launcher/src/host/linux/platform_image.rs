//! The Linux platform image: the embedded host section copied once into a sealed memfd,
//! compared with the running section, and executed by descriptor.

use std::ffi::CStr;
use std::fs::File;
use std::io;
use std::os::fd::BorrowedFd;
use std::path::Path;

use super::spawn::Spawned;
use crate::launcher::spawn::Prepared;

/// The memfd name and argv[0] the embedded host runs under.
const NAME: &CStr = c"platform_main";

/// The section's bytes in a sealed memfd, compared with the running section after sealing.
pub(crate) struct PlatformImage(File);

impl PlatformImage {
    /// The program a child command names: the image's argv[0].
    pub(crate) fn program(&self) -> &Path {
        Path::new("platform_main")
    }

    /// Starts `prepared` from this image by descriptor under the image's name.
    pub(crate) fn start(&self, mut prepared: Prepared, cwd: BorrowedFd<'_>) -> io::Result<Spawned> {
        prepared.program = NAME.to_owned();
        prepared.argv[0] = prepared.program.clone();
        super::spawn::start_sealed(&prepared, cwd, &self.0)
    }
}

/// The host section of the running executable, or `None` when it has none.
pub(crate) fn stage() -> io::Result<Option<PlatformImage>> {
    stage_from(&hirsel_core_ids::launch::running_image()?)
}

/// Copies `image`'s host section into a new memfd, seals it and compares every byte with
/// the section before the handle exists. A seal, verification or exec-policy failure
/// refuses the host; nothing falls back to a path.
pub(crate) fn stage_from(image: &File) -> io::Result<Option<PlatformImage>> {
    let Some((offset, length)) = section(image)? else {
        return Ok(None);
    };
    let copy = sealed::transfer(image, offset, length)?;
    Ok(Some(PlatformImage(sealed::seal_verified(
        copy, image, offset, length,
    )?)))
}

/// The checked, file-backed, nonempty range of the host section in `image`.
pub(crate) fn section(image: &File) -> io::Result<Option<(u64, u64)>> {
    use object::{Object as _, ObjectSection as _, read::ReadCache};
    let size = image.metadata()?.len();
    let cache = ReadCache::new(image);
    let parsed = object::File::parse(&cache).map_err(io::Error::other)?;
    if parsed.format() != object::BinaryFormat::Elf {
        return Ok(None);
    }
    let Some(section) = parsed.section_by_name(".hirsel_host") else {
        return Ok(None);
    };
    match section.file_range() {
        Some((offset, length))
            if length != 0
                && length == section.size()
                && offset.checked_add(length).is_some_and(|end| end <= size) =>
        {
            Ok(Some((offset, length)))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the embedded platform host section has no file range within the executable",
        )),
    }
}

pub(crate) mod sealed {
    use std::fs::File;
    use std::io::{self, Write as _};
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::FileExt as _;

    fn refused(step: &str, error: io::Error) -> io::Error {
        io::Error::new(
            error.kind(),
            format!("the embedded platform host was refused: {step}: {error}"),
        )
    }

    /// A new executable-capable, close-on-exec memfd holding `image[offset..offset+length]`.
    pub(crate) fn transfer(image: &File, offset: u64, length: u64) -> io::Result<File> {
        let name = super::NAME;
        let flags = libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING;
        // SAFETY: the name is NUL-terminated and the flags take no other arguments.
        let mut fd = unsafe { libc::memfd_create(name.as_ptr(), flags | libc::MFD_EXEC) };
        if fd < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EINVAL) {
            // Kernels before MFD_EXEC refuse the flag; their memfds are always executable.
            // SAFETY: as above.
            fd = unsafe { libc::memfd_create(name.as_ptr(), flags) };
        }
        if fd < 0 {
            return Err(refused(
                "create an executable memfd",
                io::Error::last_os_error(),
            ));
        }
        // SAFETY: memfd_create returned a fresh owned descriptor.
        let copy = unsafe { File::from_raw_fd(fd) };
        let mut at = libc::off_t::try_from(offset).map_err(|_| io::ErrorKind::InvalidData)?;
        let mut left = length;
        while left > 0 {
            let chunk = left.min(0x7fff_f000) as usize;
            // SAFETY: both descriptors are open and `at` is live output storage.
            let sent =
                unsafe { libc::sendfile(copy.as_raw_fd(), image.as_raw_fd(), &mut at, chunk) };
            match sent {
                0 => return Err(refused("copy", io::ErrorKind::UnexpectedEof.into())),
                1.. => left -= sent as u64,
                _ => match io::Error::last_os_error() {
                    error if error.kind() == io::ErrorKind::Interrupted => {}
                    error
                        if left == length
                            && matches!(
                                error.raw_os_error(),
                                Some(libc::EINVAL | libc::ENOSYS)
                            ) =>
                    {
                        return copy_bounded(image, copy, offset, length);
                    }
                    error => return Err(refused("copy", error)),
                },
            }
        }
        Ok(copy)
    }

    /// The read/write transfer for an input file system without sendfile.
    fn copy_bounded(image: &File, mut copy: File, offset: u64, length: u64) -> io::Result<File> {
        let mut buffer = vec![0; 1 << 20];
        let mut done = 0;
        while done < length {
            let chunk = &mut buffer[..(length - done).min(1 << 20) as usize];
            image
                .read_exact_at(chunk, offset + done)
                .map_err(|error| refused("copy", error))?;
            copy.write_all(chunk)
                .map_err(|error| refused("copy", error))?;
            done += chunk.len() as u64;
        }
        Ok(copy)
    }

    /// `copy`, made owner read and execute only and sealed against writes, size changes
    /// and further seals, once every byte equals `image[offset..offset+length]`.
    pub(crate) fn seal_verified(
        copy: File,
        image: &File,
        offset: u64,
        length: u64,
    ) -> io::Result<File> {
        let fd = copy.as_raw_fd();
        let seals =
            libc::F_SEAL_WRITE | libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;
        // SAFETY: fchmod and F_ADD_SEALS act on an open descriptor with integer arguments.
        if unsafe { libc::fchmod(fd, 0o500) } != 0
            || unsafe { libc::fcntl(fd, libc::F_ADD_SEALS, seals) } != 0
        {
            return Err(refused("seal", io::Error::last_os_error()));
        }
        // SAFETY: F_GET_SEALS takes no argument.
        let held = unsafe { libc::fcntl(fd, libc::F_GET_SEALS) };
        if held < 0 || held & seals != seals || copy.metadata()?.len() != length {
            return Err(refused("seal", io::ErrorKind::InvalidData.into()));
        }
        let same =
            Mapping::of(&copy, 0, length)?.bytes() == Mapping::of(image, offset, length)?.bytes();
        if !same {
            return Err(refused(
                "verify",
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "the sealed copy differs from the running section",
                ),
            ));
        }
        Ok(copy)
    }

    /// A private read-only mapping of `file[offset..offset+length]`.
    struct Mapping {
        base: *mut libc::c_void,
        size: usize,
        skip: usize,
    }

    impl Mapping {
        fn of(file: &File, offset: u64, length: u64) -> io::Result<Self> {
            // SAFETY: sysconf has no preconditions.
            let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
            let start = offset - offset % page;
            let skip = usize::try_from(offset - start).map_err(|_| io::ErrorKind::InvalidData)?;
            let size = usize::try_from(length)
                .ok()
                .and_then(|length| length.checked_add(skip))
                .ok_or(io::ErrorKind::InvalidData)?;
            let start = libc::off_t::try_from(start).map_err(|_| io::ErrorKind::InvalidData)?;
            // SAFETY: a new private read-only mapping of an open file aliases no Rust memory.
            let base = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    size,
                    libc::PROT_READ,
                    libc::MAP_PRIVATE,
                    file.as_raw_fd(),
                    start,
                )
            };
            if base == libc::MAP_FAILED {
                return Err(refused("verify", io::Error::last_os_error()));
            }
            Ok(Self { base, size, skip })
        }

        fn bytes(&self) -> &[u8] {
            // SAFETY: the mapping is live, readable and `size` bytes long.
            unsafe { &std::slice::from_raw_parts(self.base.cast::<u8>(), self.size)[self.skip..] }
        }
    }

    impl Drop for Mapping {
        fn drop(&mut self) {
            // SAFETY: this mapping is ours and no slice of it outlives it.
            unsafe { libc::munmap(self.base, self.size) };
        }
    }
}
