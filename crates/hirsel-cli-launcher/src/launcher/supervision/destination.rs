use super::{Child, ChildSupervisor, Launch, Mode, Role};
use rustc_hash::FxHashSet;

pub(super) struct Destination {
    ceiling: Option<u64>,
    pub(super) owners: FxHashSet<Role>,
}

impl ChildSupervisor {
    pub(super) fn bind_destination(&mut self, launch: &Launch) -> bool {
        if !matches!(launch.mode, Mode::Serving(..) | Mode::StoreControl(..)) {
            return true;
        }
        let role = launch.mode.role();
        if let Some(bound) = self.destinations.get_mut(&launch.group) {
            if bound.ceiling != launch.memory || launch.memory.is_some() {
                return false;
            }
            return bound.owners.insert(role);
        }
        self.destinations.insert(
            launch.group.clone(),
            Destination {
                ceiling: launch.memory,
                owners: std::iter::once(role).collect(),
            },
        );
        true
    }

    pub(super) fn unbind_destination(&mut self, child: &Child) {
        if let Some(bound) = self.destinations.get_mut(&child.group) {
            bound.owners.remove(&child.role);
            if bound.owners.is_empty() {
                self.destinations.remove(&child.group);
            }
        }
    }
}
