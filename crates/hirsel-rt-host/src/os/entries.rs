use super::*;
use crate::host::directory_view::{CreateError, DirView, LinkError};
use hirsel_core_ids::dir_rights::DirRights;

fn denied() -> io::Error {
    io::Error::from_raw_os_error(libc::EACCES)
}

impl OsProvider {
    pub(crate) fn set_dir_rights(&self, handle: u64, rights: DirRights) {
        self.tables().rights.insert(handle, rights);
    }

    pub(crate) fn dir_rights(&self, handle: u64) -> Option<DirRights> {
        let t = self.tables();
        t.directories.get(&handle)?;
        Some(t.rights.get(&handle).copied().unwrap_or_default())
    }

    pub(super) fn descent(&self, req: &Request) -> io::Result<DirRights> {
        let requested = DirRights::from_bits(req.mode).ok_or_else(denied)?;
        self.dir_rights(req.handle)
            .and_then(|r| r.restrict(requested))
            .ok_or_else(denied)
    }

    pub(super) fn derive_entry(&self, request: &mut Request, path: &[u8]) -> io::Result<Outcome> {
        let mut out = Outcome::default();
        match request.operation {
            OPEN_DIR => {
                let enhanced = self.tables().rights.contains_key(&request.handle);
                let rights = if enhanced {
                    Some(self.descent(request)?)
                } else {
                    None
                };
                let root = self.directory(request.handle);
                let dir = if enhanced {
                    open_beneath(
                        root,
                        path,
                        libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_RDONLY,
                        host::path::Refuse::Symlinks,
                    )
                    .map_err(|e| {
                        if e.raw_os_error() == Some(libc::ENOTDIR) {
                            io::Error::from_raw_os_error(libc::EACCES)
                        } else {
                            e
                        }
                    })?
                } else {
                    open_directory(root, path)?
                };
                out.value = self.derived(request.handle, self.insert_directory(dir));
                if let Some(rights) = rights {
                    self.set_dir_rights(out.value, rights);
                }
            }
            MKDTEMP | MKSTEMP => {
                let fd = self.directory(request.handle);
                let sim = self.is_sim(request.handle);
                let rights = if request.operation == MKDTEMP
                    && self.tables().rights.contains_key(&request.handle)
                {
                    Some(self.descent(request)?)
                } else {
                    None
                };
                let opened = temp::create(fd, request, &self.temporary, sim)?;
                let id = if request.operation == MKSTEMP {
                    self.insert_file(opened)
                } else {
                    self.insert_directory(opened)
                };
                out.value = self.derived(request.handle, id);
                if let Some(rights) = rights {
                    self.set_dir_rights(out.value, rights);
                }
            }
            _ => return Err(denied()),
        }
        Ok(out)
    }
    pub(super) fn entry(&self, req: &mut Request, name: &[u8]) -> io::Result<Outcome> {
        let mut out = Outcome::default();
        if req.operation == CLASSIFY_EXECUTABLE {
            let fd = {
                let t = self.tables();
                if req.mode != 2
                    || !t
                        .rights
                        .get(&req.handle)
                        .is_some_and(|r| r.classify_executable())
                {
                    return Err(denied());
                }
                t.files.get(&req.handle).ok_or_else(denied)?.raw_fd()
            };
            // SAFETY: this operation borrows the sole live file until delivery.
            let st = metadata::file_stat(unsafe { BorrowedFd::borrow_raw(fd) })?;
            out.value = u64::from(st.st_mode & 0o111 != 0);
            return Ok(out);
        }
        let rights = self.descent(req)?;
        // SAFETY: directories remain pinned until the run closes.
        let fd = unsafe { BorrowedFd::borrow_raw(self.directory(req.handle)) };
        let view = DirView::new(fd.try_clone_to_owned()?, rights, false)?;
        match req.operation {
            OPEN_REGULAR => {
                let file = view.open_regular(name)?;
                out.value = self.derived(req.handle, self.insert_file(file.into_fd()));
                if rights.classify_executable() {
                    self.set_dir_rights(out.value, rights.read_only());
                }
            }
            CREATE_EXECUTABLE => match view.create_executable(name) {
                Ok(fd) => out.value = self.derived(req.handle, self.insert_file(fd)),
                Err(CreateError::Before(error)) => return Err(error),
                Err(CreateError::Created(error)) => {
                    out = request_outcome(Err(error));
                    out.written = 1;
                }
            },
            READ_LINK => {
                let b = &mut req.buffer;
                let spare = if b.capacity <= b.len {
                    &mut [][..]
                } else {
                    // SAFETY: only this operation owns the caller's spare capacity.
                    unsafe { std::slice::from_raw_parts_mut(b.data.add(b.len), b.capacity - b.len) }
                };
                match view.read_link(name, spare) {
                    Ok(n) => {
                        b.len += n;
                        out.value = n as u64;
                    }
                    Err(LinkError::NoSpace) => out.error = IoError::NO_SPACE,
                    Err(LinkError::Io(error)) => return Err(error),
                }
            }
            CREATE_LINK => {
                if req.buffer.len == 0 {
                    return Err(denied());
                }
                // SAFETY: the target carrier remains pinned for the whole call.
                let target = unsafe { std::slice::from_raw_parts(req.buffer.data, req.buffer.len) };
                view.create_link(name, target)?;
            }
            _ => return Err(denied()),
        }
        Ok(out)
    }
}
