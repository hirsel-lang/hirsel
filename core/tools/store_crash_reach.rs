use super::{Bridge, Op, is_segment};
use std::ffi::c_void;

fn role(name: &str) -> String {
    name.chars().filter(|c| !c.is_ascii_digit()).collect()
}

fn fnv(mut hash: u64, text: &str) -> u64 {
    for byte in text.bytes().chain([b'\n']) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    hash
}

impl Bridge {
    pub(super) fn apply(&mut self, op: Op<'_>) -> bool {
        self.apply_to(op, None, None)
    }

    pub(super) fn apply_open_file(&mut self, inode: u64, name: &str, bytes: &[u8]) -> bool {
        // Retirement can unlink the name before the worker closes the file.
        let orphaned = (self.fs.inode(name) != Some(inode)).then_some(inode);
        self.apply_to(Op::Write(name, bytes), orphaned, None)
    }

    pub(super) fn apply_file_barrier(
        &mut self,
        inode: u64,
        name: &str,
        range: Option<std::ops::Range<usize>>,
    ) -> bool {
        self.apply_to(Op::Sync(name), Some(inode), range)
    }

    fn apply_to(
        &mut self,
        op: Op<'_>,
        inode: Option<u64>,
        range: Option<std::ops::Range<usize>>,
    ) -> bool {
        assert!(
            self.read_only.is_none()
                || matches!(op, Op::Sync(name) if is_segment(name))
                || matches!(op, Op::SyncDir),
            "read-only open issued {op:?}"
        );
        if !self.reach(&op) {
            return false;
        }
        if self.phase == 1 && self.trace_cuts {
            if let Op::Append(name, _) = &op
                && is_segment(name)
                && self.fs.has_sector_writes(name)
            {
                let at = self.fs.read(name).unwrap().len();
                eprintln!("w2-append {} {name} {at}", self.events + 1);
            }
        }
        match (inode, &op) {
            (Some(inode), Op::Write(_, bytes)) => self.fs.write_inode(inode, bytes.to_vec()),
            (Some(inode), Op::Sync(_)) => match range {
                Some(range) => self.fs.sync_range(inode, range),
                None => self.fs.sync_inode(inode),
            },
            _ => self.fs.issue(&op),
        }
        if self.phase == 1 {
            self.events += 1;
        }
        true
    }

    fn step(&self, op: &Op<'_>) -> String {
        let kind = match op {
            Op::Create(_) => "create",
            Op::Write(name, bytes) => {
                let old = self.fs.read(name).unwrap_or(&[]);
                let differs = old.iter().zip(*bytes).any(|(old, new)| old != new);
                if name.ends_with(".end") && differs && bytes.len() % 512 != 0 {
                    "straddle"
                } else if differs {
                    "overwrite"
                } else {
                    "write"
                }
            }
            Op::Append(name, _) if is_segment(name) && self.fs.read(name).unwrap().len() == 72 => {
                "first-append"
            }
            Op::Append(name, _) if is_segment(name) => "later-append",
            Op::Append(..) => "append",
            Op::Sync(_) => "sync",
            Op::Rename(..) => "rename",
            Op::Remove(_) => "unlink",
            Op::SyncDir => "sync-dir",
        };
        let role = match op {
            Op::Create(name)
            | Op::Write(name, _)
            | Op::Append(name, _)
            | Op::Sync(name)
            | Op::Remove(name) => role(name),
            Op::Rename(from, to) => format!("{}>{}", role(from), role(to)),
            Op::SyncDir => "dir".to_owned(),
        };
        format!("{kind} {role}")
    }

    pub(super) fn reach(&mut self, op: &Op<'_>) -> bool {
        let step = (self.phase == 1 && !self.crashed).then(|| self.step(op));
        if self.phase == 1 && self.events == self.cut && !self.crashed {
            self.crashed = true;
            let receipt = format!(
                "{} {} {:016x}",
                self.events + 1,
                step.as_ref().unwrap(),
                self.prefix
            );
            eprintln!("w2-receipt {receipt}");
            self.receipt = Some(receipt);
        }
        if self.crashed {
            return false;
        }
        if let Some(step) = &step {
            if self.trace_cuts {
                eprintln!("w2-cut {} {step} {:016x}", self.events + 1, self.prefix);
            }
            self.prefix = fnv(self.prefix, step);
        }
        true
    }
}

/// # Safety
/// `p` is live and quiescent.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn store_crash_intercepted(p: *const c_void) -> u8 {
    // SAFETY: the wrapper reads between synchronous runs.
    u8::from(unsafe { &*p.cast::<Bridge>() }.receipt.is_some())
}
