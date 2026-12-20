use super::Images;
use super::Launcher;
use super::session::{Attempt, Event};
use super::supervision::{Collection, CollectionDecision};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

pub(super) struct ObjectLifecycle<I> {
    pub(super) images: I,
    reservations: BTreeMap<Attempt, BTreeSet<[u8; 32]>>,
}

impl<I: Images> ObjectLifecycle<I> {
    pub(super) fn new(images: I) -> Self {
        Self {
            images,
            reservations: BTreeMap::new(),
        }
    }

    pub(super) fn reserve(&mut self, attempt: Attempt, objects: BTreeSet<[u8; 32]>) {
        self.reservations
            .entry(attempt)
            .or_default()
            .extend(objects);
    }

    pub(super) fn collect(
        &mut self,
        roots: &[Vec<u8>],
        checkpoint: &mut dyn FnMut(),
    ) -> io::Result<u64> {
        let mut keep = BTreeSet::new();
        let mut whole = true;
        for root in roots {
            match <[u8; 32]>::try_from(root.as_slice()) {
                Ok(root) => drop(keep.insert(root)),
                Err(_) => whole = false,
            }
        }
        for objects in self.reservations.values() {
            keep.extend(objects);
        }
        if !whole {
            return Ok(0);
        }
        self.images.collect(&keep, checkpoint)
    }
}

impl<I: Images> Launcher<I> {
    pub(super) fn collect(&mut self, roots: &[Vec<u8>]) {
        if !self.collection(Collection::Query) {
            return self.emit(Event::Collected(0));
        }
        let mut next = true;
        self.session
            .collection_bind(&mut next, &mut self.supervisor, &self.poll);
        let assets = self.asset_keep(roots);
        let mut visited = 0usize;
        let mut checkpoint = || {
            if next && visited.is_multiple_of(64) {
                self.session
                    .collection_bind(&mut next, &mut self.supervisor, &self.poll);
            }
            visited += 1;
        };
        let removed = self
            .objects
            .collect(roots, &mut checkpoint)
            .and_then(|objects| {
                let Some(keep) = &assets else {
                    return Ok(objects);
                };
                Ok(objects + self.assets.collect(keep, &mut checkpoint)?)
            });
        self.collection(Collection::End);
        if !self.session.peer_closed() {
            self.emit(match removed {
                Ok(removed) => Event::Collected(removed),
                Err(error) => {
                    eprintln!("hirsel launcher: object collection failed: {error}");
                    Event::CollectFailed
                }
            });
        }
    }

    fn asset_keep(&mut self, roots: &[Vec<u8>]) -> Option<BTreeSet<[u8; 32]>> {
        let mut keep = BTreeSet::new();
        for root in roots {
            keep.insert(<[u8; 32]>::try_from(root.as_slice()).ok()?);
        }
        keep.extend(self.supervisor.linked_generations());
        keep.extend(self.journal.offered_generations());
        Some(keep)
    }

    pub(super) fn collection(&mut self, mut action: Collection) -> bool {
        loop {
            match self.supervisor.collection(action) {
                Some(CollectionDecision::Fenced(held)) => return held,
                Some(CollectionDecision::Drop(attempts, more)) => {
                    for attempt in attempts {
                        self.objects.reservations.remove(&attempt);
                    }
                    if !more {
                        return true;
                    }
                    action = Collection::End;
                }
                Some(CollectionDecision::DropAll) => {
                    self.objects.reservations.clear();
                    return true;
                }
                None => return false,
            }
        }
    }
}
