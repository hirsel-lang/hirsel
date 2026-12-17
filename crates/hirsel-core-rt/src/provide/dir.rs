use super::*;
impl Port {
    pub(super) fn dir_words(&self, request: &Request) -> Option<[u64; 11]> {
        let h = if request.handle == self.root {
            0
        } else {
            *self.keys.get(&request.handle)?
        };
        let b = request.buffer;
        let spare = (b.capacity.saturating_sub(b.len)) as u64;
        let path = request.path_len as u64;
        if let Some(op) = LiveDirOp::from_host(request.operation) {
            let rights = self
                .handles
                .get(&h)?
                .dir_rights
                .restrict(DirRights::from_bits(request.mode)?)?;
            let third = match op {
                LiveDirOp::ClassifyExecutable
                    if self.live(h, Kind::File) && rights.classify_executable() && path == 0 =>
                {
                    0
                }
                LiveDirOp::ClassifyExecutable => return None,
                _ if !self.live(h, Kind::Dir) => return None,
                LiveDirOp::OpenRegular => 0,
                LiveDirOp::CreateExecutable if rights.create_executable() => 0,
                LiveDirOp::ReadLink if rights.read_link_data() => spare,
                LiveDirOp::CreateLink if rights.create_link() => {
                    // SAFETY: the live request pins its immutable target.
                    let target = unsafe { request_bytes(b.data, b.len) };
                    if !hirsel_core_ids::dir_rights::valid_link_target(target) {
                        return None;
                    }
                    b.len as u64
                }
                _ => return None,
            };
            if op != LiveDirOp::ClassifyExecutable {
                // SAFETY: the caller holds its name until delivery.
                let name = unsafe { request_bytes(request.path, request.path_len) };
                if !hirsel_rt_host::host::directory_view::valid_component(name) {
                    return None;
                }
            }
            return Some([op.word(), h, path, third, 0, 0, 0, 0, 0, 0, 0]);
        }
        let op = DirOp::from_host(request.operation)?;
        if matches!(op, DirOp::OpenDir | DirOp::Mkdtemp) {
            self.handles
                .get(&h)?
                .dir_rights
                .restrict(DirRights::from_bits(request.mode)?)?;
        }
        use DirOp::*;
        let (kind, fields) = match op {
            Open => (Kind::Dir, [h, path, request.mode as u64]),
            OpenDir | Stat | Mkdir | Remove | RemoveTree | Entries => (Kind::Dir, [h, path, 0]),
            Mkdtemp | Mkstemp => (Kind::Dir, [h, b.len as u64, spare]),
            Rename | RenameDir => {
                let split = rename_split(request) as u64;
                (Kind::Dir, [h, split, path.saturating_sub(split + 1)])
            }
            SyncDir | ZeroExtension | DirWindowsBacked => (Kind::Dir, [h, 0, 0]),
            Read => (Kind::File, [h, spare, 0]),
            ReadAt => (Kind::File, [h, unsafe { request.offset() }, spare]),
            Write => (Kind::File, [h, b.len as u64, 0]),
            WriteAt => (Kind::File, [h, unsafe { request.offset() }, b.len as u64]),
            // SAFETY: ZERO_AT pins both words for the lifetime of the call.
            ZeroAt => (Kind::File, unsafe {
                [h, request.offset(), request.zero_len()]
            }),
            StatFile | Sync | TryLock | TryLockShared | Unlock | Close => (Kind::File, [h, 0, 0]),
            NextEntries => (Kind::Entries, [h, spare, 0]),
            // A notice is queued at a drop, never issued by a caller.
            Released => return None,
        };
        let [f1, f2, f3] = fields;
        self.live(h, kind)
            .then_some([op.word(), f1, f2, f3, 0, 0, 0, 0, 0, 0, 0])
    }
}
