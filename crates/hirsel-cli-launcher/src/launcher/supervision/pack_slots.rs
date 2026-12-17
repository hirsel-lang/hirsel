use super::{Child, ChildSupervisor, Image, Launch, Mode, Role};
use crate::launcher::session::PoolId;
use rustc_hash::FxHashSet;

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

pub(super) struct Destination {
    pub(super) pool: Option<PoolId>,
    ceiling: Option<u64>,
    pub(super) owners: FxHashSet<Role>,
}

impl ChildSupervisor {
    pub(super) fn packed_pool(&self, launch: &Launch, image: &Image) -> Option<PoolId> {
        let Mode::Serving(_, serve) = &launch.mode else {
            return None;
        };
        if launch.recording.is_some()
            || image.place().is_none()
            || self.pack_config.is_none()
            || self.pack_slots.limit == 0
            || launch
                .args
                .first()
                .is_some_and(|w| w.starts_with("--hirsel-"))
        {
            return None;
        }
        serve.room.pool()
    }

    pub(super) fn bind_destination(&mut self, launch: &Launch, image: Option<&Image>) -> bool {
        if !matches!(launch.mode, Mode::Serving(..) | Mode::StoreControl(..)) {
            return true;
        }
        let pool = image.and_then(|image| self.packed_pool(launch, image));
        let role = launch.mode.role();
        if pool
            .as_ref()
            .is_some_and(|id| self.named_packs.get(id).is_some_and(|pack| pack.unreaped))
        {
            return false;
        }
        if let Some(bound) = self.destinations.get_mut(&launch.group) {
            if bound.pool != pool
                || bound.ceiling != launch.memory
                || (pool.is_none() && launch.memory.is_some())
            {
                return false;
            }
            return bound.owners.insert(role);
        }
        self.destinations.insert(
            launch.group.clone(),
            Destination {
                pool,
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
