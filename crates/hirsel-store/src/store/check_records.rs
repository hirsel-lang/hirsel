use super::packs::Name;
use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub(super) struct Records {
    spool: Mutex<Spool>,
    damaged: AtomicBool,
}

// A workspace image keeps its check records and adds index pages. Keep
// individual scratch files small even when many records outlive the check.
// Only the first segment buffers small checks in memory.
const SEGMENT: u64 = 16 << 20;
struct Spool {
    files: Vec<tempfile::SpooledTempFile>,
    entries: HashMap<Name, (usize, u64, usize)>,
}

impl Records {
    pub fn new() -> Self {
        Self {
            spool: Mutex::new(Spool {
                files: vec![tempfile::spooled_tempfile(4 << 20)],
                entries: HashMap::new(),
            }),
            damaged: AtomicBool::new(false),
        }
    }

    pub fn write(&self, name: Name, bytes: Arc<[u8]>) -> io::Result<()> {
        let mut spool = self.spool.lock().unwrap();
        let mut segment = spool.files.len() - 1;
        let mut start = spool.files[segment].seek(SeekFrom::End(0))?;
        if start != 0 && start + bytes.len() as u64 > SEGMENT {
            spool.files.push(tempfile::spooled_tempfile(0));
            segment += 1;
            start = 0;
        }
        spool.files[segment].write_all(&bytes)?;
        spool.entries.insert(name, (segment, start, bytes.len()));
        Ok(())
    }

    pub fn read(&self, name: Name) -> io::Result<Option<Arc<[u8]>>> {
        let mut spool = self.spool.lock().unwrap();
        let Some(&(segment, start, len)) = spool.entries.get(&name) else {
            return Ok(None);
        };
        spool.files[segment].seek(SeekFrom::Start(start))?;
        let mut bytes = vec![0; len];
        spool.files[segment].read_exact(&mut bytes)?;
        Ok(Some(bytes.into()))
    }

    pub fn retire_head(&self, name: Name) -> io::Result<()> {
        self.damaged.store(true, Ordering::Relaxed);
        self.write(name, Arc::from(&[][..]))
    }

    pub fn damaged(&self) -> bool {
        self.damaged.load(Ordering::Relaxed)
    }

    pub fn contains(&self, name: Name) -> bool {
        self.spool.lock().unwrap().entries.contains_key(&name)
    }

    pub fn remove(&self, name: Name) {
        self.spool.lock().unwrap().entries.remove(&name);
    }
}

#[test]
fn check_records_read_and_replace_across_spill_segments() {
    let records = Records::new();
    let first = (0, [0; 32]);
    let second = (0, [1; 32]);
    let row: Arc<[u8]> = vec![42; (SEGMENT / 2 + 1) as usize].into();
    records.write(first, row.clone()).unwrap();
    records.write(second, row.clone()).unwrap();
    assert_eq!(records.spool.lock().unwrap().files.len(), 2);
    assert!(records.read(first).unwrap().unwrap() == row);
    records.write(first, Arc::from([9])).unwrap();
    assert_eq!(records.read(first).unwrap().as_deref(), Some(&[9][..]));
    assert!(records.read(second).unwrap().unwrap() == row);
}
