use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;

pub(crate) struct ReadBytes {
    pub(crate) bytes: Vec<u8>,
    _charge: hirsel_guard::admission::MemoryReservation,
}

impl ReadBytes {
    pub(crate) fn open(file: &File, len: u64) -> io::Result<Self> {
        use rustix::fs::{OFlags, fcntl_getfl};
        let meta = file.metadata()?;
        if !meta.is_file() || fcntl_getfl(file)?.intersects(OFlags::WRONLY | OFlags::RDWR) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "expected read-only file",
            ));
        }
        if len == 0 || meta.len() != len {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "file length mismatch",
            ));
        }
        let charge = hirsel_guard::admission::host_budget().0.reserve(len)?;
        let len = usize::try_from(len).map_err(io::Error::other)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len).map_err(io::Error::other)?;
        bytes.resize(len, 0);
        file.read_exact_at(&mut bytes, 0)?;
        Ok(Self {
            bytes,
            _charge: charge,
        })
    }
}
