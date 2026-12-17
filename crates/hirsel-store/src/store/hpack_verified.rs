use super::Refusal;
use rustc_hash::FxHashMap;
use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

impl FileId {
    pub fn of(metadata: &Metadata) -> Self {
        Self {
            dev: metadata.dev(),
            ino: metadata.ino(),
            len: metadata.len(),
            mtime: (metadata.mtime(), metadata.mtime_nsec()),
            ctime: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

#[derive(Clone)]
pub(super) struct Index {
    pub(super) rows_at: usize,
    pub(super) rows: usize,
    pub(super) bits: u32,
    pub(super) origins: Vec<[u8; 32]>,
    pub(super) has_revised: bool,
    pub(super) checked: Arc<[AtomicBool]>,
}

struct Verdict {
    path: PathBuf,
    file: FileId,
    index: Result<Index, Refusal>,
}

#[derive(Default)]
pub(super) struct Table {
    by_file: FxHashMap<(u64, u64), Verdict>,
    #[cfg(test)]
    pub(super) checks: usize,
    swept: usize,
}

impl Table {
    pub(super) fn reuse(&self, path: &Path, file: FileId) -> Option<Result<Index, Refusal>> {
        let verdict = self.by_file.get(&(file.dev, file.ino))?;
        (verdict.file == file && verdict.path == path).then(|| verdict.index.clone())
    }

    pub(super) fn remember(&mut self, path: &Path, file: FileId, index: Result<Index, Refusal>) {
        self.by_file.insert(
            (file.dev, file.ino),
            Verdict {
                path: path.to_owned(),
                file,
                index,
            },
        );
        if self.by_file.len() >= (2 * self.swept).max(64) {
            self.by_file.retain(|_, verdict| {
                std::fs::symlink_metadata(&verdict.path)
                    .is_ok_and(|metadata| FileId::of(&metadata) == verdict.file)
            });
            self.swept = self.by_file.len();
        }
    }
}

impl super::Key {
    /// Carry verdict across rename: ctime and path change, bytes and inode do not.
    pub(in crate::store) fn renamed(&self, from: &Path, to: &Path, file: FileId) {
        if let Some(verdict) = self.verified().by_file.get_mut(&(file.dev, file.ino))
            && verdict.path == from
            && verdict.file.len == file.len
            && verdict.file.mtime == file.mtime
        {
            verdict.path = to.to_owned();
            verdict.file = file;
        }
    }
}
