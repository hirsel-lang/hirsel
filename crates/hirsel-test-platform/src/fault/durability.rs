use super::{Armed, Point, Role, invalid};
use std::io::{self, Write};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Identity {
    pub device: u64,
    pub inode: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Barrier {
    File(Identity),
    Directory {
        directory: Identity,
        entry: Option<Identity>,
    },
}

impl Armed {
    pub fn report_barrier(&self, barrier: Barrier) -> io::Result<()> {
        if self.plan.point != Point::PackageLock {
            return Err(invalid());
        }
        let (tag, identity, entry) = match barrier {
            Barrier::File(file) => (1, file, None),
            Barrier::Directory {
                directory,
                entry: None,
            } => (2, directory, None),
            Barrier::Directory {
                directory,
                entry: Some(entry),
            } => (3, directory, Some(entry)),
        };
        let mut bytes = [0; 34];
        bytes[..2].copy_from_slice(&[tag, Role::PackageLock as u8]);
        bytes[2..10].copy_from_slice(&identity.device.to_le_bytes());
        bytes[10..18].copy_from_slice(&identity.inode.to_le_bytes());
        let len = if let Some(entry) = entry {
            bytes[18..26].copy_from_slice(&entry.device.to_le_bytes());
            bytes[26..34].copy_from_slice(&entry.inode.to_le_bytes());
            34
        } else {
            18
        };
        (&self.socket).write_all(&bytes[..len])
    }
}
