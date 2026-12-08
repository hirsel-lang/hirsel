/// `host.places.pack_processes`: one launcher's ledger of pack host processes across every
/// pool. A pool takes a slot before its map entry and first spawn, keeps it while its host
/// starts, serves or drains, and gives it back only after the operating system has reaped the
/// process. A host that cannot be reaped keeps its slot for the launcher's life.
pub(in crate::launcher) struct PackSlots {
    pub(super) limit: u64,
    held: u64,
}

impl PackSlots {
    pub(in crate::launcher) fn new(limit: u64) -> Self {
        Self { limit, held: 0 }
    }

    pub(super) fn try_take(&mut self) -> bool {
        if self.held >= self.limit {
            return false;
        }
        self.held += 1;
        true
    }

    pub(super) fn give_back(&mut self) {
        self.held -= 1;
    }
}
