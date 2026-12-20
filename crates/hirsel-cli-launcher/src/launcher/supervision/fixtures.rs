use super::ChildSupervisor;

impl ChildSupervisor {
    pub(in crate::launcher) fn has_pending_starts(&self) -> bool {
        !self.pending.is_empty() || !self.start_queue.is_empty()
    }

    pub(in crate::launcher) fn has_cgroup_root(&self) -> bool {
        self.cgroup_root.is_some()
    }
}
