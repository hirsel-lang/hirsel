//! The instances a request materialised and the view imports it resolved,
//! shared by its walks.
use super::*;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError, Weak};

pub(super) type ShareKey = (
    Identity,
    Option<ContentHash>,
    hirsel_core_layout::BuildTarget,
);

/// Every walk on one checked product shares compact materialised recipes and
/// one encoded body buffer per PROG-10 body digest. When an instance record is
/// written its recipe entry is dropped and later walks load the record; its
/// view imports, a few rows, are held for the request. Never holds a decoded
/// body.
#[derive(Default)]
pub struct Shared {
    instances: Once<Materialised>,
    views: Once<Views>,
    closures: Mutex<HashMap<ContentHash, Weak<hirsel_core_ir::Closure>>>,
    bodies: Mutex<HashMap<ContentHash, Weak<super::code::Storage>>>,
}

impl Shared {
    pub(super) fn instance(
        &self,
        key: Option<&ShareKey>,
        make: impl FnOnce() -> Result<Materialised, InstanceStop>,
    ) -> Result<Materialised, InstanceStop> {
        match key {
            Some(key) => self
                .instances
                .get_or(key, || {
                    let mut made = make()?;
                    self.share_closures(&mut made.closures);
                    made.code = self.intern_body(made.body, made.code);
                    Ok(made)
                })
                .map(|made| made.unshared()),
            None => {
                let mut made = make()?;
                made.code = self.intern_body(made.body, made.code);
                Ok(made)
            }
        }
    }

    pub(super) fn intern_body(&self, digest: ContentHash, code: BodyCode) -> BodyCode {
        let mut bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(shared) = bodies.get(&digest).and_then(Weak::upgrade) {
            return BodyCode(shared);
        }
        bodies.insert(digest, Arc::downgrade(&code.0));
        code
    }

    pub(super) fn intern_closure(
        &self,
        closure: Arc<hirsel_core_ir::Closure>,
    ) -> Arc<hirsel_core_ir::Closure> {
        let mut closures = self.closures.lock().unwrap_or_else(PoisonError::into_inner);
        let slot = closures.entry(closure.hash).or_default();
        if let Some(shared) = slot.upgrade() {
            shared
        } else {
            *slot = Arc::downgrade(&closure);
            closure
        }
    }

    // A resident memo can own the slice even after its type interner was
    // evicted. Copy just the handles when the request already holds the graph.
    fn share_closures(&self, children: &mut Arc<[Arc<hirsel_core_ir::Closure>]>) {
        for i in 0..children.len() {
            let child = &children[i];
            let shared = self.intern_closure(Arc::clone(child));
            // Presentation hints are outside the closure hash.
            if !Arc::ptr_eq(&shared, child) && *shared == **child {
                Arc::make_mut(children)[i] = shared;
            }
        }
    }

    pub fn prune(&self) {
        let mut closures = self.closures.lock().unwrap_or_else(PoisonError::into_inner);
        closures.retain(|_, weak| weak.strong_count() > 0);
        closures.shrink_to_fit();
        drop(closures);
        let mut bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        bodies.retain(|_, weak| weak.strong_count() > 0);
        bodies.shrink_to_fit();
        drop(bodies);
        self.instances.shrink();
    }

    pub(super) fn views(
        &self,
        key: Option<&ShareKey>,
        resolve: impl FnOnce() -> Result<Views, InstanceStop>,
    ) -> Result<Views, InstanceStop> {
        match key {
            Some(key) => self.views.get_or(key, resolve),
            None => resolve(),
        }
    }

    pub fn recorded(&self, identity: &Identity) {
        self.instances.forget(identity);
    }
}

type Slot<V> = Arc<Mutex<Option<V>>>;
type Variant = (Option<ContentHash>, hirsel_core_layout::BuildTarget);

enum Variants<V> {
    One(Variant, Slot<V>),
    Many(Vec<(Variant, Slot<V>)>),
}

impl<V> Variants<V> {
    fn slot(&mut self, variant: Variant) -> Slot<V> {
        match self {
            Self::One(existing, slot) if *existing == variant => Arc::clone(slot),
            Self::One(existing, slot) => {
                let first = (*existing, Arc::clone(slot));
                let next = Slot::default();
                *self = Self::Many(vec![first, (variant, Arc::clone(&next))]);
                next
            }
            Self::Many(entries) => {
                if let Some((_, slot)) = entries.iter().find(|(v, _)| *v == variant) {
                    return Arc::clone(slot);
                }
                let next = Slot::default();
                entries.push((variant, Arc::clone(&next)));
                next
            }
        }
    }
}

struct Once<V>(Mutex<HashMap<Identity, Variants<V>>>);

impl<V> Default for Once<V> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<V: Clone> Once<V> {
    fn get_or<E>(&self, key: &ShareKey, make: impl FnOnce() -> Result<V, E>) -> Result<V, E> {
        let (identity, own, target) = key;
        let variant = (*own, *target);
        let slot = {
            let mut slots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            match slots.get_mut(identity) {
                Some(variants) => variants.slot(variant),
                None => {
                    let slot = Slot::default();
                    slots.insert(identity.clone(), Variants::One(variant, Arc::clone(&slot)));
                    slot
                }
            }
        };
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(value) = &*slot {
            return Ok(value.clone());
        }
        let value = make()?;
        *slot = Some(value.clone());
        Ok(value)
    }

    fn forget(&self, identity: &Identity) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(identity);
    }

    fn shrink(&self) {
        let mut slots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if slots.len() * 4 <= slots.capacity() {
            slots.shrink_to_fit();
        }
    }
}
