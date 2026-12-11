use super::*;

impl WorldSimFs {
    pub(super) fn exec_control_open(&mut self, dir_handle: u64, cmd: &[u8]) -> Result<u64, i32> {
        let mount = self.dirs.get(&dir_handle).ok_or(libc::EBADF)?.mount;
        let payload = match cmd {
            b"crash" => {
                if !self.crash(mount) {
                    return Err(libc::EBADF);
                }
                Vec::new()
            }
            b"power_cut" => {
                if !self.power_cut(mount) {
                    return Err(libc::EBADF);
                }
                Vec::new()
            }
            b"rot" => {
                if !self.mounts.contains_key(&mount) {
                    return Err(libc::EBADF);
                }
                if self.rot(mount) {
                    b"1".to_vec()
                } else {
                    b"0".to_vec()
                }
            }
            b"torn_writes" => {
                let img = self.mounts.get(&mount).ok_or(libc::EBADF)?;
                encode_receipts(&img.torn_writes)
            }
            b"receipts" => {
                let img = self.mounts.get(&mount).ok_or(libc::EBADF)?;
                encode_receipts(&img.receipts)
            }
            b"name_changes" => {
                let img = self.mounts.get(&mount).ok_or(libc::EBADF)?;
                encode_name_changes(&img.name_changes)
            }
            _ => return Err(libc::EINVAL),
        };
        let handle = self.alloc_handle();
        self.control_buffers.insert(handle, (payload, 0));
        Ok(handle)
    }
}

fn push_hex(out: &mut String, bytes: &[u8]) {
    use std::fmt::Write as _;
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
}

fn push_extents(out: &mut String, extents: &[(u64, u64)]) {
    use std::fmt::Write as _;
    if extents.is_empty() {
        out.push('-');
        return;
    }
    for (i, &(off, len)) in extents.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{off}:{len}");
    }
}

fn encode_receipts(receipts: &[SimFsReceipt]) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut out = String::new();
    for r in receipts {
        let _ = write!(out, "{} {} ", r.mount.0.0, r.site);
        push_hex(&mut out, r.op.as_bytes());
        let _ = write!(out, " {} ", r.inode);
        if r.path.is_empty() {
            out.push('-');
        } else {
            push_hex(&mut out, r.path.as_bytes());
        }
        let fault_code: u8 = match r.fault {
            None => 0,
            Some(SimFsFault::Eio) => 1,
            Some(SimFsFault::SyncUnknown) => 2,
            Some(SimFsFault::Corrupt) => 3,
            Some(SimFsFault::Misdirect) => 4,
            Some(SimFsFault::LostWrite) => 5,
            Some(SimFsFault::Rot) => 6,
        };
        let (outcome_code, tear): (u8, Option<&SimFsTear>) = match &r.outcome {
            SimFsOutcome::Refused => (0, None),
            SimFsOutcome::Barrier(false) => (1, None),
            SimFsOutcome::Barrier(true) => (2, None),
            SimFsOutcome::Acknowledged => (3, None),
            SimFsOutcome::DamagedRead => (4, None),
            SimFsOutcome::Persisted => (5, None),
            SimFsOutcome::Torn(t) => (6, Some(t)),
            SimFsOutcome::Rotted => (7, None),
        };
        let _ = write!(
            out,
            " {} {} {} {} {} ",
            r.at, r.len, r.landed, fault_code, outcome_code
        );
        if let Some(t) = tear {
            push_extents(&mut out, &t.candidates);
            out.push('|');
            push_extents(&mut out, &t.kept);
        } else {
            out.push('-');
        }
        let _ = writeln!(out, " {} {}", r.sequence, r.crashes);
    }
    out.into_bytes()
}

fn encode_name_changes(changes: &[SimNameChange]) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut out = String::new();
    for c in changes {
        let _ = write!(out, "{} ", c.sequence);
        match &c.from {
            Some(bytes) if !bytes.is_empty() => push_hex(&mut out, bytes),
            Some(_) => out.push_str("empty"),
            None => out.push('-'),
        }
        out.push(' ');
        match &c.to {
            Some(bytes) if !bytes.is_empty() => push_hex(&mut out, bytes),
            Some(_) => out.push_str("empty"),
            None => out.push('-'),
        }
        let _ = writeln!(out, " {}", u8::from(c.kept));
    }
    out.into_bytes()
}
