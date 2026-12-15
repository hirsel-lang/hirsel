use super::Packs;
use crate::store::Shared;

impl Packs {
    pub fn settle(&mut self) {
        for listed in &self.packs {
            listed.pack.release_resident();
        }
        let mut at = 0;
        let visible = self.visible;
        self.packs.retain(|listed| {
            at += 1;
            at <= visible || listed.pack.read_elsewhere()
        });
        if self.packs.len() != at {
            self.index = Default::default();
        }
        self.drop_clean_pack_cache();
    }

    /// Drops resident pages while keeping unlinked packs mapped for in-flight readers.
    pub fn release_resident(&mut self) {
        for listed in &self.packs {
            listed.pack.release_resident();
        }
        self.drop_clean_pack_cache();
    }

    /// Only packs this store wrote: their pages stay dirty, and undroppable,
    /// until writeback. Dropping read-only packs' cache sends later lookups to disk.
    pub(crate) fn drop_clean_pack_cache(&mut self) {
        const WRITEBACK: std::time::Duration = std::time::Duration::from_secs(60);
        self.written.retain(|(path, written)| {
            let Ok(file) = std::fs::File::open(path) else {
                return false;
            };
            hirsel_host_tools::drop_page_cache(&file);
            written.elapsed() < WRITEBACK
        });
    }
}

pub fn settle_packs() {
    let open = Shared::open()
        .lock()
        .unwrap()
        .values()
        .filter_map(std::sync::Weak::upgrade)
        .collect::<Vec<_>>();
    for shared in open {
        if let Some(packs) = shared.packs.lock().unwrap().as_mut() {
            packs.settle();
        }
    }
}

pub fn release_resident_packs() {
    let open = Shared::open()
        .lock()
        .unwrap()
        .values()
        .filter_map(std::sync::Weak::upgrade)
        .collect::<Vec<_>>();
    for shared in open {
        if let Some(packs) = shared.packs.lock().unwrap().as_mut() {
            packs.release_resident();
        }
    }
}
